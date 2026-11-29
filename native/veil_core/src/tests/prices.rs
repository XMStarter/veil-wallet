//! The price of XMR against a stand-in for Tor: which source is asked,
//! in what order, when nobody is asked at all, and what is read out of
//! what comes back.
//!
//! Nothing here leaves the machine or needs the wallet library. A source
//! is a few lines that answer one request over plain HTTP on loopback;
//! the stand-in leads a source's name there.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use veil_tor::{PriceSource, StandIn};

use crate::prices::{self, price_in, price_written, Pace};

/// What the three sources answered on 29 November 2026.
const KRAKEN: &str = r#"{"error":[],"result":{"XXMRZUSD":{"a":["419.69000000","23","23.000"],"b":["418.72000000","1","1.000"],"c":["419.63000000","0.90789344"],"v":["1866.21300143","18860.75754598"],"p":["423.00808184","425.37832437"],"t":[1812,16178],"l":["416.01000000","402.67000000"],"h":["432.69000000","444.98000000"],"o":"432.13000000"}}}"#;
const COINGECKO: &str = r#"{"monero":{"usd":420.84}}"#;
const HYPERLIQUID: &str = r##"{"#114910":"0.5","BTC":"91234.5","ETH":"3050.15","XMR":"420.325"}"##;

/// A long time for a test to wait for something that has to happen.
const SOON: Duration = Duration::from_secs(20);
/// Long enough for something that must not happen to have happened.
const A_WHILE: Duration = Duration::from_millis(600);

/// Asks again a tenth of a second after any outcome, and shows a price
/// for as long as a test runs.
const QUICK: Pace = Pace {
    every: Duration::from_millis(100),
    retry: Duration::from_millis(100),
    stale_after: Duration::from_secs(600),
};

/// Something on loopback that answers in a price source's place.
pub(crate) struct FakeSource {
    pub port: u16,
    requests: Arc<Mutex<Vec<String>>>,
}

impl FakeSource {
    /// Answers every request with `answer`, whole, and closes.
    pub fn answering(answer: Vec<u8>) -> FakeSource {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                // The head, then as much of a body as it says there is.
                while !request.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut byte) {
                        Ok(1) => request.push(byte[0]),
                        _ => break,
                    }
                }
                let head = String::from_utf8_lossy(&request).into_owned();
                let length = head
                    .lines()
                    .find_map(|line| line.strip_prefix("Content-Length: "))
                    .and_then(|length| length.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; length];
                let _ = stream.read_exact(&mut body);
                request.extend_from_slice(&body);
                seen.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).into_owned());
                let _ = stream.write_all(&answer);
            }
        });
        FakeSource { port, requests }
    }

    /// Answers with status 200 and `body`, its length stated.
    pub fn with(body: &str) -> FakeSource {
        FakeSource::answering(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes(),
        )
    }

    /// Every request received so far, whole.
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// A watch running on a thread of its own, and what it has published.
struct Watching {
    on: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    published: Receiver<Option<String>>,
    count: Arc<AtomicUsize>,
    thread: Option<JoinHandle<()>>,
}

impl Watching {
    fn start(stand_in: &StandIn, on: bool, pace: Pace) -> Watching {
        let on = Arc::new(AtomicBool::new(on));
        let stop = Arc::new(AtomicBool::new(false));
        let count = Arc::new(AtomicUsize::new(0));
        let (publish, published) = mpsc::channel();
        let asker = stand_in.price_asker();
        let thread = {
            let (on, stop, count) = (Arc::clone(&on), Arc::clone(&stop), Arc::clone(&count));
            std::thread::spawn(move || {
                prices::watch(asker, &on, &stop, pace, |price| {
                    count.fetch_add(1, Ordering::SeqCst);
                    let _ = publish.send(price);
                });
            })
        };
        Watching {
            on,
            stop,
            published,
            count,
            thread: Some(thread),
        }
    }

    /// The next thing published, which has to come.
    fn next(&self) -> Option<String> {
        self.published
            .recv_timeout(SOON)
            .expect("the watch publishes something")
    }

    /// The next thing published that is not `price` again.
    fn next_other_than(&self, price: &str) -> Option<String> {
        let began = Instant::now();
        loop {
            let next = self.next();
            if next.as_deref() != Some(price) {
                return next;
            }
            assert!(began.elapsed() < SOON, "only {price} was ever published");
        }
    }

    /// Whether anything at all is published within a while.
    fn publishes_within_a_while(&self) -> bool {
        self.published.recv_timeout(A_WHILE).is_ok()
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[test]
fn the_first_source_that_answers_is_believed_and_the_others_are_not_asked() {
    let stand_in = StandIn::start().unwrap();
    let kraken = FakeSource::with(KRAKEN);
    let coingecko = FakeSource::with(COINGECKO);
    let hyperliquid = FakeSource::with(HYPERLIQUID);
    stand_in.route_price(PriceSource::Kraken, kraken.port);
    stand_in.route_price(PriceSource::CoinGecko, coingecko.port);
    stand_in.route_price(PriceSource::Hyperliquid, hyperliquid.port);

    let watching = Watching::start(&stand_in, true, QUICK);
    assert_eq!(watching.next().as_deref(), Some("419.63000000"));
    // Asked again and again at the test's pace, and never the others.
    assert_eq!(watching.next().as_deref(), Some("419.63000000"));
    drop(watching);
    assert!(stand_in
        .prices_asked()
        .iter()
        .all(|source| *source == PriceSource::Kraken));
    assert!(coingecko.requests().is_empty());
    assert!(hyperliquid.requests().is_empty());

    // What the source was sent is the request written for it, to the
    // byte, and nothing else.
    let requests = kraken.requests();
    assert!(!requests.is_empty());
    for request in requests {
        assert_eq!(request, PriceSource::Kraken.request());
    }
}

#[test]
fn a_source_that_gives_nothing_is_passed_over_for_the_next() {
    let stand_in = StandIn::start().unwrap();
    // Kraken cannot be reached at all; CoinGecko takes Tor for a robot;
    // Hyperliquid answers.
    let coingecko = FakeSource::answering(
        b"HTTP/1.1 403 Forbidden\r\nContent-Length: 28\r\n\r\n<html>Just a moment...</html"
            .to_vec(),
    );
    let hyperliquid = FakeSource::with(HYPERLIQUID);
    stand_in.route_price(PriceSource::CoinGecko, coingecko.port);
    stand_in.route_price(PriceSource::Hyperliquid, hyperliquid.port);

    let watching = Watching::start(&stand_in, true, QUICK);
    assert_eq!(watching.next().as_deref(), Some("420.325"));
    drop(watching);
    let asked = stand_in.prices_asked();
    assert_eq!(asked[..3], PriceSource::IN_ORDER);
    assert_eq!(
        hyperliquid.requests()[0],
        PriceSource::Hyperliquid.request()
    );

    // A source that answers, and names no price, is passed over as well.
    let stand_in = StandIn::start().unwrap();
    let kraken = FakeSource::with(r#"{"error":["EService:Unavailable"]}"#);
    let coingecko = FakeSource::answering(
        format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{COINGECKO}\r\n0\r\n\r\n",
            COINGECKO.len()
        )
        .into_bytes(),
    );
    stand_in.route_price(PriceSource::Kraken, kraken.port);
    stand_in.route_price(PriceSource::CoinGecko, coingecko.port);
    let watching = Watching::start(&stand_in, true, QUICK);
    assert_eq!(watching.next().as_deref(), Some("420.84"));
    drop(watching);
    assert_eq!(
        stand_in.prices_asked()[..2],
        [PriceSource::Kraken, PriceSource::CoinGecko]
    );
}

#[test]
fn with_prices_off_nobody_is_asked_and_switching_takes_effect_at_once() {
    let stand_in = StandIn::start().unwrap();
    let kraken = FakeSource::with(KRAKEN);
    stand_in.route_price(PriceSource::Kraken, kraken.port);

    let watching = Watching::start(&stand_in, false, QUICK);
    assert!(!watching.publishes_within_a_while());
    assert!(stand_in.prices_asked().is_empty());
    assert!(kraken.requests().is_empty());

    watching.on.store(true, Ordering::SeqCst);
    assert_eq!(watching.next().as_deref(), Some("419.63000000"));

    // Off again: the price is taken back, and nobody is asked any more.
    watching.on.store(false, Ordering::SeqCst);
    assert_eq!(watching.next_other_than("419.63000000"), None);
    std::thread::sleep(Duration::from_millis(300));
    let asked = stand_in.prices_asked().len();
    let published = watching.count.load(Ordering::SeqCst);
    std::thread::sleep(A_WHILE);
    assert_eq!(stand_in.prices_asked().len(), asked);
    assert_eq!(watching.count.load(Ordering::SeqCst), published);
}

#[test]
fn when_no_source_answers_no_price_is_named_and_they_are_asked_again() {
    let stand_in = StandIn::start().unwrap();
    let watching = Watching::start(&stand_in, true, QUICK);
    assert!(!watching.publishes_within_a_while());
    // All three were tried, in their order, more than once.
    let asked = stand_in.prices_asked();
    assert!(asked.len() >= 6, "{asked:?}");
    for round in asked.chunks_exact(3) {
        assert_eq!(round, PriceSource::IN_ORDER);
    }

    let hyperliquid = FakeSource::with(HYPERLIQUID);
    stand_in.route_price(PriceSource::Hyperliquid, hyperliquid.port);
    assert_eq!(watching.next().as_deref(), Some("420.325"));
}

#[test]
fn a_tor_that_is_not_ready_is_sent_nothing() {
    let stand_in = StandIn::start().unwrap();
    let kraken = FakeSource::with(KRAKEN);
    stand_in.route_price(PriceSource::Kraken, kraken.port);
    stand_in.set_ready(false);

    let watching = Watching::start(&stand_in, true, QUICK);
    assert!(!watching.publishes_within_a_while());
    assert!(kraken.requests().is_empty());
    // And the other sources are not gone to in its place: the first is
    // waited for.
    assert!(stand_in
        .prices_asked()
        .iter()
        .all(|source| *source == PriceSource::Kraken));

    stand_in.set_ready(true);
    assert_eq!(watching.next().as_deref(), Some("419.63000000"));
}

#[test]
fn a_price_that_is_not_renewed_stops_being_shown() {
    let stand_in = StandIn::start().unwrap();
    let kraken = FakeSource::with(KRAKEN);
    stand_in.route_price(PriceSource::Kraken, kraken.port);
    let pace = Pace {
        every: Duration::from_millis(100),
        retry: Duration::from_millis(100),
        stale_after: Duration::from_millis(500),
    };
    let watching = Watching::start(&stand_in, true, pace);
    assert_eq!(watching.next().as_deref(), Some("419.63000000"));

    // The source goes away. The price stays for as long as it may be
    // shown, and then no price is named.
    stand_in.unroute_price(PriceSource::Kraken);
    let gone = Instant::now();
    assert_eq!(watching.next_other_than("419.63000000"), None);
    assert!(
        gone.elapsed() >= Duration::from_millis(300),
        "{:?}",
        gone.elapsed()
    );

    // And comes back.
    stand_in.route_price(PriceSource::Kraken, kraken.port);
    assert_eq!(watching.next().as_deref(), Some("419.63000000"));
}

/// Whether `text` is written the way a price is handed on.
fn is_a_price(text: &str) -> bool {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    digits(whole)
        && digits(fraction)
        && whole.len() <= 9
        && fraction.len() <= 8
        && text.bytes().any(|byte| (b'1'..=b'9').contains(&byte))
}

/// What a source answers is input from outside. Whatever comes, the
/// reader names a price that is plain digits above nothing, or none; and
/// a price it names reads as itself.
#[test]
fn made_up_answers_of_a_price_source_name_a_price_or_none() {
    let samples: [&[u8]; 9] = [
        KRAKEN.as_bytes(),
        COINGECKO.as_bytes(),
        HYPERLIQUID.as_bytes(),
        br#"{"monero":{"usd":1e-7}}"#,
        br#"{"monero":{"usd":123456789012345678901234567890}}"#,
        br#"{"XMR":"-1"}"#,
        br#"{"error":[],"result":{"X":{"c":["0.00000000","1"]}}}"#,
        b"<html>Just a moment...</html>",
        b"[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[",
    ];
    veil_test_guard::fuzz::bytes("price answer", &samples, 3000, |body| {
        for source in PriceSource::IN_ORDER {
            if let Some(price) = price_in(source, body) {
                assert!(is_a_price(&price), "{source}: {price:?}");
                assert_eq!(price_written(&price), Some(price.clone()));
            }
        }
    });
    veil_test_guard::fuzz::texts(
        "price",
        &[
            "419.63000000",
            "420.84",
            "0",
            "1e3",
            "-1",
            " 1",
            "1,5",
            "٤٢٠",
        ],
        |text| {
            if let Some(price) = price_written(text) {
                assert!(is_a_price(&price), "{text:?} gave {price:?}");
                assert!(text.starts_with(&price), "{text:?} gave {price:?}");
                assert_eq!(price_written(&price), Some(price.clone()));
            }
        },
    );
}
