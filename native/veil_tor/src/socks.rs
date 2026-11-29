//! A SOCKS listener on the loopback interface that forwards to Tor.
//!
//! The handshake is parsed by `tor-socksproto`, the same crate Arti's own
//! proxy uses, so both SOCKS5 and SOCKS4a clients are understood. The Monero
//! wallet library speaks SOCKS4a by default.
//!
//! Only `CONNECT` to a `.onion` hostname is served. Everything else is
//! answered with a SOCKS error and closed.

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tor_socksproto::{
    Buffer, Handshake as _, NextStep, SocksCmd, SocksProxyHandshake, SocksRequest, SocksStatus,
};

use crate::onion::onion_hostname;

/// How long a client may take to finish the SOCKS handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(20);

/// How long an onion service is waited for when it is only asked whether
/// it is there ([`ask_whether_there`]). The wallet library waits as long
/// for a node it connects to.
const ASK_FOR: Duration = Duration::from_secs(20);

/// What passes through one listener, for whoever has to know whether the
/// other side still says anything: how much has come back so far, and a
/// way to close what is open.
///
/// The wallet library waits three and a half minutes for a node that has
/// stopped talking in the middle of an answer. Nothing but the listener
/// sees that nothing comes, and nothing but the listener can end the
/// wait: a connection closed here fails in the library at once.
#[derive(Debug)]
pub struct Flow {
    received: AtomicU64,
    hang_up: watch::Sender<u64>,
}

impl Flow {
    pub(crate) fn new() -> Arc<Flow> {
        Arc::new(Flow {
            received: AtomicU64::new(0),
            hang_up: watch::channel(0).0,
        })
    }

    /// How many bytes have come back through the listener, on all its
    /// connections, since it was opened.
    pub fn received(&self) -> u64 {
        self.received.load(Ordering::SeqCst)
    }

    /// Closes every connection the listener carries at this moment. One
    /// made afterwards is carried as before.
    pub fn hang_up(&self) {
        self.hang_up.send_modify(|times| *times += 1);
    }

    /// How many times [`Flow::hang_up`] was called.
    pub fn hung_up(&self) -> u64 {
        *self.hang_up.borrow()
    }
}

/// A stream whose incoming bytes are counted into a [`Flow`].
struct Counted<S> {
    inner: S,
    flow: Arc<Flow>,
}

impl<S: AsyncRead + Unpin> AsyncRead for Counted<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let read = Pin::new(&mut self.inner).poll_read(cx, buf);
        let came = buf.filled().len() - before;
        if came > 0 {
            self.flow.received.fetch_add(came as u64, Ordering::SeqCst);
        }
        read
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Counted<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Asks each of `targets` whether it is there: a connection is opened to
/// it, the way the listener would open one, and closed again without a
/// byte sent. All are asked at once. The answers arrive as they come,
/// each with its target's position: yes for one that took the connection,
/// no for one that did not within [`ASK_FOR`] or is no onion name.
///
/// The order of the answers is what this is for: a node that cannot be
/// reached costs the wallet library twenty seconds each time it is tried,
/// and tried one after the other a list that begins with two of them
/// costs forty before anything happens.
pub(crate) fn ask_whether_there<C: Connector>(
    runtime: &tokio::runtime::Handle,
    connector: &Arc<C>,
    targets: Vec<(String, u16)>,
) -> mpsc::Receiver<(usize, bool)> {
    let (answers, receiver) = mpsc::channel();
    for (position, (host, port)) in targets.into_iter().enumerate() {
        let connector = Arc::clone(connector);
        let answers = answers.clone();
        runtime.spawn(async move {
            let there = match crate::onion::onion_name(&host) {
                Some(host) => matches!(
                    tokio::time::timeout(ASK_FOR, connector.connect(&host, port)).await,
                    Ok(Ok(_))
                ),
                None => false,
            };
            // Nobody may be listening any more: the first answers were
            // enough.
            let _ = answers.send((position, there));
        });
    }
    receiver
}

/// Opens streams to onion services. Implemented by the Tor client, and by a
/// stand-in in tests so the listener can be tested without a network.
pub(crate) trait Connector: Send + Sync + 'static {
    type Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static;

    fn connect(
        &self,
        onion_host: &str,
        port: u16,
    ) -> impl Future<Output = Result<Self::Stream, ConnectFailure>> + Send;
}

/// Why a stream could not be opened, reduced to what a SOCKS reply can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectFailure {
    /// Tor is not ready, or the failure has no more specific description.
    General,
    /// Tor could not get to its own network.
    NetworkUnreachable,
    /// The onion service could not be reached.
    HostUnreachable,
    /// The attempt timed out.
    TimedOut,
    /// The target was rejected as not allowed.
    NotAllowed,
}

impl ConnectFailure {
    fn socks_status(self) -> SocksStatus {
        match self {
            ConnectFailure::General => SocksStatus::GENERAL_FAILURE,
            ConnectFailure::NetworkUnreachable => SocksStatus::NETWORK_UNREACHABLE,
            ConnectFailure::HostUnreachable => SocksStatus::HOST_UNREACHABLE,
            ConnectFailure::TimedOut => SocksStatus::TTL_EXPIRED,
            ConnectFailure::NotAllowed => SocksStatus::NOT_ALLOWED,
        }
    }
}

/// Binds a listener to an OS-chosen port on `127.0.0.1`.
pub(crate) async fn bind_loopback() -> io::Result<(TcpListener, SocketAddr)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let addr = listener.local_addr()?;
    Ok((listener, addr))
}

/// Accepts connections until `shutdown` changes or its sender is dropped.
pub(crate) async fn serve<C: Connector>(
    listener: TcpListener,
    connector: Arc<C>,
    flow: Arc<Flow>,
    mut shutdown: watch::Receiver<bool>,
) {
    loop {
        tokio::select! {
            _ = shutdown.changed() => return,
            accepted = listener.accept() => {
                let Ok((stream, peer)) = accepted else {
                    // Transient accept errors (for example, out of file
                    // descriptors) must not kill the listener.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                if !peer.ip().is_loopback() {
                    continue;
                }
                let connector = Arc::clone(&connector);
                let mut shutdown = shutdown.clone();
                let mut hang_up = flow.hang_up.subscribe();
                let flow = Arc::clone(&flow);
                tokio::spawn(async move {
                    // Dropping the connection's two ends closes it,
                    // whichever of these comes first.
                    tokio::select! {
                        _ = shutdown.changed() => {}
                        _ = hang_up.changed() => {}
                        _ = handle_client(stream, connector, flow) => {}
                    }
                });
            }
        }
    }
}

/// Serves one client. Errors only close that client's connection.
async fn handle_client<C: Connector>(mut client: TcpStream, connector: Arc<C>, flow: Arc<Flow>) {
    let _ = client.set_nodelay(true);

    let handshake = tokio::time::timeout(HANDSHAKE_TIMEOUT, read_request(&mut client)).await;
    let Ok(Ok((request, read_ahead))) = handshake else {
        return;
    };

    if request.command() != SocksCmd::CONNECT {
        refuse(&mut client, &request, SocksStatus::COMMAND_NOT_SUPPORTED).await;
        return;
    }
    let Some(host) = onion_hostname(request.addr()) else {
        refuse(&mut client, &request, SocksStatus::NOT_ALLOWED).await;
        return;
    };

    let mut upstream = match connector.connect(&host, request.port()).await {
        Ok(stream) => Counted {
            inner: stream,
            flow,
        },
        Err(failure) => {
            refuse(&mut client, &request, failure.socks_status()).await;
            return;
        }
    };

    let Ok(reply) = request.reply(SocksStatus::SUCCEEDED, None) else {
        return;
    };
    if client.write_all(&reply).await.is_err() {
        return;
    }
    if !read_ahead.is_empty() && upstream.write_all(&read_ahead).await.is_err() {
        return;
    }

    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
    let _ = upstream.shutdown().await;
}

/// Runs the SOCKS handshake and returns the request plus any bytes the
/// client sent after it.
async fn read_request(client: &mut TcpStream) -> io::Result<(SocksRequest, Vec<u8>)> {
    let mut handshake = SocksProxyHandshake::new();
    let mut buffer = Buffer::new();
    loop {
        match handshake.step(&mut buffer).map_err(invalid)? {
            NextStep::Send(data) => client.write_all(&data).await?,
            NextStep::Recv(mut recv) => {
                let received = client.read(recv.buf()).await?;
                recv.note_received(received).map_err(invalid)?;
            }
            NextStep::Finished(finished) => return Ok(finished.into_output_and_vec()),
        }
    }
}

async fn refuse(client: &mut TcpStream, request: &SocksRequest, status: SocksStatus) {
    if let Ok(reply) = request.reply(status, None) {
        let _ = client.write_all(&reply).await;
    }
    let _ = client.shutdown().await;
}

fn invalid(error: tor_socksproto::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    const ONION: &str = "2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen53wid.onion";

    /// Stands in for Tor: "connects" every onion target to a local echo
    /// server and records what it was asked for.
    struct EchoConnector {
        echo: SocketAddr,
        calls: AtomicUsize,
        last_target: Mutex<Option<(String, u16)>>,
        fail_with: Option<ConnectFailure>,
    }

    impl Connector for EchoConnector {
        type Stream = TcpStream;

        async fn connect(&self, onion_host: &str, port: u16) -> Result<TcpStream, ConnectFailure> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            *self.last_target.lock().unwrap() = Some((onion_host.to_owned(), port));
            if let Some(failure) = self.fail_with {
                return Err(failure);
            }
            TcpStream::connect(self.echo)
                .await
                .map_err(|_| ConnectFailure::General)
        }
    }

    struct Harness {
        socks: SocketAddr,
        connector: Arc<EchoConnector>,
        flow: Arc<Flow>,
        _shutdown: watch::Sender<bool>,
    }

    async fn start(fail_with: Option<ConnectFailure>) -> Harness {
        let echo_listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let echo = echo_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = echo_listener.accept().await {
                tokio::spawn(async move {
                    let (mut reader, mut writer) = stream.split();
                    let _ = tokio::io::copy(&mut reader, &mut writer).await;
                });
            }
        });

        let connector = Arc::new(EchoConnector {
            echo,
            calls: AtomicUsize::new(0),
            last_target: Mutex::new(None),
            fail_with,
        });
        let (listener, socks) = bind_loopback().await.unwrap();
        let (shutdown, shutdown_rx) = watch::channel(false);
        let flow = Flow::new();
        tokio::spawn(serve(
            listener,
            Arc::clone(&connector),
            Arc::clone(&flow),
            shutdown_rx,
        ));
        Harness {
            socks,
            connector,
            flow,
            _shutdown: shutdown,
        }
    }

    /// SOCKS5, no authentication, CONNECT to a hostname.
    async fn socks5_connect(socks: SocketAddr, host: &str, port: u16) -> (TcpStream, u8) {
        let mut stream = TcpStream::connect(socks).await.unwrap();
        stream.write_all(&[5, 1, 0]).await.unwrap();
        let mut method = [0u8; 2];
        stream.read_exact(&mut method).await.unwrap();
        assert_eq!(method, [5, 0]);

        let mut request = vec![5, 1, 0, 3, host.len() as u8];
        request.extend_from_slice(host.as_bytes());
        request.extend_from_slice(&port.to_be_bytes());
        stream.write_all(&request).await.unwrap();

        let mut head = [0u8; 4];
        stream.read_exact(&mut head).await.unwrap();
        let status = head[1];
        // Drain the bound address so the stream is positioned at payload.
        let rest = match head[3] {
            1 => 4 + 2,
            4 => 16 + 2,
            other => panic!("unexpected address type {other}"),
        };
        let mut skip = vec![0u8; rest];
        stream.read_exact(&mut skip).await.unwrap();
        (stream, status)
    }

    /// SOCKS5 CONNECT to an IPv4 literal; returns the reply status.
    async fn socks5_connect_ip(socks: SocketAddr, ip: [u8; 4], port: u16) -> u8 {
        let mut stream = TcpStream::connect(socks).await.unwrap();
        stream.write_all(&[5, 1, 0]).await.unwrap();
        let mut method = [0u8; 2];
        stream.read_exact(&mut method).await.unwrap();
        let mut request = vec![5, 1, 0, 1];
        request.extend_from_slice(&ip);
        request.extend_from_slice(&port.to_be_bytes());
        stream.write_all(&request).await.unwrap();
        let mut head = [0u8; 4];
        stream.read_exact(&mut head).await.unwrap();
        head[1]
    }

    /// SOCKS4a CONNECT to a hostname; returns the stream and the reply code.
    async fn socks4a_connect(socks: SocketAddr, host: &str, port: u16) -> (TcpStream, u8) {
        let mut stream = TcpStream::connect(socks).await.unwrap();
        let mut request = vec![4, 1];
        request.extend_from_slice(&port.to_be_bytes());
        request.extend_from_slice(&[0, 0, 0, 1]); // 0.0.0.x marks SOCKS4a
        request.push(0); // empty user id
        request.extend_from_slice(host.as_bytes());
        request.push(0);
        stream.write_all(&request).await.unwrap();
        let mut reply = [0u8; 8];
        stream.read_exact(&mut reply).await.unwrap();
        (stream, reply[1])
    }

    async fn assert_echo(stream: &mut TcpStream) {
        stream.write_all(b"veil").await.unwrap();
        let mut echoed = [0u8; 4];
        stream.read_exact(&mut echoed).await.unwrap();
        assert_eq!(&echoed, b"veil");
    }

    #[tokio::test]
    async fn listener_is_on_loopback() {
        let harness = start(None).await;
        assert!(harness.socks.ip().is_loopback());
        assert_ne!(harness.socks.port(), 0);
    }

    #[tokio::test]
    async fn socks5_onion_connect_is_relayed() {
        let harness = start(None).await;
        let (mut stream, status) = socks5_connect(harness.socks, ONION, 18081).await;
        assert_eq!(status, 0x00);
        assert_echo(&mut stream).await;
        assert_eq!(
            *harness.connector.last_target.lock().unwrap(),
            Some((ONION.to_owned(), 18081))
        );
    }

    #[tokio::test]
    async fn socks4a_onion_connect_is_relayed() {
        let harness = start(None).await;
        let (mut stream, code) = socks4a_connect(harness.socks, ONION, 18081).await;
        assert_eq!(code, 90, "SOCKS4 request granted");
        assert_echo(&mut stream).await;
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn clearnet_hostname_is_refused_without_connecting() {
        let harness = start(None).await;
        let (_stream, status) = socks5_connect(harness.socks, "example.com", 443).await;
        assert_eq!(status, 0x02, "connection not allowed by ruleset");
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn socks4a_clearnet_hostname_is_refused() {
        let harness = start(None).await;
        let (_stream, code) = socks4a_connect(harness.socks, "example.com", 443).await;
        assert_eq!(code, 91, "SOCKS4 request rejected");
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn ip_literal_is_refused_without_connecting() {
        let harness = start(None).await;
        let status = socks5_connect_ip(harness.socks, [203, 0, 113, 7], 443).await;
        assert_eq!(status, 0x02);
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn bind_command_is_refused() {
        let harness = start(None).await;
        let mut stream = TcpStream::connect(harness.socks).await.unwrap();
        stream.write_all(&[5, 1, 0]).await.unwrap();
        let mut method = [0u8; 2];
        stream.read_exact(&mut method).await.unwrap();
        // BIND (2) is not something Tor supports. Depending on where the
        // handshake rejects it, the client sees an error reply or a close.
        let mut request = vec![5, 2, 0, 3, ONION.len() as u8];
        request.extend_from_slice(ONION.as_bytes());
        request.extend_from_slice(&80u16.to_be_bytes());
        stream.write_all(&request).await.unwrap();
        let mut head = [0u8; 2];
        if stream.read_exact(&mut head).await.is_ok() {
            assert_ne!(head[1], 0x00, "BIND must not succeed");
        }
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn tor_failure_becomes_socks_error() {
        let harness = start(Some(ConnectFailure::HostUnreachable)).await;
        let (_stream, status) = socks5_connect(harness.socks, ONION, 18081).await;
        assert_eq!(status, 0x04, "host unreachable");
    }

    #[tokio::test]
    async fn garbage_handshake_is_dropped() {
        let harness = start(None).await;
        let mut stream = TcpStream::connect(harness.socks).await.unwrap();
        stream.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
        let mut sink = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut sink))
            .await
            .expect("connection must be closed, not left hanging");
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 0);
    }

    /// Whatever bytes a program on this machine sends the listener: it
    /// goes on serving, it ends the connection instead of holding it, and
    /// it asks Tor for nothing but an onion service.
    #[test]
    fn made_up_handshakes_reach_tor_for_onion_services_only() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let harness = runtime.block_on(start(None));

        let socks5 = |command: u8, kind: u8, target: &[u8], port: u16| {
            let mut bytes = vec![5, 1, 0, 5, command, 0, kind];
            bytes.extend_from_slice(target);
            bytes.extend_from_slice(&port.to_be_bytes());
            bytes
        };
        let named = |name: &str| {
            let mut target = vec![name.len() as u8];
            target.extend_from_slice(name.as_bytes());
            target
        };
        let socks4a = |name: &str| {
            let mut bytes = vec![4, 1, 0x46, 0xa1, 0, 0, 0, 1, 0];
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
            bytes
        };
        let mut with_password = vec![5, 1, 2, 1, 4];
        with_password.extend_from_slice(b"user\x04pass");
        with_password.extend_from_slice(&socks5(1, 3, &named(ONION), 18081)[3..]);
        let samples: Vec<Vec<u8>> = vec![
            socks5(1, 3, &named(ONION), 18081),
            socks5(1, 3, &named(&format!("{ONION}.")), 18081),
            socks5(1, 3, &named("example.com"), 443),
            socks5(1, 1, &[203, 0, 113, 7], 443),
            socks5(
                1,
                4,
                &[0x20, 1, 0xd, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
                443,
            ),
            socks5(2, 3, &named(ONION), 80),
            socks5(3, 3, &named(ONION), 80),
            socks5(0xf0, 3, &named(ONION), 80),
            socks4a(ONION),
            socks4a("example.com"),
            vec![4, 1, 0x01, 0xbb, 203, 0, 113, 7, 0],
            with_password,
            b"GET / HTTP/1.1\r\nHost: example.com\r\n\r\n".to_vec(),
        ];
        let samples: Vec<&[u8]> = samples.iter().map(Vec::as_slice).collect();

        // Every case is a connection of this test's own, and one more
        // where Tor is asked, and a system keeps the port of a closed
        // connection aside for a while: two minutes on Windows, which has
        // some sixteen thousand of them to give. Run for a minute as fast
        // as it would go, this test used them up there and could not
        // connect any more. After its first cases it therefore makes no
        // more than forty connections a second.
        const UNPACED: u64 = 400;
        const PACE: Duration = Duration::from_millis(25);
        let case = std::cell::Cell::new(0u64);
        let last = std::cell::Cell::new(std::time::Instant::now());

        veil_test_guard::fuzz::bytes("socks", &samples, UNPACED, |bytes| {
            if case.replace(case.get() + 1) >= UNPACED {
                std::thread::sleep(PACE.saturating_sub(last.get().elapsed()));
            }
            last.set(std::time::Instant::now());
            runtime.block_on(async {
                let mut stream = TcpStream::connect(harness.socks)
                    .await
                    .expect("the test's own connection to the listener");
                // The listener may hang up before everything is written.
                let _ = stream.write_all(bytes).await;
                let _ = stream.shutdown().await;
                let mut answer = Vec::new();
                tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut answer))
                    .await
                    .expect("a client that has said everything is not kept waiting")
                    .ok();
            });
            if let Some((host, _)) = harness.connector.last_target.lock().unwrap().as_ref() {
                assert!(host.ends_with(".onion"), "Tor was asked for {host:?}");
                assert!(host.parse::<std::net::IpAddr>().is_err(), "{host:?}");
            }
        });

        // It asked for something, or the samples went nowhere and this
        // showed nothing; and it still serves.
        assert_ne!(harness.connector.calls.load(Ordering::SeqCst), 0);
        runtime.block_on(async {
            let (mut stream, status) = socks5_connect(harness.socks, ONION, 18081).await;
            assert_eq!(status, 0x00);
            assert_echo(&mut stream).await;
        });
    }

    /// What comes back through the listener is counted, which is how
    /// somebody outside it can tell a node that has stopped talking.
    #[tokio::test]
    async fn what_comes_back_is_counted() {
        let harness = start(None).await;
        assert_eq!(harness.flow.received(), 0);
        let (mut stream, status) = socks5_connect(harness.socks, ONION, 18081).await;
        assert_eq!(status, 0x00);
        // The reply to the handshake is the listener's own and not counted.
        assert_eq!(harness.flow.received(), 0);
        assert_echo(&mut stream).await;
        assert_eq!(harness.flow.received(), 4);
        assert_echo(&mut stream).await;
        assert_eq!(harness.flow.received(), 8);
    }

    /// Hanging up closes what is open, so that a client waiting for an
    /// answer that never comes stops waiting; a connection made afterwards
    /// is carried like any other.
    #[tokio::test]
    async fn hanging_up_closes_what_is_open_and_nothing_else() {
        let harness = start(None).await;
        let (mut waiting, status) = socks5_connect(harness.socks, ONION, 18081).await;
        assert_eq!(status, 0x00);
        assert_echo(&mut waiting).await;

        assert_eq!(harness.flow.hung_up(), 0);
        harness.flow.hang_up();
        assert_eq!(harness.flow.hung_up(), 1);
        let mut rest = Vec::new();
        let ended = tokio::time::timeout(Duration::from_secs(5), waiting.read_to_end(&mut rest))
            .await
            .expect("a connection that was hung up ends");
        // Closed, in order or not; nothing more came either way.
        assert!(ended.is_err() || rest.is_empty(), "{rest:?}");

        let (mut later, status) = socks5_connect(harness.socks, ONION, 18081).await;
        assert_eq!(status, 0x00);
        assert_echo(&mut later).await;
    }

    /// Several services are asked at once whether they are there, and
    /// each answer says which it is of. Nothing but an onion name is
    /// asked at all.
    // The answers are waited for the way the core waits for them, which
    // holds a thread; the questions need another to run on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn services_are_asked_whether_they_are_there() {
        let harness = start(None).await;
        let answers = ask_whether_there(
            &tokio::runtime::Handle::current(),
            &harness.connector,
            vec![
                (ONION.to_owned(), 18081),
                ("example.com".to_owned(), 443),
                (format!("{ONION}."), 18089),
            ],
        );
        let mut heard: Vec<(usize, bool)> = (0..3)
            .map(|_| {
                answers
                    .recv_timeout(Duration::from_secs(10))
                    .expect("every target is answered for")
            })
            .collect();
        heard.sort();
        assert_eq!(heard, vec![(0, true), (1, false), (2, true)]);
        // Two connections were opened, and none to the host that is no
        // onion service.
        assert_eq!(harness.connector.calls.load(Ordering::SeqCst), 2);
        assert_eq!(harness.flow.received(), 0, "nothing was sent or read");

        let refusing = start(Some(ConnectFailure::HostUnreachable)).await;
        let answers = ask_whether_there(
            &tokio::runtime::Handle::current(),
            &refusing.connector,
            vec![(ONION.to_owned(), 18081)],
        );
        assert_eq!(
            answers.recv_timeout(Duration::from_secs(10)),
            Ok((0, false))
        );
    }

    #[tokio::test]
    async fn shutdown_stops_accepting() {
        let harness = start(None).await;
        harness._shutdown.send(true).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        let attempt = TcpStream::connect(harness.socks).await;
        if let Ok(mut stream) = attempt {
            // The OS may still complete the TCP handshake from the backlog;
            // what matters is that nothing answers.
            let _ = stream.write_all(&[5, 1, 0]).await;
            let mut method = [0u8; 2];
            let answered =
                tokio::time::timeout(Duration::from_millis(500), stream.read_exact(&mut method))
                    .await;
            assert!(!matches!(answered, Ok(Ok(_))), "listener must be stopped");
        }
    }
}
