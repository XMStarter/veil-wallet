//! The core on the real Tor network, against a public Monero node.
//!
//! Ignored by default and refused on a CI runner: it starts a Tor client,
//! reaches a node that is an onion service, and synchronises a new, empty
//! mainnet wallet with it. No funds are involved. Needs the wallet library
//! (`VEIL_WALLET_LIB`). Run it with `../check.sh tor`.
//!
//! One test asks the three sources of a price what XMR costs, through
//! exit relays: the one thing Veil asks of hosts outside the Tor network.
//! It needs no wallet.
//!
//! One test scans a thousand blocks with a public node and seven others
//! serving blocks besides it, and says how long its start took and how
//! fast the blocks came after it (`Timing`).
//!
//! The one test with `through_bridges` in its name does the same with Tor
//! reached through obfs4 bridges, and needs a program for obfs4 installed.
//! It belongs to `../check.sh bridges`, and the `tor` level leaves it out.
//!
//! Two tests are no check and belong to `../check.sh nodes`, which the
//! `tor` level leaves out. The one with `candidate_nodes` in its name asks
//! every node of a list of candidates for the public list whether it is
//! there, where its chain ends and how fast it serves blocks, several at a
//! time, and prints a table for the owner to choose from. The one with
//! `helpers_add` in its name scans the same thousand blocks with seven
//! helpers and with one node alone, and says what the helpers add.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use veil_core::{Core, CoreError, Nodes, OnionNode, SyncAttempt};
use veil_tor::{Bridges, Flow, State, TorConfig, TorService};
use veil_wallet::{Amount, Network, SyncProgress, Wallet, WalletLibrary};

/// A block comes about every two minutes.
const BLOCKS_A_DAY: u64 = 720;

/// How far behind the others a node may be, in blocks, before it is said
/// to be on a chain of its own or not keeping up. A block comes every two
/// minutes, and asking the nodes one after the other takes a while.
const BLOCKS_APART: u64 = 10;

/// The password of every wallet these tests make. Empty wallets only.
const PASSWORD: &str = "not a real wallet";

/// How many public nodes the `tor` level asks where their chain ends at
/// once, each worker on a Tor of its own.
const HEIGHTS_ASKED_AT_ONCE: usize = 5;
/// How many candidates are timed at once, each on a Tor of its own;
/// `VEIL_NODES_AT_ONCE` says otherwise. They share the machine's line,
/// and the summary says how much of it they used together.
const TIMED_AT_ONCE: usize = 5;
/// How far below the end of the chain the wallet begins that every
/// candidate continues. It is stopped once its first blocks are scanned,
/// with the hashes of the blocks before them in it, so that a candidate is
/// timed over blocks alone, the three or four hundred newest.
const TEMPLATE_BEGINS_BELOW: u64 = 500;
/// How long one candidate may take over its blocks before it is stopped
/// and timed by what had come.
const TIMED_AT_MOST: Duration = Duration::from_secs(90);
/// How many candidates are asked at once whether they are there, and how
/// often those that said nothing are asked again. All of a hundred at once
/// on a Tor that has just started is more than it answers in time; ten at
/// a time had 124 of 131 take a connection in the first round on
/// 1 December 2026, and twenty takes half as long, if Tor keeps up.
const ASK_IN_GROUPS_OF: usize = 20;
const ASKING_ROUNDS: usize = 3;
/// How long apart two candidates may have been asked where their chain
/// ends to be held against each other: a block comes every two minutes.
const HEIGHTS_COMPARED_WITHIN: Duration = Duration::from_secs(180);

const BOOTSTRAP_TIMEOUT: Duration = Duration::from_secs(300);
/// How many of the newest blocks the test wallet scans.
const BLOCKS_TO_SCAN: u64 = 10;
/// How many of the newest blocks the test of helpers scans: ten answers of
/// a node, about 54 megabytes, where helpers are asked from three on.
const BLOCKS_WITH_HELPERS: u64 = 1000;

/// How often the bridged test goes through the nodes before it gives up.
/// A Tor through bridges can call itself ready before it has a bridge to
/// build a circuit with (`veil_tor`'s README), and refuses what it is
/// asked for until then; a wallet in an app asks again a minute later.
const ROUNDS_THROUGH_BRIDGES: u32 = 3;
const BETWEEN_ROUNDS: Duration = Duration::from_secs(20);

/// The obfs4 bridges built into Tor Browser, as served by the Tor Project
/// at bridges.torproject.org/moat/circumvention/builtin: the same lines as
/// in `veil_tor`'s bridge test. `VEIL_TEST_OBFS4_BRIDGES` names a file of
/// bridge lines to use instead.
const BUILTIN_OBFS4: &[&str] = &[
    "obfs4 37.218.245.14:38224 D9A82D2F9C2F65A18407B1D2B764F130847F8B5D cert=bjRaMrr1BRiAW8IE9U5z27fQaYgOhX1UCmOpg2pFpoMvo6ZgQMzLsaTzzQNTlm7hNcb+Sg iat-mode=0",
    "obfs4 212.83.43.95:443 BFE712113A72899AD685764B211FACD30FF52C31 cert=ayq0XzCwhpdysn5o0EyDUbmSOx3X/oTEbzDMvczHOdBJKlvIdHHLJGkZARtT4dcBFArPPg iat-mode=1",
    "obfs4 51.222.13.177:80 5EDAC3B810E12B01F6FD8050D2FD3E277B289A08 cert=2uplIpLQ0q9+0qMFrK5pkaYRDOe460LL9WHBvatgkuRr/SL31wBOEupaMMJ6koRE6Ld0ew iat-mode=0",
    "obfs4 146.57.248.225:22 10A6CD36A537FCE513A322361547444B393989F0 cert=K1gDtDAIcUfeLqbstggjIw2rtgIKqdIhUlHp82XRqNSq/mtAjp1BIC9vHKJ2FAEpGssTPw iat-mode=0",
];

/// The bridges of the bridged test, with the programs for their
/// transports found the way an app finds them on a desktop: among the
/// programs installed on the machine.
fn obfs4_bridges() -> Bridges {
    let lines = match std::env::var_os("VEIL_TEST_OBFS4_BRIDGES") {
        Some(file) => {
            let text = std::fs::read_to_string(&file).expect("the bridge file can be read");
            Bridges::lines_from_text(&text)
        }
        None => BUILTIN_OBFS4.iter().map(|line| line.to_string()).collect(),
    };
    let mut bridges = Bridges {
        lines,
        transports: Vec::new(),
    };
    assert!(!bridges.is_empty(), "no bridge lines");
    let needed = bridges.transports_needed().expect("the bridge lines read");
    bridges.transports = veil_core::transports::programs_for(&needed, Vec::new())
        .unwrap_or_else(|missing| panic!("{missing}; run ../check.sh setup"));
    bridges
}

/// The nodes the app goes to for a wallet on the main network
/// (`veil_core::public_nodes`), in the order they are written, so that
/// this is a test of the list an app is built with. `VEIL_TEST_NODES`
/// (`host.onion:port`, separated by commas) names others, for trying a
/// node before it is put on the list.
fn candidates() -> Vec<OnionNode> {
    match std::env::var("VEIL_TEST_NODES") {
        Ok(value) => value
            .split(',')
            .map(|entry| entry.trim().parse().expect("host.onion:port"))
            .collect(),
        Err(_) => veil_core::public_nodes(Network::Mainnet),
    }
}

/// A new, empty wallet on the main network, joined to a Tor that has
/// connected, through `bridges` where there are any.
fn core_on_the_main_network(lib: &WalletLibrary, root: &Path, bridges: Bridges) -> Core {
    core_and_flow_on_the_main_network(lib, root, bridges).0
}

/// [`core_on_the_main_network`], with its sync listener's count of what
/// came back, for [`Timing`].
fn core_and_flow_on_the_main_network(
    lib: &WalletLibrary,
    root: &Path,
    bridges: Bridges,
) -> (Core, Arc<Flow>) {
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root).unwrap();
    let tor = TorService::start(TorConfig {
        state_dir: root.join("tor-state"),
        cache_dir: root.join("tor-cache"),
        bridges,
    })
    .expect("Tor starts");
    let flow = tor.sync_flow();
    let (wallet, _) =
        Wallet::create(lib, &root.join("wallet"), PASSWORD, Network::Mainnet).unwrap();
    let nodes = candidates();
    assert!(nodes.len() >= 2, "two nodes are needed");
    let core = Core::new(
        tor,
        wallet,
        Nodes::separate(nodes[0].clone(), nodes[1].clone()).unwrap(),
    )
    .unwrap();
    wait_until_ready(&core);
    (core, flow)
}

/// How a synchronisation went, by what came back through Tor.
///
/// Its start is set apart from its blocks. Before the first block is
/// scanned a wallet asks the node where its chain ends and, when it is
/// new, the hash of every block from the wallet library's last checkpoint
/// to where the wallet begins, ten thousand to an answer and one answer
/// after the other, and then waits for its first answer of blocks. What
/// comes after that is blocks, and how fast it comes is the speed of a
/// download. Bytes fetched twice, by a helper that was left on the way or
/// by one with nothing else to do, are counted with the rest, which is why
/// the kilobytes a block are said too.
struct Timing {
    /// How long it took, and what came back meanwhile.
    took: Duration,
    bytes: u64,
    /// The first report of progress and the last: when, what had come by
    /// then, and the height the wallet had scanned to. Reports come about
    /// once a second, from the first blocks scanned on.
    first: Option<Mark>,
    last: Option<Mark>,
    /// Where the wallet stood at the end, if it ended well.
    end: Option<u64>,
}

#[derive(Clone, Copy)]
struct Mark {
    at: Duration,
    bytes: u64,
    height: u64,
}

impl Timing {
    /// Runs `sync`, handing it the report to give the core, and times it
    /// by `flow`, the sync listener's count of what came back.
    fn of(
        flow: &Flow,
        sync: impl FnOnce(&mut (dyn FnMut(SyncProgress) + Send)) -> Result<SyncProgress, CoreError>,
    ) -> (Result<SyncProgress, CoreError>, Timing) {
        let began = Instant::now();
        let before = flow.received();
        let mut first = None;
        let mut last = None;
        let outcome = {
            let mut report = |progress: SyncProgress| {
                let mark = Mark {
                    at: began.elapsed(),
                    bytes: flow.received() - before,
                    height: progress.wallet_height,
                };
                first.get_or_insert(mark);
                last = Some(mark);
            };
            sync(&mut report)
        };
        let timing = Timing {
            took: began.elapsed(),
            bytes: flow.received() - before,
            first,
            last,
            end: outcome.as_ref().ok().map(|progress| progress.wallet_height),
        };
        (outcome, timing)
    }

    /// The blocks after the start, the seconds they took and the bytes
    /// they were: to the end where it ended well, else to the last report.
    fn after_the_start(&self) -> Option<(u64, f64, u64)> {
        let first = self.first?;
        let (at, bytes, height) = match self.end {
            Some(height) => (self.took, self.bytes, height),
            None => {
                let last = self.last?;
                (last.at, last.bytes, last.height)
            }
        };
        let blocks = height
            .checked_sub(first.height)
            .filter(|&blocks| blocks > 0)?;
        let seconds = (at - first.at).as_secs_f64();
        (seconds > 0.0).then_some((blocks, seconds, bytes - first.bytes))
    }

    /// Kilobytes a second after the start.
    fn speed(&self) -> Option<f64> {
        self.after_the_start()
            .map(|(_, seconds, bytes)| bytes as f64 / 1e3 / seconds)
    }

    /// Blocks a second after the start, which bytes fetched twice do not
    /// inflate.
    fn blocks_a_second(&self) -> Option<f64> {
        self.after_the_start()
            .map(|(blocks, seconds, _)| blocks as f64 / seconds)
    }
}

impl std::fmt::Display for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let megabytes = |bytes: u64| bytes as f64 / 1e6;
        match self.first {
            Some(first) => write!(
                f,
                "start, to the first blocks scanned, {:.1} s and {:.1} MB",
                first.at.as_secs_f64(),
                megabytes(first.bytes)
            )?,
            None => write!(f, "no report of progress before the end")?,
        }
        if let Some((blocks, seconds, bytes)) = self.after_the_start() {
            write!(
                f,
                "; then {blocks} blocks, {:.1} MB in {seconds:.1} s: {:.0} kB/s, {:.1} blocks/s, \
                 {:.0} kB a block",
                megabytes(bytes),
                bytes as f64 / 1e3 / seconds,
                blocks as f64 / seconds,
                bytes as f64 / 1e3 / blocks as f64
            )?;
        }
        write!(
            f,
            "; all of it {:.1} s, {:.1} MB",
            self.took.as_secs_f64(),
            megabytes(self.bytes)
        )
    }
}

/// The wallet library, or none where the test is to be skipped.
fn library() -> Option<WalletLibrary> {
    let Some(library) = std::env::var_os("VEIL_WALLET_LIB") else {
        assert!(
            std::env::var_os("VEIL_REQUIRE_WALLET_LIB").is_none(),
            "VEIL_WALLET_LIB is not set but the wallet library is required"
        );
        eprintln!("skipped: set VEIL_WALLET_LIB to the wallet library to run this test");
        return None;
    };
    Some(WalletLibrary::load(library).expect("wallet library loads"))
}

fn wait_until_ready(core: &Core) {
    wait_for_tor(core, true);
}

/// Waits for `core`'s Tor to be ready, saying how its bootstrap goes
/// where `say` is true.
fn wait_for_tor(core: &Core, say: bool) {
    let started = Instant::now();
    let mut last_percent = u8::MAX;
    loop {
        let status = core.tor_status();
        if say && status.percent != last_percent {
            println!("bootstrap {}% {:?}", status.percent, status.message);
            last_percent = status.percent;
        }
        match status.state {
            State::Ready => return,
            State::Failed => panic!("Tor failed to start: {:?}", status.message),
            State::Lost => panic!("Tor lost its network: {:?}", status.message),
            State::Bootstrapping => {}
        }
        assert!(
            started.elapsed() < BOOTSTRAP_TIMEOUT,
            "Tor did not bootstrap in {BOOTSTRAP_TIMEOUT:?}: {:?}",
            status.message
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[test]
#[ignore = "needs the Tor network and a public Monero node"]
fn a_new_wallet_synchronises_with_a_public_node_over_tor() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let root: PathBuf = std::env::temp_dir().join(format!("veil-core-net-{}", std::process::id()));
    let (mut core, flow) = core_and_flow_on_the_main_network(&lib, &root, Bridges::none());
    let nodes = candidates();

    // Go through the nodes until one carries a whole synchronisation. The
    // next candidate serves as the broadcast node; the test sends nothing,
    // so that one is never contacted.
    //
    // A public node can stop answering between one request and the next.
    // That is the node's failure and not the wallet's, as long as the wallet
    // reports it and gets on with another node, which is what this loop
    // lets it show.
    let mut outcome = None;
    let mut made_now = None;
    for (position, node) in nodes.iter().enumerate() {
        let other = nodes[(position + 1) % nodes.len()].clone();
        core.set_nodes(Nodes::separate(node.clone(), other).unwrap())
            .unwrap();
        let asked = Instant::now();
        let height = match core.node_height() {
            Ok(height) => height,
            Err(error) => {
                println!("node {node}: {error} ({:.0?})", asked.elapsed());
                continue;
            }
        };
        println!(
            "node {node} is at height {height} ({:.0?})",
            asked.elapsed()
        );
        assert!(height > 3_000_000, "a mainnet node is far along: {height}");

        // Where a wallet made today begins to scan, which the library
        // reckons from the date and not from any node. It has to lie
        // behind the end of the chain: a wallet that began after it would
        // never look at a payment made today. And not much more than the
        // week it is meant to lie behind (`Wallet::create`), or a first
        // synchronisation would take longer than it has to.
        if made_now.is_none() {
            let begins = core.restore_height();
            println!(
                "a wallet made now scans from block {begins}, {} blocks before the node's end",
                height.saturating_sub(begins)
            );
            assert!(
                begins < height,
                "a new wallet would begin at {begins}, after the chain's end at {height}"
            );
            assert!(
                height - begins < 14 * BLOCKS_A_DAY,
                "a new wallet would begin {} blocks back",
                height - begins
            );
            made_now = Some(begins);
        }

        // A new wallet starts a week back, which takes long over Tor. The
        // last few blocks are enough to show that blocks arrive and are
        // scanned, and what comes before them is the start every new
        // wallet has: so long, it is the most of this.
        core.set_restore_height(height.saturating_sub(BLOCKS_TO_SCAN));
        let (synchronised, timing) = Timing::of(&flow, |report| core.sync_with_progress(report));
        match synchronised {
            Ok(progress) => {
                println!(
                    "synchronised to height {}: {timing}",
                    progress.wallet_height
                );
                outcome = Some((height, progress));
                break;
            }
            Err(error) => println!("node {node}: synchronising failed: {error}; {timing}"),
        }
    }
    let (height, progress) = outcome.expect("no public node carried a synchronisation over Tor");
    assert_eq!(progress.blocks_left(), 0);
    assert!(progress.wallet_height >= height);
    assert_eq!(core.balance().total, Amount::ZERO);
    assert!(core.history().unwrap().is_empty());

    core.close().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

/// Helpers through the real Tor: a new, empty wallet on the main network
/// scans the newest thousand blocks with the first public node that
/// answers, the next one kept for sending and the seven after that
/// serving blocks besides it (`veil_core::HELPERS_AT_ONCE`), every block
/// held to the first node's. It says how long that took and how much came
/// back through Tor; it fails only when no synchronisation ends. Nothing
/// is sent.
#[test]
#[ignore = "needs the Tor network and public Monero nodes"]
fn helpers_serve_a_thousand_blocks_through_tor() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-helpers-{}", std::process::id()));
    let (mut core, flow) = core_and_flow_on_the_main_network(&lib, &root, Bridges::none());
    let nodes = candidates();

    let asked = Instant::now();
    let height = core.settle_on_nodes(&nodes).expect("a public node answers");
    let first = core.nodes().sync().clone();
    println!(
        "node {first} is at height {height} ({:.0?})",
        asked.elapsed()
    );
    let mut order = nodes.clone();
    let position = order.iter().position(|node| node == &first).unwrap();
    order.rotate_left(position);

    let begins = height.saturating_sub(BLOCKS_WITH_HELPERS);
    core.set_restore_height(begins);
    let (synchronised, timing) = Timing::of(&flow, |report| core.sync_with_any(&order, report));
    let progress = synchronised.expect("no public node carried the synchronisation over Tor");
    println!(
        "{} blocks from {} with helpers {} and the next in their place: {timing}",
        progress.wallet_height - begins,
        core.nodes().sync(),
        helper_names(&core),
    );
    assert_eq!(progress.blocks_left(), 0);
    assert_eq!(core.balance().total, Amount::ZERO);
    assert!(core.history().unwrap().is_empty());

    core.close().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

/// The first eight characters of each helper `core` asks at once.
fn helper_names(core: &Core) -> String {
    core.nodes()
        .helpers()
        .iter()
        .take(veil_core::HELPERS_AT_ONCE)
        .map(|node| node.host().chars().take(8).collect::<String>())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The same wallet with Tor reached through obfs4 bridges: what a user
/// behind a network that blocks Tor depends on. The bridges are the only
/// way into Tor there (`veil_tor` holds that), so a synchronisation that
/// ends shows that a wallet's connections to its node are carried by
/// them. An empty wallet on the main network; nothing is sent.
#[test]
#[ignore = "needs the Tor network, an obfs4 program, and a public Monero node"]
fn a_new_wallet_synchronises_through_bridges() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-bridges-{}", std::process::id()));
    let bridges = obfs4_bridges();
    println!("{} bridges (obfs4)", bridges.lines.len());
    let started = Instant::now();
    let mut core = core_on_the_main_network(&lib, &root, bridges);
    println!(
        "Tor is ready through the bridges after {:.0?}",
        started.elapsed()
    );
    let nodes = candidates();

    let mut outcome = None;
    'rounds: for round in 1..=ROUNDS_THROUGH_BRIDGES {
        if round > 1 {
            std::thread::sleep(BETWEEN_ROUNDS);
        }
        for (position, node) in nodes.iter().enumerate() {
            let other = nodes[(position + 1) % nodes.len()].clone();
            core.set_nodes(Nodes::separate(node.clone(), other).unwrap())
                .unwrap();
            let asked = Instant::now();
            let height = match core.node_height() {
                Ok(height) => height,
                Err(error) => {
                    println!(
                        "round {round}, node {node}: {error} ({:.0?})",
                        asked.elapsed()
                    );
                    continue;
                }
            };
            println!(
                "round {round}, node {node} is at height {height} ({:.0?})",
                asked.elapsed()
            );
            assert!(height > 3_000_000, "a mainnet node is far along: {height}");
            // The last few blocks, as in the test without bridges.
            core.set_restore_height(height.saturating_sub(BLOCKS_TO_SCAN));
            let scanning = Instant::now();
            match core.sync() {
                Ok(progress) => {
                    println!(
                        "synchronised to height {} in {:.0?}, {:.0?} after Tor started",
                        progress.wallet_height,
                        scanning.elapsed(),
                        started.elapsed()
                    );
                    outcome = Some((height, progress));
                    break 'rounds;
                }
                Err(error) => println!(
                    "round {round}, node {node}: synchronising failed: {error} ({:.0?})",
                    scanning.elapsed()
                ),
            }
        }
    }
    let (height, progress) =
        outcome.expect("no public node carried a synchronisation through the bridges");
    assert_eq!(progress.blocks_left(), 0);
    assert!(progress.wallet_height >= height);
    assert_eq!(core.balance().total, Amount::ZERO);
    assert!(core.history().unwrap().is_empty());

    core.close().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

/// The price of XMR, asked of each of its three sources through Tor.
///
/// The sources are ordinary hosts, reached through an exit relay, and two
/// of them stand behind a service that is known to turn Tor away at
/// times. So this says what each answered, and fails only when none of
/// the three names a price: then an app with prices switched on would
/// show none. A source that does not answer is said and is no failure,
/// which is what the other two are for.
#[test]
#[ignore = "needs the Tor network and the price sources"]
fn the_price_of_xmr_is_asked_through_tor() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-price-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let tor = TorService::start(TorConfig {
        state_dir: root.join("tor-state"),
        cache_dir: root.join("tor-cache"),
        bridges: Bridges::none(),
    })
    .expect("Tor starts");
    let started = Instant::now();
    loop {
        let status = tor.status();
        match status.state {
            State::Ready => break,
            State::Failed => panic!("Tor failed to start: {:?}", status.message),
            State::Lost => panic!("Tor lost its network: {:?}", status.message),
            State::Bootstrapping => {}
        }
        assert!(
            started.elapsed() < BOOTSTRAP_TIMEOUT,
            "Tor did not bootstrap in {BOOTSTRAP_TIMEOUT:?}: {:?}",
            status.message
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("Tor is ready after {:.0?}", started.elapsed());

    let asker = tor.price_asker();
    let mut prices = Vec::new();
    // Each source twice: an exit relay that a source turns away says
    // little about the next one, and every question gets its own.
    for source in veil_tor::PriceSource::IN_ORDER {
        for attempt in 1..=2 {
            let asked = Instant::now();
            let answer = asker
                .ask(source)
                .recv_timeout(Duration::from_secs(90))
                .expect("an answer or a reason within the time a question may take");
            match answer {
                Ok(body) => match veil_core::price_in(source, &body) {
                    Some(price) => {
                        println!(
                            "{source}, attempt {attempt}: {price} dollars ({:.0?}, {} bytes)",
                            asked.elapsed(),
                            body.len()
                        );
                        prices.push((source, price));
                        break;
                    }
                    None => println!(
                        "{source}, attempt {attempt}: answered without a price ({:.0?}): {}",
                        asked.elapsed(),
                        String::from_utf8_lossy(&body[..body.len().min(200)])
                    ),
                },
                Err(failure) => println!(
                    "{source}, attempt {attempt}: {failure} ({:.0?})",
                    asked.elapsed()
                ),
            }
        }
    }
    tor.stop();
    let _ = std::fs::remove_dir_all(root);

    println!("{} of 3 sources named a price", prices.len());
    assert!(
        !prices.is_empty(),
        "no source named a price through Tor: an app would show none"
    );
    // A price of XMR in dollars has stood between ten and ten thousand
    // for years. One outside that is a mistake in the reading.
    for (source, price) in &prices {
        let dollars: f64 = price.parse().unwrap();
        assert!(
            (10.0..10_000.0).contains(&dollars),
            "{source} named {price} dollars"
        );
    }
    // Where two answered, they agree to within a twentieth.
    let named: Vec<f64> = prices
        .iter()
        .map(|(_, price)| price.parse().unwrap())
        .collect();
    let lowest = named.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = named.iter().copied().fold(0.0, f64::max);
    assert!(
        highest <= lowest * 1.05,
        "the sources are far apart: {prices:?}"
    );
}

/// Every node an app is built with for the main network, asked through
/// Tor where it is. What an app with real money in it depends on is that
/// enough of them are there, that they are the main network, and that
/// none is on a chain of its own: a node that is far behind the others
/// shows a wallet a balance that is no longer true.
///
/// It says what each node answered. It fails when fewer than half of
/// them answer: a wallet asks six at a time and goes on to the next six
/// only when none of the first answers, and a list of which half is gone
/// is one to choose again (`../check.sh nodes`). It fails as well when a
/// node that answers is more than a few blocks behind the one that is
/// furthest. A node that does not answer is said and is no failure by
/// itself: public nodes come and go, and the wallet passes over one that
/// is not there.
#[test]
#[ignore = "needs the Tor network and the public Monero nodes"]
fn the_public_nodes_of_the_main_network_answer_and_agree() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-nodes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let nodes = candidates();
    assert!(nodes.len() >= 2, "two nodes are needed");

    // Several at a time, each worker with a wallet and a Tor of its own,
    // so that a list of fifty is asked in about a minute; one after the
    // other it took one to twenty seconds a node.
    let began = Instant::now();
    let queue = Mutex::new(nodes.iter().rev().cloned().collect::<Vec<OnionNode>>());
    let heights = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for worker in 0..HEIGHTS_ASKED_AT_ONCE.min(nodes.len()) {
            let lib = lib.clone();
            let (queue, heights, root, nodes) = (&queue, &heights, &root, &nodes);
            scope.spawn(move || {
                let wallet_dir = root.join(format!("wallet-{worker}"));
                std::fs::create_dir_all(&wallet_dir).unwrap();
                let (wallet, _) =
                    Wallet::create(&lib, &wallet_dir.join("wallet"), PASSWORD, Network::Mainnet)
                        .unwrap();
                let (mut core, _) = core_on_tor_in(
                    &root.join(format!("tor-{worker}")),
                    wallet,
                    Nodes::separate(nodes[0].clone(), nodes[1].clone()).unwrap(),
                    false,
                );
                loop {
                    let Some(node) = queue.lock().unwrap().pop() else {
                        break;
                    };
                    core.set_nodes(Nodes::single(node.clone())).unwrap();
                    let asked = Instant::now();
                    match core.node_height() {
                        Ok(height) => {
                            println!(
                                "node {node} is at height {height} ({:.0?})",
                                asked.elapsed()
                            );
                            heights.lock().unwrap().push((node, height));
                        }
                        Err(error) => println!("node {node}: {error} ({:.0?})", asked.elapsed()),
                    }
                }
                core.close().unwrap();
            });
        }
    });
    let heights = heights.into_inner().unwrap();
    println!(
        "{} of {} nodes answered ({:.0?}, {} at a time)",
        heights.len(),
        nodes.len(),
        began.elapsed(),
        HEIGHTS_ASKED_AT_ONCE.min(nodes.len())
    );
    let _ = std::fs::remove_dir_all(root);

    assert!(
        heights.len() >= 2 && heights.len() * 2 >= nodes.len(),
        "{} of {} public nodes answered: fewer than half",
        heights.len(),
        nodes.len()
    );
    let furthest = heights.iter().map(|(_, height)| *height).max().unwrap();
    assert!(
        furthest > 3_000_000,
        "the main network is far along: {furthest}"
    );
    for (node, height) in &heights {
        assert!(
            furthest - height <= BLOCKS_APART,
            "node {node} is at {height}, {} blocks behind the furthest",
            furthest - height
        );
    }
}

/// What helpers add. A new, empty wallet on the main network scans the
/// newest thousand blocks with a public node and seven others serving
/// blocks besides it (`veil_core::HELPERS_AT_ONCE`), then another wallet
/// scans them with that node alone, on a Tor that keeps its first relay
/// between the two. Each says how long its start took and how fast the
/// blocks came after it ([`Timing`]), and the two are held against each
/// other by blocks a second, which blocks fetched twice do not inflate.
/// The helpers go first: the node may have the blocks in memory the
/// second time, which can only help the node alone.
///
/// Numbers, and a failure only when neither synchronisation ends. Nothing
/// is sent.
#[test]
#[ignore = "no check: measures what helpers add; run it with ../check.sh nodes"]
fn how_much_helpers_add() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-helpers-add-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let nodes = candidates();
    let first_two = || Nodes::separate(nodes[0].clone(), nodes[1].clone()).unwrap();

    let (mut core, flow) = core_on_shared_tor(&lib, &root, &root.join("with-helpers"), first_two());
    let height = core.settle_on_nodes(&nodes).expect("a public node answers");
    let first = core.nodes().sync().clone();
    println!("node {first} is at height {height}");
    let mut order = nodes.clone();
    let position = order.iter().position(|node| node == &first).unwrap();
    order.rotate_left(position);
    let begins = height.saturating_sub(BLOCKS_WITH_HELPERS);
    core.set_restore_height(begins);
    let (helped, with_helpers) = Timing::of(&flow, |report| core.sync_with_any(&order, report));
    let sync_node = core.nodes().sync().clone();
    match &helped {
        Ok(progress) => println!(
            "{} blocks from {sync_node} with helpers {}: {with_helpers}",
            progress.wallet_height - begins,
            helper_names(&core)
        ),
        Err(error) => println!("with helpers: {error}; {with_helpers}"),
    }
    core.close().unwrap();

    let (mut core, flow) = core_on_shared_tor(&lib, &root, &root.join("alone"), first_two());
    core.set_nodes(Nodes::single(sync_node.clone())).unwrap();
    core.ask_helpers_at_once(0);
    core.set_restore_height(begins);
    let (unhelped, alone) = Timing::of(&flow, |report| core.sync_with_progress(report));
    match &unhelped {
        Ok(progress) => println!(
            "{} blocks from {sync_node} alone: {alone}",
            progress.wallet_height - begins
        ),
        Err(error) => println!("{sync_node} alone: {error}; {alone}"),
    }
    core.close().unwrap();
    let _ = std::fs::remove_dir_all(&root);

    match (with_helpers.blocks_a_second(), alone.blocks_a_second()) {
        (Some(helped), Some(unhelped)) => println!(
            "after the start, with helpers {helped:.1} blocks/s, alone {unhelped:.1}: \
             {:.1} times as fast",
            helped / unhelped
        ),
        _ => println!("after the start: no speed to compare"),
    }
    assert!(
        helped.is_ok() || unhelped.is_ok(),
        "neither synchronisation ended"
    );
}

/// The candidates `../check.sh nodes` measures: those in
/// `tests/node-candidates.txt`, or in the file `VEIL_NODE_CANDIDATES`
/// names, and the app's own, each once, with whether it is the app's.
fn candidates_to_measure() -> Vec<(OnionNode, bool)> {
    let file = std::env::var_os("VEIL_NODE_CANDIDATES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/node-candidates.txt")
        });
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", file.display()));
    let ours = veil_core::public_nodes(Network::Mainnet);
    let mut list: Vec<(OnionNode, bool)> = ours.iter().map(|node| (node.clone(), true)).collect();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let node: OnionNode = line
            .parse()
            .unwrap_or_else(|_| panic!("{}: not host.onion:port: {line}", file.display()));
        if !list.iter().any(|(listed, _)| *listed == node) {
            list.push((node, false));
        }
    }
    list
}

/// The list `../check.sh nodes` goes by can be read, names every node
/// once, and begins with the app's own. Needs no network.
#[test]
fn the_list_of_candidates_is_read() {
    let list = candidates_to_measure();
    let ours = veil_core::public_nodes(Network::Mainnet);
    assert!(list.len() > ours.len() + 50, "{} candidates", list.len());
    for (position, (node, is_ours)) in list.iter().enumerate() {
        assert_eq!(*is_ours, position < ours.len(), "{node}");
        assert_eq!(
            list.iter().filter(|(other, _)| other == node).count(),
            1,
            "{node} is listed twice"
        );
    }
}

/// A new, empty wallet on the main network in `wallet_dir`, joined to a Tor
/// that keeps what it learns in `tor_root`, so that a Tor started there
/// again is ready in seconds and goes through the same first relay; with
/// its sync listener's count of what came back, for [`Timing`].
fn core_on_shared_tor(
    lib: &WalletLibrary,
    tor_root: &Path,
    wallet_dir: &Path,
    nodes: Nodes,
) -> (Core, Arc<Flow>) {
    let _ = std::fs::remove_dir_all(wallet_dir);
    std::fs::create_dir_all(wallet_dir).unwrap();
    let (wallet, _) =
        Wallet::create(lib, &wallet_dir.join("wallet"), PASSWORD, Network::Mainnet).unwrap();
    core_on_tor_in(tor_root, wallet, nodes, true)
}

/// `wallet` joined to a Tor that keeps what it learns in `tor_root`, once
/// that Tor is ready, saying how its bootstrap goes where `say` is true.
fn core_on_tor_in(tor_root: &Path, wallet: Wallet, nodes: Nodes, say: bool) -> (Core, Arc<Flow>) {
    let tor = TorService::start(TorConfig {
        state_dir: tor_root.join("tor-state"),
        cache_dir: tor_root.join("tor-cache"),
        bridges: Bridges::none(),
    })
    .expect("Tor starts");
    let flow = tor.sync_flow();
    let core = Core::new(tor, wallet, nodes).unwrap();
    wait_for_tor(&core, say);
    (core, flow)
}

/// What was found about one candidate.
#[derive(Default)]
struct Measured {
    /// How long it took to take a connection, if it did.
    there: Option<Duration>,
    /// Where it said its chain ends, and when, since the start.
    height: Option<(u64, Duration)>,
    /// Blocks above or below the others asked about the same time.
    apart: Option<i64>,
    /// How its blocks came to a copy of the wallet every candidate
    /// continues, which has the hashes before them: so its start is the
    /// first answer of blocks, and what follows is its speed.
    timing: Option<Timing>,
    /// Why it got no further, in the words of the error.
    failure: Option<String>,
}

#[test]
#[ignore = "no check: measures candidates for the public nodes; run it with ../check.sh nodes"]
fn candidate_nodes_are_measured() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let list = candidates_to_measure();
    let mut found: Vec<Measured> = list.iter().map(|_| Measured::default()).collect();
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-candidates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let began = Instant::now();
    println!(
        "{} candidates, {} of them the app's own",
        list.len(),
        list.iter().filter(|(_, ours)| *ours).count()
    );

    // Whether each is there: a connection through Tor, closed again with
    // nothing sent, a group at a time, and those that took none asked
    // again once Tor has been at work for a while.
    let tor = TorService::start(TorConfig {
        state_dir: root.join("tor-state"),
        cache_dir: root.join("tor-cache"),
        bridges: Bridges::none(),
    })
    .expect("Tor starts");
    let started = Instant::now();
    while tor.status().state != State::Ready {
        let status = tor.status();
        assert!(
            !matches!(status.state, State::Failed),
            "Tor failed to start: {:?}",
            status.message
        );
        assert!(
            started.elapsed() < BOOTSTRAP_TIMEOUT,
            "Tor did not bootstrap in {BOOTSTRAP_TIMEOUT:?}: {:?}",
            status.message
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("Tor is ready after {:.0?}", started.elapsed());
    for round in 1..=ASKING_ROUNDS {
        let left: Vec<usize> = (0..list.len())
            .filter(|&i| found[i].there.is_none())
            .collect();
        if left.is_empty() {
            break;
        }
        for group in left.chunks(ASK_IN_GROUPS_OF) {
            let asked = Instant::now();
            let answers = tor.ask_whether_there(
                group
                    .iter()
                    .map(|&i| (list[i].0.host().to_owned(), list[i].0.port()))
                    .collect(),
            );
            for _ in 0..group.len() {
                match answers.recv_timeout(Duration::from_secs(60)) {
                    Ok((position, true)) => found[group[position]].there = Some(asked.elapsed()),
                    Ok((_, false)) => {}
                    Err(_) => break,
                }
            }
        }
        println!(
            "round {round} of asking whether they are there: {} of {} took a connection ({:.0?} since the start)",
            found.iter().filter(|m| m.there.is_some()).count(),
            list.len(),
            began.elapsed()
        );
    }
    tor.stop();
    let there: Vec<usize> = (0..list.len())
        .filter(|&i| found[i].there.is_some())
        .collect();
    assert!(
        !there.is_empty(),
        "no candidate took a connection: is Tor reaching its network?"
    );

    // Each that is there, timed over the newest blocks by a copy of one
    // wallet that has the hashes before them, several at a time, each
    // worker on a Tor of its own: where its chain ends, how soon its first
    // answer of blocks came, and how fast the rest did.
    let template = root.join("template");
    let (stands, chain_end) = make_template(&lib, &root.join("tor-template"), &template);
    let at_once = std::env::var("VEIL_NODES_AT_ONCE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(TIMED_AT_ONCE)
        .max(1);
    println!(
        "the wallet each candidate continues stands at block {stands}, {} below the end of \
         the chain; {} candidates are timed {at_once} at a time, each for {:.0?} at most \
         ({:.0?} since the start)",
        chain_end - stands,
        there.len(),
        TIMED_AT_MOST,
        began.elapsed()
    );
    let queue = Mutex::new(there.iter().rev().copied().collect::<Vec<usize>>());
    let results = Mutex::new(Vec::new());
    let timed_from = Instant::now();
    std::thread::scope(|scope| {
        for worker in 0..at_once {
            let lib = lib.clone();
            let (queue, results, list, root, template) =
                (&queue, &results, &list, &root, &template);
            scope.spawn(move || loop {
                let Some(i) = queue.lock().unwrap().pop() else {
                    break;
                };
                // One candidate that brings its worker down, a Tor that
                // does not start say, is its own failure and nobody else's.
                let measured = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    time_candidate(
                        &lib,
                        &root.join(format!("tor-{worker}")),
                        template,
                        &root.join(format!("candidate-{i}")),
                        &list[i].0,
                        began,
                    )
                }))
                .unwrap_or_else(|_| Measured {
                    failure: Some("the measurement itself failed; see above".to_owned()),
                    ..Measured::default()
                });
                println!("{}: {}", list[i].0, describe(&measured));
                results.lock().unwrap().push((i, measured));
            });
        }
    });
    let timed_for = timed_from.elapsed();
    let mut together = 0;
    for (i, measured) in results.into_inner().unwrap() {
        together += measured.timing.as_ref().map_or(0, |timing| timing.bytes);
        found[i].height = measured.height;
        found[i].timing = measured.timing;
        found[i].failure = measured.failure;
    }
    println!(
        "timed in {timed_for:.0?}, {at_once} at a time: together {:.0} MB through this \
         machine's line, {:.0} kB/s",
        together as f64 / 1e6,
        together as f64 / 1e3 / timed_for.as_secs_f64().max(0.001)
    );

    for i in 0..list.len() {
        let Some((height, at)) = found[i].height else {
            continue;
        };
        let mut near: Vec<u64> = found
            .iter()
            .filter_map(|m| m.height)
            .filter(|(_, other)| other.abs_diff(at) <= HEIGHTS_COMPARED_WITHIN)
            .map(|(other, _)| other)
            .collect();
        near.sort_unstable();
        let middle = near[near.len() / 2];
        found[i].apart = Some(height as i64 - middle as i64);
    }

    let speed = |m: &Measured| m.timing.as_ref().and_then(Timing::speed);
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |m: &Measured| {
            (
                speed(m).is_none(),
                m.apart.is_none(),
                m.there.is_none(),
                -(speed(m).unwrap_or(0.0) as i64),
            )
        };
        key(&found[a]).cmp(&key(&found[b]))
    });
    println!();
    println!(
        "candidates measured in {:.0?}, fastest first ('app' = on the app's list now):",
        began.elapsed()
    );
    for &i in &order {
        println!(
            "{:<3} {} {}: {}",
            i + 1,
            if list[i].1 { "app" } else { "   " },
            list[i].0,
            describe(&found[i])
        );
    }
    // The same, one line to a candidate and tabs between, for putting
    // several runs side by side: app, node, seconds to take a connection,
    // blocks apart, seconds to the first blocks, kB/s after them, kB a
    // block, and what failed.
    println!();
    for &i in &order {
        let m = &found[i];
        let first = m.timing.as_ref().and_then(|timing| timing.first);
        let after = m.timing.as_ref().and_then(Timing::after_the_start);
        let number =
            |value: Option<f64>| value.map_or(String::new(), |value| format!("{value:.1}"));
        println!(
            "tsv\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            if list[i].1 { "app" } else { "" },
            list[i].0,
            number(m.there.map(|took| took.as_secs_f64())),
            m.apart.map_or(String::new(), |apart| apart.to_string()),
            number(first.map(|first| first.at.as_secs_f64())),
            number(speed(m)),
            number(after.map(|(blocks, _, bytes)| bytes as f64 / 1e3 / blocks as f64)),
            m.failure.as_deref().unwrap_or("").replace('\t', " ")
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Makes the wallet every candidate continues, in `dir`: a new wallet on
/// the main network that begins [`TEMPLATE_BEGINS_BELOW`] blocks below the
/// end of the chain, has had the hashes of the blocks before that from
/// one of the app's own nodes, and was stopped once its first blocks were
/// scanned. Returns where it stands and where the chain ended.
fn make_template(lib: &WalletLibrary, tor_root: &Path, dir: &Path) -> (u64, u64) {
    let nodes = veil_core::public_nodes(Network::Mainnet);
    let (mut core, _) = core_on_shared_tor(
        lib,
        tor_root,
        dir,
        Nodes::separate(nodes[0].clone(), nodes[1].clone()).unwrap(),
    );
    core.ask_helpers_at_once(0);
    let height = core
        .settle_on_nodes(&nodes)
        .expect("one of the app's nodes answers");
    let mut order = nodes.clone();
    let first = core.nodes().sync().clone();
    let position = order.iter().position(|node| node == &first).unwrap();
    order.rotate_left(position);
    core.set_restore_height(height - TEMPLATE_BEGINS_BELOW);
    let scanned = AtomicBool::new(false);
    let outcome = core.sync_with_any_until(&order, &|| scanned.load(Ordering::SeqCst), &mut |_| {
        scanned.store(true, Ordering::SeqCst)
    });
    match outcome {
        Ok(_) | Err(CoreError::Wallet(veil_wallet::Error::SyncStopped)) => {}
        Err(error) => panic!("the wallet the candidates continue was not made: {error}"),
    }
    let stands = core.sync_progress().wallet_height;
    core.close().unwrap();
    assert!(
        height.saturating_sub(stands) >= TEMPLATE_BEGINS_BELOW / 3,
        "the wallet the candidates continue scanned too far, to {stands} of {height}"
    );
    (stands, height)
}

/// Times `node` over the blocks after those of the wallet in `template`,
/// with a copy of that wallet in `dir`, through a Tor that keeps what it
/// learns in `tor_root`: where it says its chain ends (and when, since
/// `began`), how soon its first answer of blocks comes, and how fast the
/// rest does, for [`TIMED_AT_MOST`] at most.
fn time_candidate(
    lib: &WalletLibrary,
    tor_root: &Path,
    template: &Path,
    dir: &Path,
    node: &OnionNode,
    began: Instant,
) -> Measured {
    let mut measured = Measured::default();
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    for entry in std::fs::read_dir(template).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if entry.file_type().unwrap().is_file() && !name.to_string_lossy().ends_with(".lock") {
            std::fs::copy(entry.path(), dir.join(&name)).unwrap();
        }
    }
    let wallet = match Wallet::open(lib, &dir.join("wallet"), PASSWORD, Network::Mainnet) {
        Ok(wallet) => wallet,
        Err(error) => {
            measured.failure = Some(format!("the copy of the wallet: {error}"));
            return measured;
        }
    };
    let (mut core, flow) = core_on_tor_in(tor_root, wallet, Nodes::single(node.clone()), false);
    let started = Instant::now();
    let mut told = None;
    let (outcome, timing) = Timing::of(&flow, |report| {
        core.continue_sync_told(
            &mut SyncAttempt::through(std::slice::from_ref(node)),
            &|| started.elapsed() >= TIMED_AT_MOST,
            &mut |progress| told = Some((progress.node_height, began.elapsed())),
            report,
        )
    });
    measured.height = told;
    match outcome {
        Ok(_) | Err(CoreError::Wallet(veil_wallet::Error::SyncStopped)) => {}
        Err(error) => measured.failure = Some(error.to_string()),
    }
    measured.timing = Some(timing);
    drop(core.close());
    let _ = std::fs::remove_dir_all(dir);
    measured
}

/// One line about one candidate, for the table.
fn describe(m: &Measured) -> String {
    let there = match m.there {
        Some(took) => format!("there in {:.1} s", took.as_secs_f64()),
        None => "took no connection".to_owned(),
    };
    let height = match (m.height, m.apart) {
        (Some((height, _)), Some(apart)) => {
            format!("; height {height} ({apart:+} against the others)")
        }
        (Some((height, _)), None) => format!("; height {height}"),
        _ => String::new(),
    };
    let timed = match &m.timing {
        Some(timing) => match (timing.first, timing.after_the_start()) {
            (Some(first), Some((blocks, seconds, bytes))) => format!(
                "; first blocks after {:.1} s, then {blocks} blocks at {:.0} kB/s, {:.0} kB a block",
                first.at.as_secs_f64(),
                bytes as f64 / 1e3 / seconds,
                bytes as f64 / 1e3 / blocks as f64
            ),
            (Some(first), None) => format!(
                "; first blocks after {:.1} s, nothing timed after them",
                first.at.as_secs_f64()
            ),
            (None, _) => format!("; no blocks in {:.1} s", timing.took.as_secs_f64()),
        },
        None => String::new(),
    };
    let failure = match &m.failure {
        Some(failure) => format!("; {failure}"),
        None => String::new(),
    };
    format!("{there}{height}{timed}{failure}")
}
