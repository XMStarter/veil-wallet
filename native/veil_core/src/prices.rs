//! What XMR costs in US dollars, for the screens to say beside an amount.
//!
//! Off unless the user switches it on. When on, the price is asked through
//! Tor of three sources that are written into `veil_tor`, in this order:
//! Kraken's ticker; if that gives nothing, CoinGecko; if that gives
//! nothing either, the middle price of XMR's perpetual contract on
//! Hyperliquid. The first that answers with a price is believed, and the
//! others are not asked.
//!
//! One price is asked, today's. No address, no amount and no date goes
//! with the question, and the question is the same for everybody. What a
//! source learns is that somebody behind Tor wanted the price of XMR.
//!
//! A price is for showing. Nothing is paid, refused or rounded by it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use veil_tor::{AskFailure, PriceAsker, PriceSource};

/// How often a price is asked, and how long one is shown.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pace {
    /// How long after a price was got the next is asked for.
    pub every: Duration,
    /// How long after no source gave one the sources are asked again.
    pub retry: Duration,
    /// How old a price may be and still be shown. Past that the state
    /// names none: an old price said as today's is worse than none.
    pub stale_after: Duration,
}

/// The app's pace.
pub(crate) const PACE: Pace = Pace {
    every: Duration::from_secs(10 * 60),
    retry: Duration::from_secs(60),
    stale_after: Duration::from_secs(60 * 60),
};

/// How often the watch looks whether it is to stop, has been switched,
/// or has an answer.
const STEP: Duration = Duration::from_millis(100);

/// How long the watch waits to ask again when Tor was not ready.
const WHEN_TOR_IS_READY: Duration = Duration::from_secs(2);

/// The most digits a price has before its point, and after it. What the
/// app reads allows the same (`app/lib/core/fiat.dart`).
const WHOLE_DIGITS: usize = 9;
const PLACES: usize = 8;

/// The price in what `source` answered, as plain digits with at most one
/// point, or nothing if the answer does not name one.
///
/// `body` is input from outside. Each source is read for the one field
/// its answer is known to carry, and nothing else in it is looked at.
pub fn price_in(source: PriceSource, body: &[u8]) -> Option<String> {
    let answer: serde_json::Value = serde_json::from_slice(body).ok()?;
    let written = match source {
        // {"error":[],"result":{"XXMRZUSD":{"c":["419.63000000","0.9"],…}}}
        // `c` is the last trade: its price, then its volume.
        PriceSource::Kraken => {
            if !answer.get("error")?.as_array()?.is_empty() {
                return None;
            }
            let pairs = answer.get("result")?.as_object()?;
            // One pair was asked for; an answer about several is not it.
            if pairs.len() != 1 {
                return None;
            }
            pairs
                .values()
                .next()?
                .get("c")?
                .as_array()?
                .first()?
                .as_str()?
                .to_owned()
        }
        // {"monero":{"usd":420.84}}
        PriceSource::CoinGecko => match answer.get("monero")?.get("usd")? {
            serde_json::Value::Number(number) => number.to_string(),
            _ => return None,
        },
        // {"BTC":"…","XMR":"420.325",…}: a middle price for every contract.
        PriceSource::Hyperliquid => answer.get("XMR")?.as_str()?.to_owned(),
    };
    price_written(&written)
}

/// `text` as a price, if it is one: digits, at most one point with digits
/// after it, and more than nothing. Places past the eighth are dropped. A
/// sign, a space, a comma or an exponent makes it no price.
pub fn price_written(text: &str) -> Option<String> {
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(whole) || whole.len() > WHOLE_DIGITS {
        return None;
    }
    let fraction = match fraction {
        Some(fraction) if digits(fraction) => &fraction[..fraction.len().min(PLACES)],
        Some(_) => return None,
        None => "",
    };
    if whole
        .bytes()
        .chain(fraction.bytes())
        .all(|byte| byte == b'0')
    {
        return None;
    }
    Some(if fraction.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{fraction}")
    })
}

/// How one round of asking ended.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Price(String),
    /// Tor was not ready; nothing was sent.
    NotReady,
    /// No source gave a price.
    Nothing,
    /// The watch is to stop, or prices were switched off meanwhile.
    Abandoned,
}

/// Asks the sources in order until one gives a price.
fn ask_in_order(asker: &PriceAsker, on: &AtomicBool, stop: &AtomicBool) -> Asked {
    for source in PriceSource::IN_ORDER {
        let answer = asker.ask(source);
        let body = loop {
            if stop.load(Ordering::SeqCst) || !on.load(Ordering::SeqCst) {
                return Asked::Abandoned;
            }
            match answer.recv_timeout(STEP) {
                Ok(Ok(body)) => break Some(body),
                Ok(Err(AskFailure::NotReady)) => return Asked::NotReady,
                // This source gave nothing; the next is asked. Why is not
                // kept: there is nobody to tell, and the screens say only
                // that there is no price.
                Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => break None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        };
        if let Some(price) = body.and_then(|body| price_in(source, &body)) {
            return Asked::Price(price);
        }
    }
    Asked::Nothing
}

/// Keeps a price while `on` says so, until `stop` does: asks at once, then
/// at the pace given, and hands `publish` every price it gets, and
/// nothing when there is none to show any more.
pub(crate) fn watch(
    asker: PriceAsker,
    on: &AtomicBool,
    stop: &AtomicBool,
    pace: Pace,
    publish: impl Fn(Option<String>),
) {
    let mut next = Instant::now();
    // When the price that is shown was got.
    let mut shown: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        if !on.load(Ordering::SeqCst) {
            // Switched off: nothing is asked and nothing is shown, and the
            // moment it is switched on again a price is asked for.
            if shown.take().is_some() {
                publish(None);
            }
            next = Instant::now();
            std::thread::sleep(STEP);
            continue;
        }
        if shown.is_some_and(|got| got.elapsed() > pace.stale_after) {
            shown = None;
            publish(None);
        }
        if Instant::now() < next {
            std::thread::sleep(STEP);
            continue;
        }
        match ask_in_order(&asker, on, stop) {
            Asked::Price(price) => {
                publish(Some(price));
                shown = Some(Instant::now());
                next = Instant::now() + pace.every;
            }
            Asked::NotReady => next = Instant::now() + WHEN_TOR_IS_READY.min(pace.retry),
            Asked::Nothing => next = Instant::now() + pace.retry,
            Asked::Abandoned => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_source_is_read_for_its_own_field() {
        // The answers are the sources' own, taken on 29 November 2026.
        let kraken = br#"{"error":[],"result":{"XXMRZUSD":{"a":["419.69000000","23","23.000"],"b":["418.72000000","1","1.000"],"c":["419.63000000","0.90789344"],"v":["1866.21300143","18860.75754598"],"p":["423.00808184","425.37832437"],"t":[1812,16178],"l":["416.01000000","402.67000000"],"h":["432.69000000","444.98000000"],"o":"432.13000000"}}}"#;
        assert_eq!(
            price_in(PriceSource::Kraken, kraken).as_deref(),
            Some("419.63000000")
        );
        let coingecko = br#"{"monero":{"usd":420.84}}"#;
        assert_eq!(
            price_in(PriceSource::CoinGecko, coingecko).as_deref(),
            Some("420.84")
        );
        let hyperliquid = br##"{"#114910":"0.5","BTC":"91234.5","XMR":"420.325","XMRUSD":"1.0"}"##;
        assert_eq!(
            price_in(PriceSource::Hyperliquid, hyperliquid).as_deref(),
            Some("420.325")
        );
        // An answer is its own source's: none reads another's.
        assert_eq!(price_in(PriceSource::Kraken, coingecko), None);
        assert_eq!(price_in(PriceSource::CoinGecko, hyperliquid), None);
        assert_eq!(price_in(PriceSource::Hyperliquid, kraken), None);
    }

    #[test]
    fn an_answer_that_names_no_price_gives_none() {
        for (source, body) in [
            (
                PriceSource::Kraken,
                &br#"{"error":["EQuery:Unknown asset pair"]}"#[..],
            ),
            (
                PriceSource::Kraken,
                br#"{"error":["EService:Busy"],"result":{"XXMRZUSD":{"c":["1","1"]}}}"#,
            ),
            (PriceSource::Kraken, br#"{"error":[],"result":{}}"#),
            (
                PriceSource::Kraken,
                br#"{"error":[],"result":{"A":{"c":["1","1"]},"B":{"c":["2","1"]}}}"#,
            ),
            (
                PriceSource::Kraken,
                br#"{"error":[],"result":{"XXMRZUSD":{"c":[419.63,"1"]}}}"#,
            ),
            (
                PriceSource::Kraken,
                br#"{"error":[],"result":{"XXMRZUSD":{"c":[]}}}"#,
            ),
            (PriceSource::CoinGecko, br#"{"monero":{"usd":"420.84"}}"#),
            (PriceSource::CoinGecko, br#"{"monero":{"eur":390.1}}"#),
            (PriceSource::CoinGecko, br#"{"monero":{"usd":null}}"#),
            (PriceSource::CoinGecko, br#"{"monero":{"usd":0}}"#),
            (PriceSource::CoinGecko, br#"{"monero":{"usd":-420.84}}"#),
            (PriceSource::CoinGecko, br#"{"monero":{"usd":1e30}}"#),
            (PriceSource::CoinGecko, br#"{"status":{"error_code":429}}"#),
            (PriceSource::Hyperliquid, br#"{"BTC":"91234.5"}"#),
            (PriceSource::Hyperliquid, br#"{"XMR":420.325}"#),
            (PriceSource::Hyperliquid, br#"{"XMR":""}"#),
            (PriceSource::Hyperliquid, br#"["XMR","420.325"]"#),
            (PriceSource::Hyperliquid, b""),
            (PriceSource::Hyperliquid, b"<html>Just a moment...</html>"),
        ] {
            assert_eq!(price_in(source, body), None, "{source}: {body:?}");
        }
    }

    #[test]
    fn a_price_is_plain_digits_above_nothing() {
        for (text, price) in [
            ("420", "420"),
            ("420.5", "420.5"),
            ("0.00000001", "0.00000001"),
            ("419.63000000", "419.63000000"),
            ("1.123456789012", "1.12345678"),
            ("999999999", "999999999"),
        ] {
            assert_eq!(price_written(text).as_deref(), Some(price), "{text}");
        }
        for text in [
            "",
            ".",
            "420.",
            ".5",
            "0",
            "0.0",
            "0.000000001",
            "-1",
            "+1",
            " 1",
            "1 ",
            "1,5",
            "1e3",
            "1.2.3",
            "1234567890",
            "NaN",
            "inf",
            "0x10",
            "٤٢٠",
        ] {
            assert_eq!(price_written(text), None, "{text:?}");
        }
    }
}
