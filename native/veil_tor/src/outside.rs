//! The one thing Veil asks of hosts outside the Tor network: what XMR
//! costs in US dollars.
//!
//! Everything else this crate carries goes to onion services and never
//! leaves the Tor network. A price has no onion service to come from, so
//! it is asked of an ordinary host, through an exit relay, over TLS. To
//! keep that from becoming a way to reach anything at all, the hosts and
//! the requests are written here and nowhere else: a caller names one of
//! the [`PriceSource`]s and cannot name a host, a path or a body. The
//! name of the host is handed to Tor as it stands, so it is looked up by
//! the exit relay and never on this machine.
//!
//! Nothing is asked unless somebody asks: the app does only where the
//! user has switched prices on. What a source learns is that somebody
//! behind Tor wanted the price of XMR; no address, no amount and no date
//! goes with the question.

use std::fmt;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

use futures::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use futures_rustls::client::TlsStream;
use futures_rustls::TlsConnector;
use rustls::pki_types::ServerName;

/// Whom the price of XMR can be asked of. There is no other host outside
/// the Tor network that this crate ever connects to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PriceSource {
    /// The exchange Kraken: its public ticker for XMR against the dollar.
    Kraken,
    /// CoinGecko, which gathers prices from many exchanges.
    CoinGecko,
    /// The exchange Hyperliquid: the middle prices of its perpetual
    /// contracts, XMR's among them. A contract's price follows the coin's
    /// and is not the same thing, so this one is asked last.
    Hyperliquid,
}

impl PriceSource {
    /// The sources in the order they are asked.
    pub const IN_ORDER: [PriceSource; 3] = [
        PriceSource::Kraken,
        PriceSource::CoinGecko,
        PriceSource::Hyperliquid,
    ];

    /// The host that is asked. Port 443, TLS.
    pub fn host(self) -> &'static str {
        match self {
            PriceSource::Kraken => "api.kraken.com",
            PriceSource::CoinGecko => "api.coingecko.com",
            PriceSource::Hyperliquid => "api.hyperliquid.xyz",
        }
    }

    /// What is sent, whole: the same bytes for every user and every time,
    /// with nothing of the wallet in them.
    pub fn request(self) -> String {
        let (method, path, body) = match self {
            PriceSource::Kraken => ("GET", "/0/public/Ticker?pair=XMRUSD", ""),
            PriceSource::CoinGecko => (
                "GET",
                "/api/v3/simple/price?ids=monero&vs_currencies=usd",
                "",
            ),
            PriceSource::Hyperliquid => ("POST", "/info", r#"{"type":"allMids"}"#),
        };
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\n\
             Host: {host}\r\n\
             User-Agent: {AGENT}\r\n\
             Accept: application/json\r\n\
             Accept-Encoding: identity\r\n\
             Connection: close\r\n",
            host = self.host(),
        );
        if !body.is_empty() {
            request.push_str("Content-Type: application/json\r\n");
            request.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        request.push_str("\r\n");
        request.push_str(body);
        request
    }
}

impl fmt::Display for PriceSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PriceSource::Kraken => "Kraken",
            PriceSource::CoinGecko => "CoinGecko",
            PriceSource::Hyperliquid => "Hyperliquid",
        })
    }
}

/// What the request calls its sender. One of the sources answers nothing
/// to a request that names none, so one is named: the same for everybody,
/// and saying nothing about Veil.
const AGENT: &str = "Mozilla/5.0";

/// How long one question may take, from the connection to the last byte
/// of the answer.
pub(crate) const ASK_TIMEOUT: Duration = Duration::from_secs(45);

/// The most that is read of an answer. The longest of the three is some
/// tens of kilobytes.
const LONGEST_ANSWER: usize = 1024 * 1024;

/// Why a source gave no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskFailure {
    /// Tor is not ready to carry anything. Nothing was sent.
    NotReady,
    /// Tor could not connect to the source. The kind of failure in Arti's
    /// words, which names no relay.
    Unreachable(String),
    /// The host did not prove that it is the one that was asked for.
    NotTrusted,
    /// The source took longer than a question may.
    TimedOut,
    /// The source answered with a status other than 200: it refuses, or
    /// wants something first, as a host does that takes Tor for a robot.
    Refused(u16),
    /// What came back is not an answer over HTTP, or ended too soon.
    Unreadable,
    /// The answer is longer than any of these sources has reason to send.
    TooLong,
    /// Tor was stopped before the answer came.
    Stopped,
}

impl fmt::Display for AskFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AskFailure::NotReady => f.write_str("Tor is not ready"),
            AskFailure::Unreachable(kind) => write!(f, "Tor could not reach it: {kind}"),
            AskFailure::NotTrusted => f.write_str("the host did not prove who it is"),
            AskFailure::TimedOut => f.write_str("it took too long"),
            AskFailure::Refused(status) => write!(f, "it answered with status {status}"),
            AskFailure::Unreadable => f.write_str("its answer could not be read"),
            AskFailure::TooLong => f.write_str("its answer was too long"),
            AskFailure::Stopped => f.write_str("Tor was stopped"),
        }
    }
}

/// A way to ask the price sources that can be handed to another thread.
///
/// [`PriceAsker::ask`] returns at once; the answer, or why there is none,
/// arrives on the receiver within [`ASK_TIMEOUT`] and a little. If the
/// receiver is dropped the answer goes nowhere.
#[derive(Clone)]
pub struct PriceAsker {
    ask: Arc<Asking>,
}

type Asking = dyn Fn(PriceSource) -> Receiver<Result<Vec<u8>, AskFailure>> + Send + Sync;

impl PriceAsker {
    pub(crate) fn new(
        ask: impl Fn(PriceSource) -> Receiver<Result<Vec<u8>, AskFailure>> + Send + Sync + 'static,
    ) -> PriceAsker {
        PriceAsker { ask: Arc::new(ask) }
    }

    /// Asks `source`. What arrives is the body of its answer, unread.
    pub fn ask(&self, source: PriceSource) -> Receiver<Result<Vec<u8>, AskFailure>> {
        (self.ask)(source)
    }
}

/// TLS as a browser checks it: the host has to show a certificate for its
/// name that one of the certificate authorities Mozilla trusts has signed.
/// Their list is compiled in (`webpki-roots`); the device's own list is
/// not read, so a certificate somebody added to the device opens nothing
/// here.
pub(crate) async fn over_tls<S>(stream: S, source: PriceSource) -> Result<TlsStream<S>, AskFailure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    over_tls_trusting(stream, source, roots).await
}

/// [`over_tls`] with the certificate authorities named by the caller,
/// which in the app is nobody but [`over_tls`].
async fn over_tls_trusting<S>(
    stream: S,
    source: PriceSource,
    roots: rustls::RootCertStore,
) -> Result<TlsStream<S>, AskFailure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| AskFailure::NotTrusted)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    // The exchange below is HTTP/1.1 and nothing newer.
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let name = ServerName::try_from(source.host()).map_err(|_| AskFailure::NotTrusted)?;
    TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
        .map_err(|_| AskFailure::NotTrusted)
}

/// Sends `source`'s request over `stream` and reads the answer's body.
pub(crate) async fn exchange<S>(mut stream: S, source: PriceSource) -> Result<Vec<u8>, AskFailure>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    stream
        .write_all(source.request().as_bytes())
        .await
        .map_err(|_| AskFailure::Unreadable)?;
    stream.flush().await.map_err(|_| AskFailure::Unreadable)?;
    let mut seen = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        // A connection that breaks is one that has ended: what matters is
        // whether a whole answer came before.
        let count = stream.read(&mut chunk).await.unwrap_or(0);
        seen.extend_from_slice(&chunk[..count]);
        if seen.len() > LONGEST_ANSWER {
            return Err(AskFailure::TooLong);
        }
        if let Some(body) = answer_in(&seen, count == 0)? {
            return Ok(body);
        }
        if count == 0 {
            return Err(AskFailure::Unreadable);
        }
    }
}

/// The body of the answer in `seen`, what has come back so far, if all of
/// it has come: `None` while more is to be read. `ended` says that nothing
/// more will come.
///
/// This reads bytes from outside. It takes an answer with status 200
/// whose body is of a stated length, or in chunks, or runs to the end of
/// the connection, and refuses everything else.
pub fn answer_in(seen: &[u8], ended: bool) -> Result<Option<Vec<u8>>, AskFailure> {
    let mut headers = [httparse::EMPTY_HEADER; 64];
    let mut response = httparse::Response::new(&mut headers);
    let head = match response.parse(seen) {
        Ok(httparse::Status::Complete(head)) => head,
        Ok(httparse::Status::Partial) if !ended => return Ok(None),
        _ => return Err(AskFailure::Unreadable),
    };
    let status = response.code.ok_or(AskFailure::Unreadable)?;
    if status != 200 {
        return Err(AskFailure::Refused(status));
    }
    let mut length = None;
    let mut chunked = false;
    for header in response.headers.iter() {
        let value = std::str::from_utf8(header.value)
            .map_err(|_| AskFailure::Unreadable)?
            .trim();
        if header.name.eq_ignore_ascii_case("content-length") {
            if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(AskFailure::Unreadable);
            }
            let stated: usize = value.parse().map_err(|_| AskFailure::TooLong)?;
            if stated > LONGEST_ANSWER {
                return Err(AskFailure::TooLong);
            }
            length = Some(stated);
        } else if header.name.eq_ignore_ascii_case("transfer-encoding") {
            if !value.eq_ignore_ascii_case("chunked") {
                return Err(AskFailure::Unreadable);
            }
            chunked = true;
        } else if header.name.eq_ignore_ascii_case("content-encoding")
            && !value.eq_ignore_ascii_case("identity")
        {
            // Asked for as it is, not compressed.
            return Err(AskFailure::Unreadable);
        }
    }
    let body = &seen[head..];
    if chunked {
        return out_of_chunks(body, ended);
    }
    match length {
        Some(length) if body.len() >= length => Ok(Some(body[..length].to_vec())),
        Some(_) if ended => Err(AskFailure::Unreadable),
        Some(_) => Ok(None),
        // No length: the body is what comes until the connection ends.
        None if ended => Ok(Some(body.to_vec())),
        None => Ok(None),
    }
}

/// A body sent in chunks, put together: each chunk is its length in
/// hexadecimal, a line end, that many bytes and a line end, and a chunk of
/// no length is the last.
fn out_of_chunks(mut rest: &[u8], ended: bool) -> Result<Option<Vec<u8>>, AskFailure> {
    let more = |ended: bool| {
        if ended {
            Err(AskFailure::Unreadable)
        } else {
            Ok(None)
        }
    };
    let mut body = Vec::new();
    loop {
        let Some(line_end) = rest.windows(2).position(|pair| pair == b"\r\n") else {
            // A length is a few digits; a line that never ends is no chunk.
            if rest.len() > 64 {
                return Err(AskFailure::Unreadable);
            }
            return more(ended);
        };
        let line = std::str::from_utf8(&rest[..line_end]).map_err(|_| AskFailure::Unreadable)?;
        // Anything after a semicolon is a note on the chunk, and is left.
        let digits = line.split(';').next().unwrap_or("").trim();
        if digits.is_empty() || digits.len() > 8 {
            return Err(AskFailure::Unreadable);
        }
        let length = usize::from_str_radix(digits, 16).map_err(|_| AskFailure::Unreadable)?;
        rest = &rest[line_end + 2..];
        if length == 0 {
            return Ok(Some(body));
        }
        if body.len() + length > LONGEST_ANSWER {
            return Err(AskFailure::TooLong);
        }
        if rest.len() < length + 2 {
            return more(ended);
        }
        if &rest[length..length + 2] != b"\r\n" {
            return Err(AskFailure::Unreadable);
        }
        body.extend_from_slice(&rest[..length]);
        rest = &rest[length + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(answer: &[u8]) -> Result<Option<Vec<u8>>, AskFailure> {
        answer_in(answer, true)
    }

    #[test]
    fn a_request_names_its_host_and_nothing_of_the_wallet() {
        for source in PriceSource::IN_ORDER {
            let request = source.request();
            assert!(request.contains(&format!("\r\nHost: {}\r\n", source.host())));
            assert!(request.contains("\r\nConnection: close\r\n"));
            assert!(request.contains("\r\nAccept-Encoding: identity\r\n"));
            // The same every time it is made.
            assert_eq!(request, source.request());
        }
        assert!(PriceSource::Kraken
            .request()
            .starts_with("GET /0/public/Ticker?pair=XMRUSD HTTP/1.1\r\n"));
        assert!(PriceSource::CoinGecko
            .request()
            .starts_with("GET /api/v3/simple/price?ids=monero&vs_currencies=usd HTTP/1.1\r\n"));
        let asked = PriceSource::Hyperliquid.request();
        assert!(asked.starts_with("POST /info HTTP/1.1\r\n"));
        assert!(asked.contains("\r\nContent-Length: 18\r\n"));
        assert!(asked.ends_with("\r\n\r\n{\"type\":\"allMids\"}"));
    }

    #[test]
    fn an_answer_of_a_stated_length_is_read_when_all_of_it_is_there() {
        let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        assert_eq!(whole(answer), Ok(Some(b"hello".to_vec())));
        // Byte by byte, nothing is taken for the answer before its end.
        for cut in 0..answer.len() {
            assert_eq!(answer_in(&answer[..cut], false), Ok(None), "{cut}");
            assert_eq!(
                answer_in(&answer[..cut], true),
                Err(AskFailure::Unreadable),
                "{cut}"
            );
        }
        // What comes after the stated length is not part of it.
        assert_eq!(
            whole(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nhello"),
            Ok(Some(b"he".to_vec()))
        );
    }

    #[test]
    fn an_answer_in_chunks_is_put_together() {
        let answer =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\nA;x=y\r\n:\"0123456\"\r\n1\r\n}\r\n0\r\n\r\n";
        assert_eq!(whole(answer), Ok(Some(b"{\"a\":\"0123456\"}".to_vec())));
        for cut in 0..answer.len() - 2 {
            assert_eq!(answer_in(&answer[..cut], false), Ok(None), "{cut}");
            assert_eq!(
                answer_in(&answer[..cut], true),
                Err(AskFailure::Unreadable),
                "{cut}"
            );
        }
    }

    #[test]
    fn an_answer_without_a_length_runs_to_the_end_of_the_connection() {
        let answer = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{}";
        assert_eq!(answer_in(answer, false), Ok(None));
        assert_eq!(whole(answer), Ok(Some(b"{}".to_vec())));
    }

    #[test]
    fn anything_but_a_plain_answer_with_status_200_is_refused() {
        assert_eq!(
            whole(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"),
            Err(AskFailure::Refused(403))
        );
        assert_eq!(
            whole(b"HTTP/1.1 429 Too Many Requests\r\n\r\n"),
            Err(AskFailure::Refused(429))
        );
        for answer in [
            &b""[..],
            b"hello",
            b"HTTP/1.1 200 OK\r\nContent-Length: five\r\n\r\nhello",
            b"HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\nhello",
            b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 2\r\n\r\nhi",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nhi\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhiXX0\r\n\r\n",
        ] {
            assert_eq!(whole(answer), Err(AskFailure::Unreadable), "{answer:?}");
        }
        assert_eq!(
            whole(b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n"),
            Err(AskFailure::TooLong)
        );
        assert_eq!(
            whole(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nfffffff\r\n"),
            Err(AskFailure::TooLong)
        );
    }

    /// What comes back from a host is input from outside. Whatever it is,
    /// it is read as a whole answer or refused, and while more may come
    /// nothing is taken for an answer that the rest could change.
    #[test]
    fn made_up_answers_over_http_are_read_or_refused() {
        let samples: [&[u8]; 8] = [
            b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{}",
            b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999999999999\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffff\r\n",
            b"HTTP/1.0 200\r\n\r\n",
            b"\r\n\r\n",
        ];
        veil_test_guard::fuzz::bytes("http answer", &samples, 3000, |answer| {
            match answer_in(answer, true) {
                // A body is a part of what came, never more.
                Ok(Some(body)) => assert!(body.len() <= answer.len()),
                // At the end there is an answer or there is none.
                Ok(None) => panic!("neither an answer nor a refusal: {answer:?}"),
                Err(_) => {}
            }
            // With more to come: if a body is taken already, the same body
            // is taken once nothing more comes.
            if let Ok(Some(body)) = answer_in(answer, false) {
                assert_eq!(answer_in(answer, true), Ok(Some(body)));
            }
        });
    }
}
