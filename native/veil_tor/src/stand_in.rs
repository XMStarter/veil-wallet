//! A stand-in for the Tor network, for tests.
//!
//! [`StandIn`] runs the same loopback SOCKS listeners as [`TorService`],
//! with the same rules, but carries a connection to a port on this machine
//! instead of into Tor. A test maps an onion name to a local port, points
//! the code under test at the listeners, and afterwards reads which targets
//! were asked for and through which listener.
//!
//! It can also lose a connection on purpose, at a chosen point of the
//! exchange ([`StandIn::cut_once`]), and lose the network under Tor
//! ([`StandIn::set_network`]), so that what the wallet does when Tor or a
//! node drops away in the middle of its work can be tested without a
//! network.
//!
//! It exists only with the `stand-in` feature, which no app build enables.
//!
//! [`TorService`]: crate::TorService

use std::collections::HashMap;
use std::io;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::TcpStream;
use tokio::sync::watch;

use crate::outside::{self, AskFailure, PriceAsker, PriceSource};
use crate::service::{Purpose, State, Status};
use crate::socks::{self, ConnectFailure, Connector, Flow};

/// One connection that was asked of the stand-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The listener the request arrived on.
    pub purpose: Purpose,
    pub host: String,
    pub port: u16,
}

/// What the wallet finds when it tries again after a connection was cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterCut {
    /// Only that connection was lost. A new one gets through.
    NodeReachable,
    /// The onion service is gone: its route is removed, as if by
    /// [`StandIn::unroute`].
    NodeGone,
    /// The network under Tor is gone, as if by [`StandIn::set_network`]:
    /// no node can be reached, and the stand-in says that Tor has lost its
    /// network from the next connection it is asked for.
    NetworkLost,
}

/// Where a connection is cut. Bytes are counted from the moment the cut is
/// armed, over every connection to its node, and are whatever travels on
/// the connection: the wallet library encrypts its exchange with a real
/// node, so a cut cannot be told to wait for a particular request by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutPoint {
    /// In the middle of what the node sends: this many bytes still come
    /// back, and then the connection is closed. With a number larger than
    /// the small answers that open an exchange and smaller than a download
    /// of blocks, this is a synchronisation losing its connection part way.
    AfterReplyBytes(usize),
    /// After the wallet has sent this many bytes. What it sends reaches the
    /// node, the rest of its request included; nothing more comes back, and
    /// a moment later the connection is closed. With a number larger than
    /// the opening of an exchange and smaller than a transaction, this is a
    /// transaction that reached the node while its sender never learned so.
    AfterRequestBytes(usize),
    /// When the wallet has sent this many bytes. They reach the node; what
    /// the wallet sends after them does not, and the connection is closed
    /// at once. With a number larger than the opening of an exchange and a
    /// first question, and smaller than those and a transaction together,
    /// this is a transaction cut off on its way: the node never has it,
    /// and its sender cannot know that.
    BeforeMoreRequestBytes(usize),
}

/// A cut that has been asked for and has not happened yet.
struct Cut {
    host: String,
    port: u16,
    at: CutPoint,
    after: AfterCut,
    /// Bytes seen since the cut was armed, in the direction it counts.
    seen: usize,
}

/// Loopback SOCKS listeners that lead to local ports instead of into Tor.
///
/// A clone is a second handle to the same listeners, so a test can hand one
/// to the code under test and keep one to steer and inspect. The listeners
/// close when the last handle is dropped.
#[derive(Clone)]
pub struct StandIn {
    shared: Arc<Shared>,
    sync_port: u16,
    broadcast_port: u16,
    runner: Arc<Runner>,
    sync_flow: Arc<Flow>,
}

/// Owns the threads the listeners run on.
struct Runner {
    shutdown: watch::Sender<bool>,
    runtime: Mutex<Option<tokio::runtime::Runtime>>,
}

impl Drop for Runner {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_timeout(Duration::from_secs(5));
        }
    }
}

struct Shared {
    ready: AtomicBool,
    /// Whether there is a network under Tor.
    network: AtomicBool,
    /// Whether the last connection that said anything about the network
    /// said that it is gone.
    lost: AtomicBool,
    routes: Mutex<HashMap<(String, u16), u16>>,
    /// The local port each price source leads to. A source without one
    /// cannot be reached.
    price_routes: Mutex<HashMap<PriceSource, u16>>,
    /// Every price source asked so far, in order.
    prices_asked: Mutex<Vec<PriceSource>>,
    requests: Mutex<Vec<Request>>,
    /// Every node asked whether it is there, in the order the questions
    /// were dealt with. Kept apart from `requests`: nothing is carried
    /// for such a question.
    asked_whether_there: Mutex<Vec<Request>>,
    cut: Mutex<Option<Cut>>,
    cuts: AtomicU32,
    /// How many bytes a second a node's answers pass at. Zero is no limit.
    reply_rate: AtomicUsize,
}

impl Shared {
    /// Counts `count` bytes on their way to `host:port`. Returns the armed
    /// cut if this is where it happens.
    fn sent_to_node(&self, host: &str, port: u16, count: usize) -> Option<Cut> {
        let mut armed = lock(&self.cut);
        let cut = armed.as_mut()?;
        let CutPoint::AfterRequestBytes(limit) = cut.at else {
            return None;
        };
        if cut.host != host || cut.port != port {
            return None;
        }
        cut.seen += count;
        if cut.seen >= limit {
            armed.take()
        } else {
            None
        }
    }

    /// Counts `count` bytes on their way to `host:port` for a cut that
    /// stops a request part way. Returns the armed cut, and how many of
    /// these bytes may still pass, if this is where it happens.
    fn request_cut_off(&self, host: &str, port: u16, count: usize) -> Option<(Cut, usize)> {
        let mut armed = lock(&self.cut);
        let cut = armed.as_mut()?;
        let CutPoint::BeforeMoreRequestBytes(limit) = cut.at else {
            return None;
        };
        if cut.host != host || cut.port != port {
            return None;
        }
        let before = cut.seen;
        cut.seen += count;
        if cut.seen >= limit {
            armed.take().map(|cut| (cut, limit - before))
        } else {
            None
        }
    }

    /// Counts `count` bytes that came back from `host:port`. Returns the
    /// armed cut, and how many of these bytes may still pass, if this is
    /// where it happens.
    fn sent_by_node(&self, host: &str, port: u16, count: usize) -> Option<(Cut, usize)> {
        let mut armed = lock(&self.cut);
        let cut = armed.as_mut()?;
        let CutPoint::AfterReplyBytes(limit) = cut.at else {
            return None;
        };
        if cut.host != host || cut.port != port {
            return None;
        }
        let before = cut.seen;
        cut.seen += count;
        if cut.seen >= limit {
            armed.take().map(|cut| (cut, limit - before))
        } else {
            None
        }
    }

    /// Records that `cut` has happened and leaves behind what it asked for.
    fn after(&self, cut: &Cut) {
        match cut.after {
            AfterCut::NodeReachable => {}
            AfterCut::NodeGone => {
                lock(&self.routes).remove(&(cut.host.clone(), cut.port));
            }
            AfterCut::NetworkLost => self.network.store(false, Ordering::SeqCst),
        }
        self.cuts.fetch_add(1, Ordering::SeqCst);
    }
}

impl StandIn {
    /// Binds the listeners. The stand-in starts out ready, like Tor after
    /// its bootstrap; see [`StandIn::set_ready`].
    pub fn start() -> io::Result<StandIn> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("veil-tor-stand-in")
            .enable_all()
            .build()?;
        let shared = Arc::new(Shared {
            ready: AtomicBool::new(true),
            network: AtomicBool::new(true),
            lost: AtomicBool::new(false),
            routes: Mutex::new(HashMap::new()),
            price_routes: Mutex::new(HashMap::new()),
            prices_asked: Mutex::new(Vec::new()),
            requests: Mutex::new(Vec::new()),
            asked_whether_there: Mutex::new(Vec::new()),
            cut: Mutex::new(None),
            cuts: AtomicU32::new(0),
            reply_rate: AtomicUsize::new(0),
        });
        let (shutdown, shutdown_rx) = watch::channel(false);

        let (sync, broadcast) = runtime.block_on(async {
            let sync = socks::bind_loopback().await?;
            let broadcast = socks::bind_loopback().await?;
            Ok::<_, io::Error>((sync, broadcast))
        })?;
        let (sync_listener, sync_addr) = sync;
        let (broadcast_listener, broadcast_addr) = broadcast;

        let sync_flow = Flow::new();
        for (listener, purpose, flow) in [
            (sync_listener, Purpose::Sync, Arc::clone(&sync_flow)),
            (broadcast_listener, Purpose::Broadcast, Flow::new()),
        ] {
            runtime.spawn(socks::serve(
                listener,
                Arc::new(LocalConnector {
                    shared: Arc::clone(&shared),
                    purpose,
                    only_asking: false,
                }),
                flow,
                shutdown_rx.clone(),
            ));
        }

        Ok(StandIn {
            shared,
            sync_port: sync_addr.port(),
            broadcast_port: broadcast_addr.port(),
            runner: Arc::new(Runner {
                shutdown,
                runtime: Mutex::new(Some(runtime)),
            }),
            sync_flow,
        })
    }

    /// Makes `onion_host:onion_port` lead to `local_port` on `127.0.0.1`.
    /// A target without a route is answered as an unreachable onion service.
    pub fn route(&self, onion_host: &str, onion_port: u16, local_port: u16) {
        lock(&self.shared.routes).insert((onion_host.to_ascii_lowercase(), onion_port), local_port);
    }

    /// Removes a route: the onion service stops being reachable.
    /// Connections that are already open stay open.
    pub fn unroute(&self, onion_host: &str, onion_port: u16) {
        lock(&self.shared.routes).remove(&(onion_host.to_ascii_lowercase(), onion_port));
    }

    /// Arms one cut, replacing an earlier one that has not happened.
    ///
    /// The connection to `onion_host:onion_port` that reaches `at` is
    /// closed there, whether it was open already or is opened later, and
    /// `after` is what the wallet finds when it tries again.
    /// [`StandIn::cuts`] tells whether it has happened.
    pub fn cut_once(&self, onion_host: &str, onion_port: u16, at: CutPoint, after: AfterCut) {
        *lock(&self.shared.cut) = Some(Cut {
            host: onion_host.to_ascii_lowercase(),
            port: onion_port,
            at,
            after,
            seen: 0,
        });
    }

    /// Lets what nodes send back pass at no more than `bytes_per_second`,
    /// on every connection, from now on; `None` lifts the limit. Tor is
    /// slow, and a test of what happens in the middle of a long download
    /// needs the download to take a while.
    pub fn limit_replies(&self, bytes_per_second: Option<usize>) {
        self.shared
            .reply_rate
            .store(bytes_per_second.unwrap_or(0), Ordering::SeqCst);
    }

    /// How many connections have been cut so far.
    pub fn cuts(&self) -> u32 {
        self.shared.cuts.load(Ordering::SeqCst)
    }

    /// Switches between Tor being ready and Tor still bootstrapping. While
    /// not ready, every request is refused at once, as [`TorService`] does.
    ///
    /// [`TorService`]: crate::TorService
    pub fn set_ready(&self, ready: bool) {
        self.shared.ready.store(ready, Ordering::SeqCst);
    }

    /// Takes the network from under Tor, or gives it back.
    ///
    /// Like [`TorService`], the stand-in does not notice either by itself.
    /// Without a network every connection asked for fails, and from the
    /// first that does the state is [`State::Lost`]. It stays so until a
    /// connection gets through to a node. A target without a route says
    /// nothing either way, like the timeout a service that is not there
    /// can end in.
    ///
    /// [`TorService`]: crate::TorService
    pub fn set_network(&self, there: bool) {
        self.shared.network.store(there, Ordering::SeqCst);
    }

    /// Makes `source` lead to `local_port` on `127.0.0.1`, where a test
    /// answers in its place, over plain HTTP: the stand-in has no
    /// certificate to show. A source without a route cannot be reached.
    pub fn route_price(&self, source: PriceSource, local_port: u16) {
        lock(&self.shared.price_routes).insert(source, local_port);
    }

    /// Removes a route: the source stops being reachable.
    pub fn unroute_price(&self, source: PriceSource) {
        lock(&self.shared.price_routes).remove(&source);
    }

    /// Every price source asked so far, in order, whether it could be
    /// reached or not.
    pub fn prices_asked(&self) -> Vec<PriceSource> {
        lock(&self.shared.prices_asked).clone()
    }

    /// What [`TorService::price_asker`] is for the real Tor: the same
    /// request and the same reading of the answer, with a local port in
    /// the place of the host and no TLS.
    ///
    /// [`TorService::price_asker`]: crate::TorService::price_asker
    pub fn price_asker(&self) -> PriceAsker {
        let shared = Arc::clone(&self.shared);
        // Not the runner itself: an asker somebody kept must not keep the
        // stand-in's threads alive.
        let runner = Arc::downgrade(&self.runner);
        PriceAsker::new(move |source| {
            let (answer, receiver) = std::sync::mpsc::channel();
            lock(&shared.prices_asked).push(source);
            if !shared.ready.load(Ordering::SeqCst) {
                let _ = answer.send(Err(AskFailure::NotReady));
                return receiver;
            }
            let unreachable = |why: &str| Err(AskFailure::Unreachable(why.to_owned()));
            if !shared.network.load(Ordering::SeqCst) {
                let _ = answer.send(unreachable("no network"));
                return receiver;
            }
            let Some(local_port) = lock(&shared.price_routes).get(&source).copied() else {
                let _ = answer.send(unreachable("no such host"));
                return receiver;
            };
            let Some(runner) = runner.upgrade() else {
                let _ = answer.send(Err(AskFailure::Stopped));
                return receiver;
            };
            let Some(handle) = lock(&runner.runtime)
                .as_ref()
                .map(|runtime| runtime.handle().clone())
            else {
                let _ = answer.send(Err(AskFailure::Stopped));
                return receiver;
            };
            handle.spawn(async move {
                use tokio_util::compat::TokioAsyncReadCompatExt;
                let asked = tokio::time::timeout(outside::ASK_TIMEOUT, async {
                    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, local_port))
                        .await
                        .map_err(|_| AskFailure::Unreachable("connection refused".to_owned()))?;
                    outside::exchange(stream.compat(), source).await
                })
                .await
                .unwrap_or(Err(AskFailure::TimedOut));
                let _ = answer.send(asked);
            });
            receiver
        })
    }

    /// What passes through the sync listener, as [`TorService::sync_flow`]
    /// gives it for the real Tor.
    ///
    /// [`TorService::sync_flow`]: crate::TorService::sync_flow
    pub fn sync_flow(&self) -> Arc<Flow> {
        Arc::clone(&self.sync_flow)
    }

    /// What [`TorService::ask_whether_there`] is for the real Tor: a
    /// connection opened to each node's local port and closed again. A
    /// node without a route, and any node while there is no network or
    /// Tor is not ready, answers no at once. The questions are listed by
    /// [`StandIn::asked_whether_there`] and not among the requests.
    ///
    /// [`TorService::ask_whether_there`]: crate::TorService::ask_whether_there
    pub fn ask_whether_there(
        &self,
        nodes: Vec<(String, u16)>,
    ) -> std::sync::mpsc::Receiver<(usize, bool)> {
        let Some(handle) = lock(&self.runner.runtime)
            .as_ref()
            .map(|runtime| runtime.handle().clone())
        else {
            return std::sync::mpsc::channel().1;
        };
        let connector = Arc::new(LocalConnector {
            shared: Arc::clone(&self.shared),
            purpose: Purpose::Sync,
            only_asking: true,
        });
        socks::ask_whether_there(&handle, &connector, nodes)
    }

    /// Every node asked whether it is there so far, by
    /// [`StandIn::ask_whether_there`], in the order the questions were
    /// dealt with.
    pub fn asked_whether_there(&self) -> Vec<Request> {
        lock(&self.shared.asked_whether_there).clone()
    }

    /// Every onion target asked for so far, in order. Requests the listener
    /// itself refuses, such as a target that is not an onion name, never get
    /// this far and are not listed.
    pub fn requests(&self) -> Vec<Request> {
        lock(&self.shared.requests).clone()
    }

    /// Forgets the requests seen so far.
    pub fn clear_requests(&self) {
        lock(&self.shared.requests).clear();
    }

    /// The loopback port of the SOCKS listener for `purpose`.
    pub fn socks_port(&self, purpose: Purpose) -> u16 {
        match purpose {
            Purpose::Sync => self.sync_port,
            Purpose::Broadcast => self.broadcast_port,
        }
    }

    /// The state a [`TorService`] would report.
    ///
    /// [`TorService`]: crate::TorService
    pub fn status(&self) -> Status {
        if !self.shared.ready.load(Ordering::SeqCst) {
            Status {
                state: State::Bootstrapping,
                percent: 0,
                message: None,
            }
        } else if self.shared.lost.load(Ordering::SeqCst) {
            Status {
                state: State::Lost,
                percent: 100,
                message: Some("error connecting to Tor".to_owned()),
            }
        } else {
            Status {
                state: State::Ready,
                percent: 100,
                message: None,
            }
        }
    }

    /// Closes the listeners while the stand-in keeps reporting whatever
    /// state it was in, like a Tor client that has died without anyone
    /// noticing yet. Connections to the ports are refused from then on.
    pub fn close_listeners(&self) {
        let _ = self.runner.shutdown.send(true);
        if let Some(runtime) = lock(&self.runner.runtime).take() {
            runtime.shutdown_timeout(Duration::from_secs(5));
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Opens local connections where the Tor client would open onion streams.
struct LocalConnector {
    shared: Arc<Shared>,
    purpose: Purpose,
    /// Whether this one opens connections only to see whether a node is
    /// there. They are listed apart from the requests.
    only_asking: bool,
}

impl Connector for LocalConnector {
    type Stream = DuplexStream;

    async fn connect(&self, onion_host: &str, port: u16) -> Result<DuplexStream, ConnectFailure> {
        let record = if self.only_asking {
            &self.shared.asked_whether_there
        } else {
            &self.shared.requests
        };
        lock(record).push(Request {
            purpose: self.purpose,
            host: onion_host.to_owned(),
            port,
        });
        if !self.shared.ready.load(Ordering::SeqCst) {
            return Err(ConnectFailure::General);
        }
        if !self.shared.network.load(Ordering::SeqCst) {
            self.shared.lost.store(true, Ordering::SeqCst);
            return Err(ConnectFailure::NetworkUnreachable);
        }
        let local_port = lock(&self.shared.routes)
            .get(&(onion_host.to_owned(), port))
            .copied()
            .ok_or(ConnectFailure::HostUnreachable)?;
        let node = TcpStream::connect((Ipv4Addr::LOCALHOST, local_port))
            .await
            .map_err(|_| ConnectFailure::HostUnreachable)?;
        // A node was reached, so the network is there.
        self.shared.lost.store(false, Ordering::SeqCst);
        let (near, far) = tokio::io::duplex(RELAY_BUFFER);
        tokio::spawn(relay(
            far,
            node,
            Arc::clone(&self.shared),
            onion_host.to_owned(),
            port,
        ));
        Ok(near)
    }
}

const RELAY_BUFFER: usize = 64 * 1024;
/// How long a connection cut by [`CutPoint::AfterRequestBytes`] goes on
/// carrying the wallet's request to the node before it is closed.
const TIME_TO_FINISH_A_REQUEST: Duration = Duration::from_millis(500);

/// Carries one connection between the wallet's side and the local port,
/// and cuts it when an armed cut says so.
async fn relay(
    wallet: DuplexStream,
    mut node: TcpStream,
    shared: Arc<Shared>,
    host: String,
    port: u16,
) {
    let (mut from_wallet, mut to_wallet) = tokio::io::split(wallet);
    let (mut from_node, mut to_node) = node.split();
    let mut request = vec![0u8; RELAY_BUFFER];
    let mut reply = vec![0u8; RELAY_BUFFER];
    let mut wallet_open = true;
    // Set once the wallet has sent as much as a cut waits for: from then
    // on nothing comes back, and at the deadline the connection is closed.
    let mut silenced: Option<(Cut, tokio::time::Instant)> = None;

    loop {
        let deadline = silenced.as_ref().map(|(_, deadline)| *deadline);
        tokio::select! {
            read = from_wallet.read(&mut request), if wallet_open => {
                let count = match read {
                    Ok(count) if count > 0 => count,
                    _ => {
                        wallet_open = false;
                        let _ = to_node.shutdown().await;
                        continue;
                    }
                };
                if let Some((cut, pass)) = shared.request_cut_off(&host, port, count) {
                    let _ = to_node.write_all(&request[..pass]).await;
                    // The rest of the request goes nowhere, and dropping
                    // both ends closes the connection.
                    shared.after(&cut);
                    return;
                }
                if to_node.write_all(&request[..count]).await.is_err() {
                    break;
                }
                if silenced.is_none() {
                    if let Some(cut) = shared.sent_to_node(&host, port, count) {
                        let deadline = tokio::time::Instant::now() + TIME_TO_FINISH_A_REQUEST;
                        silenced = Some((cut, deadline));
                    }
                }
            }
            read = from_node.read(&mut reply) => {
                let count = match read {
                    Ok(count) if count > 0 => count,
                    _ => break,
                };
                if silenced.is_some() {
                    continue;
                }
                if let Some((cut, pass)) = shared.sent_by_node(&host, port, count) {
                    let _ = to_wallet.write_all(&reply[..pass]).await;
                    // Dropping both ends closes the connection in the
                    // middle of whatever was being said.
                    shared.after(&cut);
                    return;
                }
                if to_wallet.write_all(&reply[..count]).await.is_err() {
                    break;
                }
                let rate = shared.reply_rate.load(Ordering::SeqCst);
                if rate > 0 {
                    // Nothing passes either way meanwhile, which is close
                    // enough to a slow line for a wallet that asks and
                    // then waits for the answer.
                    tokio::time::sleep(Duration::from_secs_f64(count as f64 / rate as f64)).await;
                }
            }
            () = tokio::time::sleep_until(deadline.unwrap_or_else(tokio::time::Instant::now)),
                if deadline.is_some() =>
            {
                break;
            }
        }
    }
    if let Some((cut, _)) = &silenced {
        shared.after(cut);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream as StdStream};

    const ONION: &str = "2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen53wid.onion";

    /// A local server that answers one connection with `reply`.
    fn serve_once(reply: &'static [u8]) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.write_all(reply);
            }
        });
        port
    }

    /// SOCKS4a CONNECT, the dialect the wallet library speaks. Returns the
    /// stream and the reply code: 90 is granted, 91 refused.
    fn socks4a(socks_port: u16, host: &str, port: u16) -> (StdStream, u8) {
        let mut stream = StdStream::connect(("127.0.0.1", socks_port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut request = vec![4, 1];
        request.extend_from_slice(&port.to_be_bytes());
        request.extend_from_slice(&[0, 0, 0, 1, 0]);
        request.extend_from_slice(host.as_bytes());
        request.push(0);
        stream.write_all(&request).unwrap();
        let mut reply = [0u8; 8];
        stream.read_exact(&mut reply).unwrap();
        (stream, reply[1])
    }

    /// A local server that answers every request line, on any number of
    /// connections, with ten bytes.
    fn serve_digits() -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                std::thread::spawn(move || {
                    let mut request = [0u8; 64];
                    while let Ok(count @ 1..) = stream.read(&mut request) {
                        let lines = request[..count].iter().filter(|b| **b == b'\n').count();
                        for _ in 0..lines {
                            if stream.write_all(b"0123456789").is_err() {
                                return;
                            }
                        }
                    }
                });
            }
        });
        port
    }

    /// Reads until the other side closes.
    fn read_to_close(stream: &mut StdStream) -> Vec<u8> {
        let mut all = Vec::new();
        let _ = stream.read_to_end(&mut all);
        all
    }

    #[test]
    fn a_cut_closes_the_connection_part_way_through_the_reply() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        stand_in.cut_once(
            ONION,
            18081,
            CutPoint::AfterReplyBytes(14),
            AfterCut::NodeReachable,
        );
        let socks = stand_in.socks_port(Purpose::Sync);

        // The first answer is shorter than what may pass and arrives whole.
        let (mut stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 90);
        stream.write_all(b"GET /height\n").unwrap();
        let mut reply = [0u8; 10];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"0123456789");
        assert_eq!(stand_in.cuts(), 0);

        // Four bytes of the second arrive, and no more.
        stream.write_all(b"GET /blocks\n").unwrap();
        assert_eq!(read_to_close(&mut stream), b"0123");
        assert_eq!(stand_in.cuts(), 1);

        // It was armed once: the next connection is left alone.
        let (mut stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 90);
        stream.write_all(b"GET /blocks\n").unwrap();
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"0123456789");
        assert_eq!(stand_in.cuts(), 1);
    }

    #[test]
    fn bytes_are_counted_over_every_connection_to_the_node() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        stand_in.cut_once(
            ONION,
            18081,
            CutPoint::AfterReplyBytes(14),
            AfterCut::NodeReachable,
        );
        let socks = stand_in.socks_port(Purpose::Sync);

        let (mut first, _) = socks4a(socks, ONION, 18081);
        first.write_all(b"GET /height\n").unwrap();
        let mut reply = [0u8; 10];
        first.read_exact(&mut reply).unwrap();

        let (mut second, _) = socks4a(socks, ONION, 18081);
        second.write_all(b"GET /blocks\n").unwrap();
        assert_eq!(read_to_close(&mut second), b"0123");
        assert_eq!(stand_in.cuts(), 1);

        // The connection that was not cut still works.
        first.write_all(b"GET /height\n").unwrap();
        first.read_exact(&mut reply).unwrap();
    }

    #[test]
    fn a_cut_waits_for_its_own_node() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        stand_in.route(ONION, 18089, serve_digits());
        stand_in.cut_once(
            ONION,
            18089,
            CutPoint::AfterReplyBytes(0),
            AfterCut::NodeReachable,
        );

        let (mut stream, _) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        stream.write_all(b"GET /blocks\n").unwrap();
        let mut reply = [0u8; 10];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(stand_in.cuts(), 0);
    }

    /// A local server that reads twenty bytes, tells `received` so, and
    /// answers with ten.
    fn serve_after_twenty_bytes(received: std::sync::mpsc::Sender<Vec<u8>>) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut request = [0u8; 20];
            if stream.read_exact(&mut request).is_ok() {
                let _ = received.send(request.to_vec());
                let _ = stream.write_all(b"0123456789");
            }
        });
        port
    }

    #[test]
    fn a_request_can_reach_the_node_while_its_answer_is_lost() {
        let (received, node_received) = std::sync::mpsc::channel();
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_after_twenty_bytes(received));
        stand_in.cut_once(
            ONION,
            18081,
            CutPoint::AfterRequestBytes(8),
            AfterCut::NodeReachable,
        );

        let (mut stream, _) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        // The request crosses the mark in its first half; the second half
        // still gets through.
        stream.write_all(b"0123456789").unwrap();
        stream.flush().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        stream.write_all(b"abcdefghij").unwrap();

        assert_eq!(
            node_received.recv_timeout(Duration::from_secs(10)).unwrap(),
            b"0123456789abcdefghij"
        );
        assert_eq!(read_to_close(&mut stream), b"", "no answer comes back");
        assert_eq!(stand_in.cuts(), 1);
    }

    /// A local server that reads until its one connection is closed and
    /// then reports everything it was sent.
    fn serve_and_report(received: std::sync::mpsc::Sender<Vec<u8>>) -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut all = Vec::new();
            let _ = stream.read_to_end(&mut all);
            let _ = received.send(all);
        });
        port
    }

    #[test]
    fn a_request_can_be_cut_off_before_the_node_has_all_of_it() {
        let (received, node_received) = std::sync::mpsc::channel();
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_and_report(received));
        stand_in.cut_once(
            ONION,
            18081,
            CutPoint::BeforeMoreRequestBytes(14),
            AfterCut::NodeReachable,
        );

        let (mut stream, _) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        // The first part is short of the mark and passes whole. The second
        // crosses it: four of its bytes pass, the rest never arrive.
        stream.write_all(b"0123456789").unwrap();
        stream.flush().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(stand_in.cuts(), 0);
        let _ = stream.write_all(b"abcdefghij");

        assert_eq!(
            node_received.recv_timeout(Duration::from_secs(10)).unwrap(),
            b"0123456789abcd"
        );
        assert_eq!(read_to_close(&mut stream), b"", "no answer comes back");
        assert_eq!(stand_in.cuts(), 1);
    }

    #[test]
    fn after_a_cut_the_node_can_be_gone() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        stand_in.cut_once(
            ONION,
            18081,
            CutPoint::AfterReplyBytes(3),
            AfterCut::NodeGone,
        );
        let socks = stand_in.socks_port(Purpose::Sync);

        let (mut stream, _) = socks4a(socks, ONION, 18081);
        stream.write_all(b"GET /blocks\n").unwrap();
        assert_eq!(read_to_close(&mut stream), b"012");

        let (_stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 91, "the route is gone");
        assert_eq!(stand_in.status().state, State::Ready);
    }

    #[test]
    fn after_a_cut_the_network_can_be_gone() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        stand_in.cut_once(
            ONION,
            18081,
            CutPoint::AfterReplyBytes(3),
            AfterCut::NetworkLost,
        );
        let socks = stand_in.socks_port(Purpose::Sync);

        let (mut stream, _) = socks4a(socks, ONION, 18081);
        stream.write_all(b"GET /blocks\n").unwrap();
        assert_eq!(read_to_close(&mut stream), b"012");

        // Nobody has asked for a connection since, so nothing has shown
        // the loss yet.
        assert_eq!(stand_in.status().state, State::Ready);
        let (_stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 91);
        assert_eq!(stand_in.status().state, State::Lost);
    }

    /// The loss of the network shows from the first connection that fails
    /// for it, and its return from the first that reaches a node. A
    /// target that leads nowhere says nothing about the network.
    #[test]
    fn a_lost_network_shows_and_ends_with_a_connection() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        let socks = stand_in.socks_port(Purpose::Sync);

        stand_in.set_network(false);
        assert_eq!(stand_in.status().state, State::Ready);
        let (_stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 91);
        let status = stand_in.status();
        assert_eq!(status.state, State::Lost);
        assert!(status.message.is_some());

        stand_in.set_network(true);
        assert_eq!(stand_in.status().state, State::Lost, "nothing was asked");
        let (_stream, code) = socks4a(socks, ONION, 18089);
        assert_eq!(code, 91, "no route to this one");
        assert_eq!(stand_in.status().state, State::Lost);

        let (_stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 90);
        let status = stand_in.status();
        assert_eq!(status.state, State::Ready);
        assert_eq!(status.message, None);
    }

    #[test]
    fn an_unrouted_node_stops_answering() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_digits());
        let socks = stand_in.socks_port(Purpose::Sync);
        let (_stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 90);
        stand_in.unroute(ONION, 18081);
        let (_stream, code) = socks4a(socks, ONION, 18081);
        assert_eq!(code, 91);
    }

    #[test]
    fn a_routed_onion_target_reaches_the_local_port() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_once(b"node"));

        let (mut stream, code) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        assert_eq!(code, 90);
        let mut reply = [0u8; 4];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"node");
        assert_eq!(
            stand_in.requests(),
            vec![Request {
                purpose: Purpose::Sync,
                host: ONION.to_owned(),
                port: 18081,
            }]
        );
    }

    #[test]
    fn each_listener_reports_its_own_purpose() {
        let stand_in = StandIn::start().unwrap();
        let sync = stand_in.socks_port(Purpose::Sync);
        let broadcast = stand_in.socks_port(Purpose::Broadcast);
        assert_ne!(sync, broadcast);

        socks4a(broadcast, ONION, 18089);
        socks4a(sync, ONION, 18081);
        let purposes: Vec<Purpose> = stand_in.requests().iter().map(|r| r.purpose).collect();
        assert_eq!(purposes, vec![Purpose::Broadcast, Purpose::Sync]);

        stand_in.clear_requests();
        assert!(stand_in.requests().is_empty());
    }

    #[test]
    fn an_unrouted_target_is_refused() {
        let stand_in = StandIn::start().unwrap();
        let (_stream, code) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        assert_eq!(code, 91);
        assert_eq!(stand_in.requests().len(), 1);
    }

    #[test]
    fn nothing_is_carried_while_not_ready() {
        let stand_in = StandIn::start().unwrap();
        stand_in.route(ONION, 18081, serve_once(b"node"));
        stand_in.set_ready(false);
        assert_eq!(stand_in.status().state, State::Bootstrapping);

        let (_stream, code) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        assert_eq!(code, 91);

        stand_in.set_ready(true);
        assert_eq!(stand_in.status().state, State::Ready);
        let (_stream, code) = socks4a(stand_in.socks_port(Purpose::Sync), ONION, 18081);
        assert_eq!(code, 90);
    }

    #[test]
    fn closed_listeners_refuse_connections() {
        let stand_in = StandIn::start().unwrap();
        let port = stand_in.socks_port(Purpose::Sync);
        stand_in.clone().close_listeners();
        assert!(StdStream::connect(("127.0.0.1", port)).is_err());
        assert_eq!(stand_in.status().state, State::Ready);
    }

    #[test]
    fn the_onion_only_rule_still_applies() {
        let stand_in = StandIn::start().unwrap();
        let (_stream, code) = socks4a(stand_in.socks_port(Purpose::Sync), "example.com", 80);
        assert_eq!(code, 91);
        assert!(
            stand_in.requests().is_empty(),
            "a clearnet name must be refused before it reaches the connector"
        );
    }
}
