//! The core against a stand-in for Tor.
//!
//! Nothing here leaves the machine. The tests that open a wallet need the
//! wallet library (`VEIL_WALLET_LIB`) and are skipped without it.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use veil_tor::{AfterCut, CutPoint, Purpose, StandIn, State};
use veil_wallet::{Error, Network, Wallet, WalletLibrary};

use crate::{Core, CoreError, Nodes, OnionNode, SyncAttempt};

use fake_node::FakeNode;

const PASSWORD: &str = "correct horse battery staple";
const SYNC_HOST: &str = "2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen53wid.onion";
const BROADCAST_HOST: &str = "duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion";
const SYNC_PORT: u16 = 18081;
const BROADCAST_PORT: u16 = 18089;
/// A third onion name, for a candidate that is neither.
const THIRD_HOST: &str = "vww6ybal4bd7szmgncyruucpgfkqahzddi37ktceo3ah7ngmcopnpyyd.onion";

fn nodes() -> Nodes {
    Nodes::separate(
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
    )
    .unwrap()
}

/// Loads the wallet library named by `VEIL_WALLET_LIB`, or skips the test.
/// `VEIL_REQUIRE_WALLET_LIB=1` turns the skip into a failure.
///
/// A test that waits for a session with a limit calls this first, although
/// the session loads the library itself: the first loading in a process
/// has taken over a minute as a Windows program on the owner's machine,
/// and that is no part of what such a test times. Once loaded, the
/// library stays, and the session's own loading costs nothing. A loading
/// that takes long says so, which shows with a test that fails.
fn wallet_library() -> Option<WalletLibrary> {
    match std::env::var_os("VEIL_WALLET_LIB") {
        Some(path) => {
            let started = std::time::Instant::now();
            let library = WalletLibrary::load(path).expect("wallet library loads");
            let took = started.elapsed();
            if took >= Duration::from_secs(5) {
                eprintln!("the wallet library took {} s to load", took.as_secs());
            }
            Some(library)
        }
        None => {
            assert!(
                std::env::var_os("VEIL_REQUIRE_WALLET_LIB").is_none(),
                "VEIL_WALLET_LIB is not set but the wallet library is required"
            );
            eprintln!("skipped: set VEIL_WALLET_LIB to the wallet library to run this test");
            None
        }
    }
}

/// A fresh directory for one test's wallet files, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let unique = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("veil-core-{name}-{}-{unique}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        TempDir(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A core with a new wallet on top of `stand_in`.
fn core_on(lib: &WalletLibrary, dir: &TempDir, stand_in: &StandIn) -> Core {
    let (wallet, _) = Wallet::create(lib, &dir.file("w"), PASSWORD, Network::Mainnet).unwrap();
    Core::with_transport(Box::new(stand_in.clone()), wallet, nodes()).unwrap()
}

#[test]
fn nothing_is_asked_of_a_node_while_tor_is_not_ready() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("not-ready");
    let stand_in = StandIn::start().unwrap();
    stand_in.set_ready(false);
    let mut core = core_on(&lib, &dir, &stand_in);

    assert_eq!(core.tor_status().state, State::Bootstrapping);
    assert!(matches!(core.sync(), Err(CoreError::TorNotReady { .. })));
    assert!(matches!(
        core.node_height(),
        Err(CoreError::TorNotReady { .. })
    ));
    let address = core.receive_address().unwrap().address;
    assert!(matches!(
        core.prepare_send(&address, veil_wallet::SendAmount::Everything),
        Err(CoreError::TorNotReady { .. })
    ));
    assert!(
        stand_in.requests().is_empty(),
        "the wallet must not try a node before Tor is ready: {:?}",
        stand_in.requests()
    );
}

#[test]
fn the_wallet_asks_for_its_sync_node_by_name_through_the_sync_listener() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("sync-listener");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);

    // No route: the onion service is unreachable.
    assert!(matches!(
        core.sync(),
        Err(CoreError::Wallet(Error::NodeUnreachable))
    ));

    let requests = stand_in.requests();
    assert!(!requests.is_empty(), "the wallet never used the proxy");
    for request in &requests {
        // The name arrives at the proxy unresolved, on the sync listener,
        // and the broadcast node is not mentioned at all.
        assert_eq!(request.purpose, Purpose::Sync, "{requests:?}");
        assert_eq!(request.host, SYNC_HOST, "{requests:?}");
        assert_eq!(request.port, SYNC_PORT, "{requests:?}");
    }
}

#[test]
fn without_the_listeners_there_is_no_connection_at_all() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("no-listeners");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);

    // Tor has died but still reads as ready. The wallet has only the dead
    // loopback ports to try; it must fail, not find another way out.
    stand_in.close_listeners();
    assert_eq!(core.tor_status().state, State::Ready);
    assert!(matches!(
        core.sync(),
        Err(CoreError::Wallet(Error::NodeUnreachable))
    ));
    assert!(stand_in.requests().is_empty());
}

#[test]
fn something_that_is_not_a_monero_node_is_not_synchronised_with() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("not-a-node");
    let stand_in = StandIn::start().unwrap();

    // A web server where the node should be.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    stand_in.route(SYNC_HOST, SYNC_PORT, listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut request = [0u8; 4096];
            let _ = stream.read(&mut request);
            let body = "<html>hello</html>";
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });

    let mut core = core_on(&lib, &dir, &stand_in);
    let before = core.sync_progress().wallet_height;
    assert!(core.sync().is_err());
    assert_eq!(core.sync_progress().wallet_height, before);
    assert!(stand_in
        .requests()
        .iter()
        .all(|request| request.purpose == Purpose::Sync && request.host == SYNC_HOST));
}

/// A node can send anything. Whatever it sends, the synchronisation ends,
/// the wallet has what it had, and the program is still there: the test
/// reaching its end is the finding, since the library that reads a node's
/// answers is not Rust and takes the whole program with it when it falls.
#[test]
fn made_up_answers_from_a_node_end_the_synchronisation_and_change_nothing() {
    use std::cell::RefCell;

    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("made-up-node");
    let stand_in = StandIn::start().unwrap();
    let node = fake_node::HostileNode::start();
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());
    let core = RefCell::new(core_on(&lib, &dir, &stand_in));
    let address = core.borrow_mut().receive_address().unwrap().address;
    // No block is counted as scanned: the wallet's own height moves no
    // further than the block it starts scanning from.
    let start = core.borrow().restore_height();

    let good = fake_node::good_answer(3_000_000);
    let far = fake_node::good_answer(u64::MAX);
    let none = fake_node::good_answer(0);
    let web = b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 18\r\n\r\n<html>hello</html>";
    let endless = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 99999999999\r\n\r\n{";
    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n{}";
    // The start of a binary answer as the library's own format begins.
    let binary = b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 12\r\n\r\n\x01\x11\x01\x01\x01\x01\x02\x01\x01\xff\xff\xff";
    let samples: [&[u8]; 8] = [&good, &far, &none, web, endless, chunked, binary, b""];
    veil_test_guard::fuzz::bytes("node answer", &samples, 150, |bytes| {
        node.answer_with(bytes);
        let mut core = core.borrow_mut();
        // It may even be taken for a node; it has no blocks to give.
        let _ = core.sync();
        let scanned = core.sync_progress().wallet_height;
        assert!(scanned <= start, "{scanned} is past the start, {start}");
        assert!(core.balance().total.is_zero());
        assert_eq!(core.receive_address().unwrap().address, address);
    });
    assert_ne!(node.asked(), 0, "the wallet never asked the node anything");
    assert!(stand_in
        .requests()
        .iter()
        .all(|request| request.purpose == Purpose::Sync && request.host == SYNC_HOST));
    // And the wallet is one that can be closed and saved.
    core.into_inner().close().unwrap();
}

#[test]
fn a_reopened_wallet_is_joined_to_tor_the_same_way() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("reopen");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let address = core.receive_address().unwrap();
    core.close().unwrap();

    let wallet = Wallet::open(&lib, &dir.file("w"), PASSWORD, Network::Mainnet).unwrap();
    let mut core = Core::with_transport(Box::new(stand_in.clone()), wallet, nodes()).unwrap();
    assert_eq!(core.receive_address().unwrap(), address);
    stand_in.clear_requests();
    assert!(core.sync().is_err());
    assert!(stand_in
        .requests()
        .iter()
        .all(|request| request.purpose == Purpose::Sync && request.host == SYNC_HOST));
    assert!(!stand_in.requests().is_empty());
}

#[test]
fn nodes_are_tried_in_order_until_one_answers() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("settle");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    stand_in.clear_requests();

    // Neither candidate is reachable. Both are tried, in the order given,
    // each through the sync listener, and the outcome names the count.
    let first = OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap();
    let second = OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap();
    let outcome = core.settle_on_nodes(&[first.clone(), second.clone()]);
    assert!(
        matches!(
            outcome,
            Err(CoreError::NoNodeAnswered {
                tried: 2,
                last: Error::NodeUnreachable
            })
        ),
        "{outcome:?}"
    );
    let hosts: Vec<String> = stand_in.requests().into_iter().map(|r| r.host).collect();
    let mut order = hosts.clone();
    order.dedup();
    assert_eq!(order, vec![BROADCAST_HOST, SYNC_HOST], "{hosts:?}");
    assert!(stand_in
        .requests()
        .iter()
        .all(|request| request.purpose == Purpose::Sync));

    // The last candidate tried is the one the core is left on, with the
    // other as its broadcast node.
    assert_eq!(core.nodes().sync(), &second);
    assert_eq!(core.nodes().broadcast(), &first);

    // One candidate serves both purposes.
    let _ = core.settle_on_nodes(std::slice::from_ref(&first));
    assert_eq!(core.nodes().sync(), core.nodes().broadcast());

    // And before Tor is ready no candidate is tried at all.
    stand_in.set_ready(false);
    stand_in.clear_requests();
    assert!(matches!(
        core.settle_on_nodes(&[first, second]),
        Err(CoreError::TorNotReady { .. })
    ));
    assert!(stand_in.requests().is_empty());
}

/// How far past the wallet's own start the fake nodes' chain reaches.
const BLOCKS_AHEAD: u64 = 5000;
/// Where a connection is cut: well past the short answers about version
/// and height, and a quarter of the way into the answer to the wallet's
/// first request for blocks.
const MID_BLOCKS: CutPoint = CutPoint::AfterReplyBytes(fake_node::BLOCKS_REPLY_BYTES / 4);

fn asked_for_blocks(node: &FakeNode) -> bool {
    node.asked().iter().any(|path| path.ends_with(".bin"))
}

#[test]
fn a_connection_lost_mid_sync_is_reported_and_leaves_the_wallet_as_it_was() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("cut");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let node = FakeNode::start(core.restore_height() + BLOCKS_AHEAD);
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());

    let address = core.receive_address().unwrap();
    let phrase = core.seed_phrase().unwrap();
    let start = core.restore_height();

    // The node is there and reports its chain.
    assert_eq!(core.node_height().unwrap(), start + BLOCKS_AHEAD);

    // The connection goes away while blocks are arriving; the node itself
    // stays reachable.
    stand_in.cut_once(SYNC_HOST, SYNC_PORT, MID_BLOCKS, AfterCut::NodeReachable);
    let outcome = core.sync();
    assert!(
        matches!(outcome, Err(CoreError::Wallet(Error::NodeUnreachable))),
        "{outcome:?}"
    );
    assert_eq!(stand_in.cuts(), 1, "asked: {:?}", node.asked());

    // No block is counted as scanned (the wallet's own height moves no
    // further than the block it starts scanning from), and the wallet
    // still works.
    let scanned = core.sync_progress().wallet_height;
    assert!(scanned <= start, "{scanned} is past the start, {start}");
    assert!(core.balance().total.is_zero());
    assert_eq!(core.receive_address().unwrap(), address);
    assert_eq!(core.node_height().unwrap(), start + BLOCKS_AHEAD);

    // It closes cleanly and opens as the same wallet.
    core.close().unwrap();
    let wallet = Wallet::open(&lib, &dir.file("w"), PASSWORD, Network::Mainnet).unwrap();
    let mut core = Core::with_transport(Box::new(stand_in.clone()), wallet, nodes()).unwrap();
    assert_eq!(core.seed_phrase().unwrap().as_str(), phrase.as_str());
    assert_eq!(core.receive_address().unwrap(), address);
    assert_eq!(core.restore_height(), start);
    assert_eq!(core.sync_progress().wallet_height, scanned);
}

/// What a request for blocks asks as its most blocks in one answer, read
/// from the body as Monero writes it: the name's length, the name, the
/// mark of an unsigned 64-bit number, and the number, lowest byte first.
fn max_block_count(body: &[u8]) -> Option<u64> {
    let mut key = vec![15u8];
    key.extend_from_slice(b"max_block_count");
    key.push(5);
    let at = body.windows(key.len()).position(|w| w == key.as_slice())? + key.len();
    Some(u64::from_le_bytes(body.get(at..at + 8)?.try_into().ok()?))
}

/// A node is asked for a hundred blocks at a time. Left to itself it sends
/// up to a thousand, and a synchronisation can be stopped only between two
/// answers: whoever stops it, a command or the wallet's own saving, waits
/// for the answer on its way, and that answer is thrown away.
#[test]
fn a_node_is_asked_for_a_hundred_blocks_at_a_time() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("hundred-blocks");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let node = FakeNode::start(core.restore_height() + BLOCKS_AHEAD);
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());

    // From the first block, so that blocks are what the library asks for
    // first: a wallet that begins later first asks for the hashes of the
    // blocks before its start, which the fake node cannot give. Its answer
    // to a request for blocks is no blocks either, so the synchronisation
    // fails; what counts here is what it was asked.
    core.set_restore_height(0);
    let _ = core.sync();
    let asked = node.blocks_asked();
    assert!(
        !asked.is_empty(),
        "no blocks were asked for: {:?}",
        node.asked()
    );
    for body in &asked {
        assert_eq!(
            max_block_count(body),
            Some(veil_wallet::BLOCKS_IN_ONE_ANSWER),
            "{body:?}"
        );
    }
    assert_eq!(veil_wallet::BLOCKS_IN_ONE_ANSWER, 100);
}

/// The helpers the wallet library is to connect to are asked whether they
/// are there as soon as the sync node has said that there is a long way to
/// go, so that Tor has found its way to each by the time the library
/// connects: the twelve it asks first and no more. With a short way to go
/// nobody is asked, as the library asks no helper either.
#[test]
fn the_helpers_to_come_are_asked_whether_they_are_there() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("warm-helpers");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let start = core.restore_height();
    let helpers: Vec<OnionNode> = (0..20)
        .map(|i| OnionNode::new(&format!("helper{i}.onion"), 18089).unwrap())
        .collect();
    let candidates: Vec<OnionNode> = [
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
    ]
    .into_iter()
    .chain(helpers.iter().cloned())
    .collect();
    let asked_helpers = || -> Vec<String> {
        stand_in
            .asked_whether_there()
            .into_iter()
            .map(|request| request.host)
            .filter(|host| host.starts_with("helper"))
            .collect()
    };

    // A short way: the node is fifty blocks ahead. These fakes have no
    // blocks, so every synchronisation fails; what counts is who was
    // asked whether they are there before it did.
    let near = FakeNode::start(start + 50);
    stand_in.route(SYNC_HOST, SYNC_PORT, near.port());
    let _ = core.continue_sync(
        &mut SyncAttempt::through(&candidates),
        &|| false,
        &mut |_| {},
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(asked_helpers().is_empty(), "{:?}", asked_helpers());

    // A long way: the first twelve, in the order of the list.
    let far = FakeNode::start(start + BLOCKS_AHEAD);
    stand_in.route(SYNC_HOST, SYNC_PORT, far.port());
    let _ = core.continue_sync(
        &mut SyncAttempt::through(&candidates),
        &|| false,
        &mut |_| {},
    );
    let asked_by = std::time::Instant::now() + Duration::from_secs(10);
    while asked_helpers().len() < crate::HELPERS_AT_ONCE && std::time::Instant::now() < asked_by {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(500));
    let mut asked = asked_helpers();
    asked.sort();
    let mut expected: Vec<String> = helpers[..crate::HELPERS_AT_ONCE]
        .iter()
        .map(|helper| helper.host().to_owned())
        .collect();
    expected.sort();
    assert_eq!(asked, expected);
    // Through the sync listener's way, as the helpers' own connections go.
    assert!(stand_in
        .asked_whether_there()
        .iter()
        .all(|request| request.purpose == Purpose::Sync));
}

#[test]
fn a_transaction_would_go_to_the_first_node_that_answers() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("broadcast-route");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let sync = OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap();
    let broadcast = OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap();
    let third = OnionNode::new(THIRD_HOST, 18089).unwrap();
    let candidates = [sync.clone(), broadcast.clone(), third.clone()];

    // The order to try them in: the broadcast node in place, the other
    // candidates, and the node synchronised with last. A node the last
    // send went through comes before all of them.
    let names = |core: &Core, preferred: Option<&OnionNode>| -> Vec<OnionNode> {
        core.broadcast_route(&candidates, preferred)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(
        names(&core, None),
        [broadcast.clone(), third.clone(), sync.clone()]
    );
    assert_eq!(
        names(&core, Some(&third)),
        [third.clone(), broadcast.clone(), sync.clone()]
    );

    // Every node on the way is asked through the broadcast listener, in
    // that order, until one answers.
    let asked = |stand_in: &StandIn| -> Vec<String> {
        let requests = stand_in.requests();
        assert!(
            requests.iter().all(|r| r.purpose == Purpose::Broadcast),
            "{requests:?}"
        );
        let mut hosts: Vec<String> = requests.into_iter().map(|r| r.host).collect();
        hosts.dedup();
        hosts
    };
    let node = FakeNode::start(core.restore_height() + BLOCKS_AHEAD);

    // Nobody is there: no node, and nothing to hand a transaction to.
    stand_in.clear_requests();
    assert_eq!(core.broadcast_node_that_answers(&candidates).unwrap(), None);
    assert_eq!(asked(&stand_in), [BROADCAST_HOST, THIRD_HOST, SYNC_HOST]);

    // The broadcast node is down and the next candidate is not: that one.
    stand_in.route(THIRD_HOST, 18089, node.port());
    stand_in.clear_requests();
    assert_eq!(
        core.broadcast_node_that_answers(&candidates).unwrap(),
        Some(third.clone())
    );
    assert_eq!(asked(&stand_in), [BROADCAST_HOST, THIRD_HOST]);

    // Only the node synchronised with is left: then that one, through the
    // broadcast listener all the same, rather than no node at all.
    stand_in.unroute(THIRD_HOST, 18089);
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());
    stand_in.clear_requests();
    assert_eq!(
        core.broadcast_node_that_answers(&candidates).unwrap(),
        Some(sync.clone())
    );
    assert_eq!(asked(&stand_in), [BROADCAST_HOST, THIRD_HOST, SYNC_HOST]);

    // The broadcast node is there: nobody else is asked.
    stand_in.route(BROADCAST_HOST, BROADCAST_PORT, node.port());
    stand_in.clear_requests();
    assert_eq!(
        core.broadcast_node_that_answers(&candidates).unwrap(),
        Some(broadcast.clone())
    );
    assert_eq!(asked(&stand_in), [BROADCAST_HOST]);

    // Asking leaves the wallet where it was: it synchronises with its
    // sync node, through the sync listener.
    assert_eq!(core.nodes(), &nodes());
    stand_in.clear_requests();
    let height = core.node_height();
    assert!(height.is_ok(), "{height:?}");
    let requests = stand_in.requests();
    assert!(
        requests
            .iter()
            .all(|r| r.purpose == Purpose::Sync && r.host == SYNC_HOST),
        "{requests:?}"
    );

    // And without Tor nobody is asked anything.
    stand_in.set_ready(false);
    stand_in.clear_requests();
    assert!(matches!(
        core.broadcast_node_that_answers(&candidates),
        Err(CoreError::TorNotReady { .. })
    ));
    assert!(stand_in.requests().is_empty());
}

#[test]
fn the_candidates_after_the_two_nodes_are_helpers_and_send_last_but_one() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("helpers");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    // As many as the public list of the main network is meant to have.
    let candidates: Vec<OnionNode> = (0..50)
        .map(|i| OnionNode::new(&format!("candidate{i}.onion"), 18089).unwrap())
        .collect();

    // The candidate at 1 synchronises and the one after it broadcasts; the
    // eighteen after those, wrapping around, may serve blocks besides.
    // Twelve of them at a time, the others in their place one by one.
    let nodes = Core::nodes_from(&candidates, 1).unwrap();
    assert_eq!(nodes.sync(), &candidates[1]);
    assert_eq!(nodes.broadcast(), &candidates[2]);
    assert_eq!(nodes.helpers(), &candidates[3..21]);
    assert_eq!(crate::HELPERS_AT_ONCE, 12);
    assert_eq!(crate::HELPERS_AT_ONCE_WITH_BRIDGES, 1);
    let nodes = Core::nodes_from(&candidates, 45).unwrap();
    let wrapped: Vec<OnionNode> = candidates[47..50]
        .iter()
        .chain(&candidates[0..15])
        .cloned()
        .collect();
    assert_eq!(nodes.helpers(), wrapped);
    // Two candidates: no helper.
    assert!(Core::nodes_from(&candidates[..2], 0)
        .unwrap()
        .helpers()
        .is_empty());

    // The wallet takes them, behind the sync listener.
    core.set_nodes(Core::nodes_from(&candidates, 1).unwrap())
        .unwrap();
    core.ask_helpers_at_once(crate::HELPERS_AT_ONCE_WITH_BRIDGES);
    core.leave_a_node_silent_for(Duration::from_secs(5));

    // A transaction goes to a node that served no blocks if one answers:
    // the broadcast node, the other candidates, then the helpers, and the
    // node synchronised with last.
    let route: Vec<OnionNode> = core
        .broadcast_route(&candidates, None)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let mut expected = vec![candidates[2].clone(), candidates[0].clone()];
    expected.extend(candidates[21..50].iter().cloned());
    expected.extend(candidates[3..21].iter().cloned());
    expected.push(candidates[1].clone());
    assert_eq!(route, expected);
}

#[test]
fn a_network_lost_mid_sync_is_tors_fault_from_the_next_connection_on() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("tor-drops");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let node = FakeNode::start(core.restore_height() + BLOCKS_AHEAD);
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());

    // The connection breaks while blocks arrive, and the network is gone
    // from under Tor. A connection that breaks does not say why, and Tor
    // learns of the loss only from a connection it is asked for. The
    // wallet library does not ask for one before it gives up, so this
    // call still ends as the node's failure.
    stand_in.cut_once(SYNC_HOST, SYNC_PORT, MID_BLOCKS, AfterCut::NetworkLost);
    let outcome = core.sync();
    assert!(
        matches!(
            outcome,
            Err(CoreError::Wallet(Error::NodeUnreachable) | CoreError::TorLost { .. })
        ),
        "{outcome:?}"
    );
    assert_eq!(stand_in.cuts(), 1, "asked: {:?}", node.asked());

    // The next call asks for a connection. From then on Tor says that it
    // has lost its network, and every call ends with that, not with a
    // complaint about the node. The node goes on being asked for, through
    // Tor: nothing else would show that the network is back.
    stand_in.clear_requests();
    let outcome = core.sync();
    assert!(
        matches!(outcome, Err(CoreError::TorLost { .. })),
        "{outcome:?}"
    );
    assert_eq!(core.tor_status().state, State::Lost);
    assert!(matches!(core.node_height(), Err(CoreError::TorLost { .. })));
    let requests = stand_in.requests();
    assert!(!requests.is_empty());
    assert!(
        requests
            .iter()
            .all(|r| r.purpose == Purpose::Sync && r.host == SYNC_HOST),
        "{requests:?}"
    );

    // A transaction that no node took was not sent because of Tor. One
    // whose outcome is unknown stays that: it may have gone out before
    // the network did.
    assert!(matches!(
        core.commit_failure(Error::NoNodeToSendThrough { tried: 2 }),
        CoreError::TorLost { .. }
    ));
    assert!(matches!(
        core.commit_failure(Error::SendOutcomeUnknown),
        CoreError::Wallet(Error::SendOutcomeUnknown)
    ));

    // The network comes back. Nobody is told; the next call gets through,
    // and with it Tor is ready again.
    stand_in.set_network(true);
    assert_eq!(core.tor_status().state, State::Lost);
    assert!(core.node_height().is_ok());
    assert_eq!(core.tor_status().state, State::Ready);
    assert!(matches!(
        core.commit_failure(Error::NoNodeToSendThrough { tried: 2 }),
        CoreError::Wallet(Error::NoNodeToSendThrough { tried: 2 })
    ));
}

#[test]
fn a_node_that_drops_mid_sync_is_left_for_the_next_one() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("next-node");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let height = core.restore_height() + BLOCKS_AHEAD;
    let first = FakeNode::start(height);
    let second = FakeNode::start(height);
    stand_in.route(SYNC_HOST, SYNC_PORT, first.port());
    stand_in.route(BROADCAST_HOST, BROADCAST_PORT, second.port());
    let candidates = [
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
    ];

    // The first node disappears while it is sending blocks. The second is
    // asked for them next, through the sync listener like the first. It is
    // a fake as well and has no blocks to give, so in the end no node has
    // answered; a synchronisation that finishes on the second node is
    // tested on a private chain.
    stand_in.cut_once(SYNC_HOST, SYNC_PORT, MID_BLOCKS, AfterCut::NodeGone);
    let outcome = core.sync_with_any(&candidates, &mut |_| {});
    assert!(
        matches!(
            outcome,
            Err(CoreError::NoNodeAnswered {
                tried: 2,
                last: Error::NodeUnreachable
            })
        ),
        "{outcome:?}"
    );
    assert_eq!(stand_in.cuts(), 1);
    assert!(asked_for_blocks(&first), "{:?}", first.asked());
    assert!(asked_for_blocks(&second), "{:?}", second.asked());
    assert_eq!(core.nodes().sync(), &candidates[1]);
    assert_eq!(core.nodes().broadcast(), &candidates[0]);
    assert!(stand_in
        .requests()
        .iter()
        .all(|request| request.purpose == Purpose::Sync));
}

#[test]
fn every_node_is_asked_when_the_network_is_lost_and_tor_is_what_is_named() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("tor-drops-any");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let height = core.restore_height() + BLOCKS_AHEAD;
    let first = FakeNode::start(height);
    let second = FakeNode::start(height);
    stand_in.route(SYNC_HOST, SYNC_PORT, first.port());
    stand_in.route(BROADCAST_HOST, BROADCAST_PORT, second.port());
    let candidates = [
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
    ];

    // The network goes while the first node sends blocks. The second is
    // asked for all the same, through Tor, and nothing reaches it. What
    // comes out is that Tor has lost its network, not that two nodes did
    // not answer.
    stand_in.cut_once(SYNC_HOST, SYNC_PORT, MID_BLOCKS, AfterCut::NetworkLost);
    let outcome = core.sync_with_any(&candidates, &mut |_| {});
    assert!(
        matches!(outcome, Err(CoreError::TorLost { .. })),
        "{outcome:?}"
    );
    assert!(second.asked().is_empty(), "{:?}", second.asked());
    assert!(stand_in
        .requests()
        .iter()
        .any(|request| request.host == BROADCAST_HOST));
    assert!(stand_in
        .requests()
        .iter()
        .all(|request| request.purpose == Purpose::Sync));

    // The network is back, and the first node is not: asking for it says
    // nothing about the network, so Tor still counts as lost when the
    // second node is asked. That one answers, and that ends the loss: a
    // node that is down cannot keep the wallet from finding out. (The
    // second node is a fake without blocks, so in the end no node has
    // carried the synchronisation, and that is what is said now.)
    stand_in.set_network(true);
    stand_in.unroute(SYNC_HOST, SYNC_PORT);
    let outcome = core.sync_with_any(&candidates, &mut |_| {});
    assert!(
        matches!(outcome, Err(CoreError::NoNodeAnswered { tried: 2, .. })),
        "{outcome:?}"
    );
    assert!(asked_for_blocks(&second), "{:?}", second.asked());
    assert_eq!(core.tor_status().state, State::Ready);
}

/// How long the slow fake node takes over a request for blocks: long
/// enough for something to happen while the wallet waits for them.
const SLOW: Duration = Duration::from_secs(2);

#[test]
fn a_synchronisation_told_to_stop_tries_no_further_node_and_can_be_continued() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("stop");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let height = core.restore_height() + BLOCKS_AHEAD;
    let first = FakeNode::start_slow(height, SLOW);
    let second = FakeNode::start(height);
    stand_in.route(SYNC_HOST, SYNC_PORT, first.port());
    stand_in.route(BROADCAST_HOST, BROADCAST_PORT, second.port());
    let candidates = [
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
    ];

    // Told to stop before it starts, a synchronisation asks nothing of
    // anyone.
    let outcome = core.sync_with_any_until(&candidates, &|| true, &mut |_| {});
    assert!(
        matches!(outcome, Err(CoreError::Wallet(Error::SyncStopped))),
        "{outcome:?}"
    );
    assert!(stand_in.requests().is_empty(), "{:?}", stand_in.requests());

    // Now the stop comes while the first node is taking its time over the
    // blocks. The wallet cannot leave that request. The node, a fake with
    // no blocks to give, then fails as it would have anyway, and the stop
    // keeps the second node from being asked at all.
    let mut attempt = SyncAttempt::through(&candidates);
    let outcome = core.continue_sync(&mut attempt, &|| asked_for_blocks(&first), &mut |_| {});
    assert!(
        matches!(outcome, Err(CoreError::Wallet(Error::SyncStopped))),
        "{outcome:?}"
    );
    assert!(second.asked().is_empty(), "{:?}", second.asked());
    let asked_of_first = first.asked().len();

    // Continued, the attempt goes on with the second node and does not go
    // back to the one that failed. So it ends, here with no node left; an
    // attempt that is stopped and then finishes is tested on a private
    // chain.
    let outcome = core.continue_sync(&mut attempt, &|| false, &mut |_| {});
    assert!(
        matches!(
            outcome,
            Err(CoreError::NoNodeAnswered {
                tried: 2,
                last: Error::NodeUnreachable
            })
        ),
        "{outcome:?}"
    );
    assert!(asked_for_blocks(&second), "{:?}", second.asked());
    assert_eq!(first.asked().len(), asked_of_first);
}

/// A node that takes the wallet's first questions and then says nothing
/// more: the wallet library would wait three and a half minutes for the
/// blocks it asked for. The core closes the connection when nothing has
/// come for as long as it is told to wait, and the next node is asked.
#[test]
fn a_node_that_stops_talking_is_left_for_the_next() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("silent");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let height = core.restore_height() + BLOCKS_AHEAD;
    // Longer than this test may take: were the silent node waited for,
    // the test would say so by its time.
    let silent = FakeNode::start_slow(height, Duration::from_secs(600));
    let second = FakeNode::start(height);
    stand_in.route(SYNC_HOST, SYNC_PORT, silent.port());
    stand_in.route(BROADCAST_HOST, BROADCAST_PORT, second.port());
    let candidates = [
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
    ];
    core.leave_a_node_silent_for(Duration::from_secs(1));

    let began = std::time::Instant::now();
    let outcome = core.sync_with_any(&candidates, &mut |_| {});
    let took = began.elapsed();

    // The second node is a fake without blocks, so the synchronisation
    // ends with no node left. What matters is that it got that far.
    assert!(
        matches!(outcome, Err(CoreError::NoNodeAnswered { tried: 2, .. })),
        "{outcome:?}"
    );
    assert!(asked_for_blocks(&silent), "{:?}", silent.asked());
    assert!(asked_for_blocks(&second), "{:?}", second.asked());
    assert_eq!(stand_in.sync_flow().hung_up(), 1);
    assert!(took < Duration::from_secs(120), "it took {took:?}");
    assert!(took >= Duration::from_secs(1), "it took {took:?}");
}

/// A node that sends slowly is not a node that says nothing: as long as
/// something comes, however little at a time, nobody hangs up on it.
#[test]
fn a_node_that_answers_slowly_is_not_hung_up_on() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("slow-line");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let height = core.restore_height() + BLOCKS_AHEAD;
    let node = FakeNode::start(height);
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());
    // The answer to a request for blocks takes four times as long to
    // arrive as a silent node would be given, a piece every fraction of
    // that.
    let silent_for = Duration::from_secs(2);
    let whole_answer_takes = 8;
    stand_in.limit_replies(Some(fake_node::BLOCKS_REPLY_BYTES / whole_answer_takes));
    core.leave_a_node_silent_for(silent_for);

    let began = std::time::Instant::now();
    let outcome = core.sync();
    let took = began.elapsed();

    assert!(outcome.is_err(), "a fake node has no blocks: {outcome:?}");
    assert!(asked_for_blocks(&node), "{:?}", node.asked());
    assert_eq!(stand_in.sync_flow().hung_up(), 0);
    assert!(took > silent_for * 2, "the line was not slow: {took:?}");
}

/// A synchronisation that was stopped and is continued at once goes on
/// with the connection it has. Pointing the wallet at its node again, as
/// at the start of a synchronisation, makes it connect anew and ask the
/// node everything over again, which through Tor is many seconds each
/// time a long scan is stopped to be saved.
#[test]
fn a_synchronisation_continued_at_once_keeps_its_connection() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("goes-on");
    let stand_in = StandIn::start().unwrap();
    let mut core = core_on(&lib, &dir, &stand_in);
    let height = core.restore_height() + BLOCKS_AHEAD;
    let node = FakeNode::start(height);
    stand_in.route(SYNC_HOST, SYNC_PORT, node.port());
    let candidates = [OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap()];
    let connections = || {
        stand_in
            .requests()
            .into_iter()
            .filter(|request| request.host == SYNC_HOST)
            .count()
    };

    // Stopped before anything is asked: the attempt has pointed the
    // wallet at its node and gone no further.
    let mut attempt = SyncAttempt::through(&candidates);
    let outcome = core.continue_sync(&mut attempt, &|| true, &mut |_| {});
    assert!(
        matches!(outcome, Err(CoreError::Wallet(Error::SyncStopped))),
        "{outcome:?}"
    );
    assert_eq!(connections(), 0);
    // The wallet connects, as it would have for the synchronisation.
    assert_eq!(core.node_height().unwrap(), height);
    let connected = connections();
    assert_ne!(connected, 0);

    // Continued, it asks for blocks on the connection it has.
    let outcome = core.continue_sync(&mut attempt, &|| false, &mut |_| {});
    assert!(outcome.is_err(), "a fake node has no blocks: {outcome:?}");
    assert!(asked_for_blocks(&node), "{:?}", node.asked());
    assert_eq!(connections(), connected, "{:?}", stand_in.requests());

    // A new attempt points the wallet anew, and the wallet connects anew.
    let outcome = core.sync_with_any(&candidates, &mut |_| {});
    assert!(outcome.is_err(), "{outcome:?}");
    assert!(connections() > connected, "{:?}", stand_in.requests());
}

/// Which node a synchronisation begins with, by what each has answered
/// so far when asked whether it is there.
#[test]
fn the_first_node_in_the_list_that_is_there_is_the_one_to_begin_with() {
    use crate::{begin_with, Begin};
    let (yes, no, not_yet) = (Some(true), Some(false), None);

    // The head of the list, as soon as it says yes, whatever the others
    // say or have not said.
    assert_eq!(begin_with(&[yes, not_yet, not_yet], false), Begin::With(0));
    assert_eq!(begin_with(&[yes, yes, no], false), Begin::With(0));
    // A later node, once all before it have said no.
    assert_eq!(begin_with(&[no, yes, not_yet], false), Begin::With(1));
    assert_eq!(begin_with(&[no, no, yes], false), Begin::With(2));
    // While one before it has not answered, it is waited for, for a
    // while; then the node that is there is taken.
    assert_eq!(begin_with(&[not_yet, yes, yes], false), Begin::NotKnownYet);
    assert_eq!(begin_with(&[no, not_yet, yes], false), Begin::NotKnownYet);
    assert_eq!(begin_with(&[not_yet, yes, yes], true), Begin::With(1));
    assert_eq!(begin_with(&[no, not_yet, yes], true), Begin::With(2));
    // Nobody yet, and nobody at all.
    assert_eq!(
        begin_with(&[not_yet, no, not_yet], false),
        Begin::NotKnownYet
    );
    assert_eq!(
        begin_with(&[not_yet, no, not_yet], true),
        Begin::NotKnownYet
    );
    assert_eq!(begin_with(&[no, no, no], false), Begin::WithNone);
    assert_eq!(begin_with(&[], false), Begin::WithNone);
}

/// The nodes are asked all at once whether they are there, and nothing
/// but that: a connection to each through Tor, closed again, and not a
/// byte for any of them to answer.
#[test]
fn nodes_are_asked_at_once_whether_they_are_there_and_nothing_else() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("first-to-answer");
    let stand_in = StandIn::start().unwrap();
    let core = core_on(&lib, &dir, &stand_in);
    let first = FakeNode::start(10);
    let second = FakeNode::start(10);
    let candidates = [
        OnionNode::new(SYNC_HOST, SYNC_PORT).unwrap(),
        OnionNode::new(BROADCAST_HOST, BROADCAST_PORT).unwrap(),
        OnionNode::new(THIRD_HOST, 18089).unwrap(),
    ];
    let asked = || {
        let mut hosts: Vec<String> = stand_in
            .asked_whether_there()
            .into_iter()
            .map(|request| {
                assert_eq!(request.purpose, Purpose::Sync);
                request.host
            })
            .collect();
        hosts.sort();
        hosts
    };
    let mut all = vec![
        SYNC_HOST.to_owned(),
        BROADCAST_HOST.to_owned(),
        THIRD_HOST.to_owned(),
    ];
    all.sort();
    let never = || false;

    // No node is there.
    assert_eq!(core.first_to_answer(&candidates, &never), None);
    assert_eq!(asked(), all);

    // The second is, and the first is not: the second it is, without
    // the twenty seconds the wallet library would have given the first.
    stand_in.route(BROADCAST_HOST, BROADCAST_PORT, second.port());
    let began = std::time::Instant::now();
    assert_eq!(core.first_to_answer(&candidates, &never), Some(1));
    assert!(began.elapsed() < Duration::from_secs(10));

    // Both are: the first, as the list has it.
    stand_in.route(SYNC_HOST, SYNC_PORT, first.port());
    assert_eq!(core.first_to_answer(&candidates, &never), Some(0));

    // Nothing was carried for any of this, and no node was sent a word.
    assert!(stand_in.requests().is_empty(), "{:?}", stand_in.requests());
    assert!(first.asked().is_empty(), "{:?}", first.asked());
    assert!(second.asked().is_empty(), "{:?}", second.asked());
    assert_eq!(stand_in.sync_flow().received(), 0);

    // With one node there is nothing to choose, and nobody is asked; nor
    // while Tor is not ready, or when told to stop.
    let before = stand_in.asked_whether_there().len();
    assert_eq!(core.first_to_answer(&candidates[..1], &never), None);
    stand_in.set_ready(false);
    assert_eq!(core.first_to_answer(&candidates, &never), None);
    assert_eq!(stand_in.asked_whether_there().len(), before);
    stand_in.set_ready(true);
    stand_in.unroute(SYNC_HOST, SYNC_PORT);
    stand_in.unroute(BROADCAST_HOST, BROADCAST_PORT);
    assert_eq!(core.first_to_answer(&candidates, &|| true), None);

    // Without a network every node says no, and Tor is found to have
    // lost its network by it, as by any connection it is asked for. The
    // questions asked above are given a moment first: one that was still
    // on its way to a node that was there would say afterwards, and
    // truly, that the network had been reached.
    std::thread::sleep(Duration::from_millis(500));
    stand_in.set_network(false);
    assert_eq!(core.first_to_answer(&candidates, &never), None);
    assert_eq!(core.tor_status().state, State::Lost);
}

/// A long list is not asked whole: six at a time in its order, and the
/// next six only when nobody of those before said yes. Every node asked
/// learns that a wallet is being opened.
#[test]
fn nodes_are_asked_six_at_a_time_and_no_more_than_needed() {
    let Some(lib) = wallet_library() else { return };
    let dir = TempDir::new("six-at-a-time");
    let stand_in = StandIn::start().unwrap();
    let core = core_on(&lib, &dir, &stand_in);
    let there = FakeNode::start(10);
    // Fourteen services: one host on fourteen ports, which the stand-in
    // tells apart as Tor would tell fourteen hosts apart.
    let candidates: Vec<OnionNode> = (1..=14)
        .map(|port| OnionNode::new(THIRD_HOST, 1000 + port).unwrap())
        .collect();
    let ports_asked = |since: usize| -> Vec<u16> {
        stand_in.asked_whether_there()[since..]
            .iter()
            .map(|request| request.port)
            .collect()
    };
    let never = || false;
    assert_eq!(crate::ASK_AT_ONCE, 6);

    // Only the eighth is there: the first six say no, and the next six
    // are asked after them; the last two never are.
    stand_in.route(THIRD_HOST, 1008, there.port());
    let before = stand_in.asked_whether_there().len();
    assert_eq!(core.first_to_answer(&candidates, &never), Some(7));
    let asked = ports_asked(before);
    assert_eq!(asked.len(), 12, "{asked:?}");
    let mut first: Vec<u16> = asked[..6].to_vec();
    first.sort_unstable();
    assert_eq!(first, (1001..=1006).collect::<Vec<u16>>(), "{asked:?}");
    let mut second: Vec<u16> = asked[6..].to_vec();
    second.sort_unstable();
    assert_eq!(second, (1007..=1012).collect::<Vec<u16>>(), "{asked:?}");

    // The third is there too: it is found among the first six, and
    // nobody after them is asked at all.
    stand_in.route(THIRD_HOST, 1003, there.port());
    let before = stand_in.asked_whether_there().len();
    assert_eq!(core.first_to_answer(&candidates, &never), Some(2));
    let mut asked = ports_asked(before);
    asked.sort_unstable();
    assert_eq!(asked, (1001..=1006).collect::<Vec<u16>>());

    // Nobody is there: every group is asked, each once, and the answer
    // is none.
    stand_in.unroute(THIRD_HOST, 1008);
    stand_in.unroute(THIRD_HOST, 1003);
    let before = stand_in.asked_whether_there().len();
    assert_eq!(core.first_to_answer(&candidates, &never), None);
    let mut asked = ports_asked(before);
    asked.sort_unstable();
    assert_eq!(asked, (1001..=1014).collect::<Vec<u16>>());
    assert!(there.asked().is_empty(), "{:?}", there.asked());
}

mod fake_node;
mod ffi;
mod prices;
#[cfg(feature = "regtest")]
mod regtest;
mod session;
