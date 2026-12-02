//! Something that answers like a Monero node, just far enough for the
//! wallet library to start synchronising with it.
//!
//! It tells the wallet its version and a chain height, as a node does, and
//! has no blocks: a request for them gets a long answer of nothing. The
//! tests cut that answer short and watch what the wallet makes of a
//! connection lost in the middle of a synchronisation. A synchronisation
//! that succeeds needs a real node and is tested on a private chain.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The size of the answer to a request for blocks.
pub const BLOCKS_REPLY_BYTES: usize = 256 * 1024;

pub struct FakeNode {
    port: u16,
    asked: Arc<Mutex<Vec<String>>>,
    blocks_asked: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl FakeNode {
    /// Starts a node that reports a chain of `height` blocks.
    pub fn start(height: u64) -> FakeNode {
        FakeNode::start_slow(height, Duration::ZERO)
    }

    /// Like [`FakeNode::start`], with a node that takes `delay` to answer
    /// a request for blocks. The wallet library cannot leave a request it
    /// is waiting on, so this is how long a synchronisation with this node
    /// goes on at the least.
    pub fn start_slow(height: u64, delay: Duration) -> FakeNode {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("loopback port");
        let port = listener.local_addr().expect("local address").port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let blocks_asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let bodies = Arc::clone(&blocks_asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let log = Arc::clone(&log);
                let bodies = Arc::clone(&bodies);
                std::thread::spawn(move || serve(stream, height, delay, &log, &bodies));
            }
        });
        FakeNode {
            port,
            asked,
            blocks_asked,
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// What has been asked so far: the path of each request, followed by
    /// the method for a JSON-RPC call.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// The body of each request for blocks so far, as the wallet library
    /// wrote it: Monero's binary format of keys and values.
    pub fn blocks_asked(&self) -> Vec<Vec<u8>> {
        self.blocks_asked.lock().unwrap().clone()
    }
}

/// Answers requests on one connection until it closes.
fn serve(
    mut stream: TcpStream,
    height: u64,
    delay: Duration,
    log: &Mutex<Vec<String>>,
    bodies: &Mutex<Vec<Vec<u8>>>,
) {
    while let Some((path, body)) = read_request(&mut stream) {
        let (kind, reply) = if path == "/json_rpc" {
            let method = json_string(&String::from_utf8_lossy(&body), "method").unwrap_or_default();
            log.lock().unwrap().push(format!("{path} {method}"));
            ("application/json", json_reply(height).into_bytes())
        } else {
            if path == "/getblocks.bin" {
                bodies.lock().unwrap().push(body);
            }
            log.lock().unwrap().push(path);
            std::thread::sleep(delay);
            ("application/octet-stream", vec![0u8; BLOCKS_REPLY_BYTES])
        };
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
            reply.len()
        );
        if stream.write_all(head.as_bytes()).is_err() || stream.write_all(&reply).is_err() {
            return;
        }
    }
}

/// One answer for every method: each reads the fields it knows.
/// Version 3.16 is what the pinned wallet library speaks.
fn json_reply(height: u64) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":\"0\",\"result\":{{\"status\":\"OK\",\
         \"untrusted\":false,\"version\":{version},\"release\":true,\
         \"current_height\":{height},\"height\":{height},\"target_height\":0,\
         \"enabled\":true,\"earliest_height\":1,\"hard_forks\":[{hard_forks}]}}}}",
        version = (3 << 16) | 16,
        hard_forks = hard_forks(),
    )
}

/// What [`FakeNode`] sends for a JSON-RPC call, head and all: the bytes a
/// node's answer is made of.
pub fn good_answer(height: u64) -> Vec<u8> {
    let reply = json_reply(height);
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
        reply.len()
    )
    .into_bytes()
}

/// A node that answers whatever it is asked with the bytes it was last
/// given, and hangs up: a node that is broken, or is somebody's attempt
/// on the wallet.
pub struct HostileNode {
    port: u16,
    answer: Arc<Mutex<Vec<u8>>>,
    asked: Arc<Mutex<usize>>,
}

impl HostileNode {
    pub fn start() -> HostileNode {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("loopback port");
        let port = listener.local_addr().expect("local address").port();
        let answer = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::new(Mutex::new(0));
        let (says, counts) = (Arc::clone(&answer), Arc::clone(&asked));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let (says, counts) = (Arc::clone(&says), Arc::clone(&counts));
                std::thread::spawn(move || {
                    if read_request(&mut stream).is_some() {
                        *counts.lock().unwrap() += 1;
                        let answer = says.lock().unwrap().clone();
                        let _ = stream.write_all(&answer);
                    }
                });
            }
        });
        HostileNode {
            port,
            answer,
            asked,
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// What every request is answered with from now on.
    pub fn answer_with(&self, bytes: &[u8]) {
        *self.answer.lock().unwrap() = bytes.to_vec();
    }

    /// How many requests it has answered.
    pub fn asked(&self) -> usize {
        *self.asked.lock().unwrap()
    }
}

/// The protocol upgrades of the main network, each with the height it
/// began at, as a node of today lists them with its version. The tests'
/// wallets are wallets of the main network.
///
/// A node that leaves the list out is taken for an old one, and the wallet
/// library then asks it a second question and reads the answer from a
/// variable that nothing has set if that question fails
/// (`wallet2::check_hard_fork_version`). A test here began to fail, the
/// node suddenly "incompatible", after a change that had nothing to do
/// with nodes, and has passed since the list is sent; that is as far as
/// the cause was followed. Every node that is kept up to date sends the
/// list, and so does this one.
const MAINNET_HARD_FORKS: [(u8, u64); 16] = [
    (1, 1),
    (2, 1_009_827),
    (3, 1_141_317),
    (4, 1_220_516),
    (5, 1_288_616),
    (6, 1_400_000),
    (7, 1_546_000),
    (8, 1_685_555),
    (9, 1_686_275),
    (10, 1_788_000),
    (11, 1_788_720),
    (12, 1_978_433),
    (13, 2_210_000),
    (14, 2_210_720),
    (15, 2_688_888),
    (16, 2_689_608),
];

/// [`MAINNET_HARD_FORKS`] as the items of a JSON list.
fn hard_forks() -> String {
    MAINNET_HARD_FORKS
        .iter()
        .map(|(version, height)| format!("{{\"hf_version\":{version},\"height\":{height}}}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Reads one HTTP request and returns its path and body.
fn read_request(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut received = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = received.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut chunk) {
            Ok(count) if count > 0 => received.extend_from_slice(&chunk[..count]),
            _ => return None,
        }
        // The wallet library first tries TLS on a new connection and falls
        // back to plain HTTP when that is refused. Refuse at once; left
        // unanswered, it waits twenty seconds.
        if !received[0].is_ascii_uppercase() {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&received[..head_end]).into_owned();
    let path = head.split_whitespace().nth(1)?.to_owned();
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    while received.len() < head_end + length {
        match stream.read(&mut chunk) {
            Ok(count) if count > 0 => received.extend_from_slice(&chunk[..count]),
            _ => return None,
        }
    }
    let body = received[head_end..head_end + length].to_vec();
    Some((path, body))
}

/// The value of a string field in a flat piece of JSON.
fn json_string(json: &str, field: &str) -> Option<String> {
    let after = json.split_once(&format!("\"{field}\""))?.1;
    let value = after.split_once('"')?.1;
    Some(value.split_once('"')?.0.to_owned())
}
