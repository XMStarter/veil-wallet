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
//! Two tests are no check, and the `tor` level leaves them out. The one
//! with `candidate_nodes` in its name belongs to `../check.sh nodes`: it
//! asks every node of a list of candidates for the public list whether it
//! is there, where its chain ends and how fast it serves blocks, several
//! at a time, and prints a table for the owner to choose from. The one
//! with `holds_a_download_back` in its name belongs to `../check.sh
//! speed`: it scans the same thousand blocks with the sync node alone and
//! with twelve helpers spread over one, two and three Tors, and says how
//! fast each was and how busy the processor.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
/// timed over blocks alone, the four or five hundred newest.
const TEMPLATE_BEGINS_BELOW: u64 = 600;
/// How long a candidate's blocks are timed after its first answer of
/// blocks, and how long it may take in all: the first answer of a wallet
/// opened anew brings the node's pool of waiting transactions with it,
/// which can be large.
const TIMED_FOR: Duration = Duration::from_secs(60);
const TIMED_AT_MOST: Duration = Duration::from_secs(180);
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
/// The wallet library's first refresh of a wallet opened in a process asks
/// a node that is not trusted for blocks from the last multiple of this at
/// or below where the wallet stands (`FIRST_REFRESH_GRANULARITY` in
/// `wallet2.cpp`, 128 by Veil's patch `monero/0009` where it was 1024),
/// and throws away those below it.
const FIRST_REFRESH_GRANULARITY: u64 = 128;
/// How many of the newest blocks the test of helpers scans: ten answers of
/// a node, a way long enough for every helper to have work.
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
/// It is told in three parts. Before the wallet's start: a wallet that
/// begins later than it stands, a new one, first asks the node for the
/// hash of every block from the wallet library's last checkpoint to where
/// it begins, ten thousand to an answer and one answer after the other;
/// and the first refresh of any wallet opened in a process, through a node
/// that is not trusted, then asks for blocks from the last multiple of
/// [`FIRST_REFRESH_GRANULARITY`] at or below where it stands, so that up to
/// 127 blocks it has already, or does not scan, come again and are thrown
/// away. The library reports both as it
/// would blocks it scans, every thousandth height: reports at or below
/// where the wallet began are of those. Helpers begin after the node's
/// first answer, which starts below the wallet's start, and fetch blocks
/// above it while the wallet is still there, so with helpers what comes
/// before the start has blocks of the way in it too, and what follows is
/// the rest: compare such runs by the whole. Then the node's first answer of
/// blocks above it comes, and with it, at the first synchronisation of a
/// wallet, the node's pool of transactions that wait for a block, which a
/// public node sends a hundred at a time and the library asks for to the
/// last before it goes on. Then blocks, and how fast they come is the
/// speed of a download. Bytes fetched twice, by a helper that was left on
/// the way or by one with nothing else to do, are counted with the rest,
/// which is why the kilobytes a block are said too.
struct Timing {
    /// How long it took, and what came back meanwhile.
    took: Duration,
    bytes: u64,
    /// Where the wallet stood before: a report at or below it is of hashes
    /// or of blocks below it fetched again.
    begins: u64,
    /// The last report before the start, the first of blocks above it and
    /// the last: when, what had come by then, and the height reported.
    /// Reports come about once a second.
    hashes: Option<Mark>,
    first: Option<Mark>,
    last: Option<Mark>,
    /// Where the wallet stood at the end, if it ended well.
    end: Option<u64>,
    /// Every report at or below where the wallet began, for
    /// [`Timing::before_the_start`]. Not handed from one process to
    /// another.
    before: Vec<Mark>,
}

#[derive(Clone, Copy)]
struct Mark {
    at: Duration,
    bytes: u64,
    height: u64,
}

impl Mark {
    fn to_text(mark: Option<Mark>) -> String {
        match mark {
            Some(mark) => format!("{},{},{}", mark.at.as_millis(), mark.bytes, mark.height),
            None => "-".to_owned(),
        }
    }

    fn from_text(text: &str) -> Option<Option<Mark>> {
        if text == "-" {
            return Some(None);
        }
        let mut parts = text.split(',');
        let at = Duration::from_millis(parts.next()?.parse().ok()?);
        let bytes = parts.next()?.parse().ok()?;
        let height = parts.next()?.parse().ok()?;
        Some(Some(Mark { at, bytes, height }))
    }
}

impl Timing {
    /// Runs `sync`, handing it the report to give the core, and times it
    /// by `flow`, the sync listener's count of what came back. `begins` is
    /// where the wallet stands before it, or where it is to begin, the
    /// higher of the two.
    fn of(
        flow: &Flow,
        begins: u64,
        sync: impl FnOnce(&mut (dyn FnMut(SyncProgress) + Send)) -> Result<SyncProgress, CoreError>,
    ) -> (Result<SyncProgress, CoreError>, Timing) {
        let began = Instant::now();
        let before = flow.received();
        let mut hashes = None;
        let mut first = None;
        let mut last = None;
        let mut reported_before = Vec::new();
        let outcome = {
            let mut report = |progress: SyncProgress| {
                let mark = Mark {
                    at: began.elapsed(),
                    bytes: flow.received() - before,
                    height: progress.wallet_height,
                };
                if mark.height <= begins {
                    hashes = Some(mark);
                    reported_before.push(mark);
                } else {
                    first.get_or_insert(mark);
                    last = Some(mark);
                }
            };
            sync(&mut report)
        };
        let timing = Timing {
            took: began.elapsed(),
            bytes: flow.received() - before,
            begins,
            hashes,
            first,
            last,
            end: outcome.as_ref().ok().map(|progress| progress.wallet_height),
            before: reported_before,
        };
        (outcome, timing)
    }

    /// The blocks after the first that were reported, the seconds they took
    /// and the bytes they were: to the end where it ended well, else to the
    /// last report.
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

    /// One line, for handing from one process to another.
    fn to_line(&self) -> String {
        format!(
            "{} {} {} {} {} {} {}",
            self.took.as_millis(),
            self.bytes,
            self.begins,
            Mark::to_text(self.hashes),
            Mark::to_text(self.first),
            Mark::to_text(self.last),
            self.end.map_or("-".to_owned(), |end| end.to_string())
        )
    }

    fn from_line(line: &str) -> Option<Timing> {
        let fields: Vec<&str> = line.split(' ').collect();
        let [took, bytes, begins, hashes, first, last, end] = fields.as_slice() else {
            return None;
        };
        Some(Timing {
            took: Duration::from_millis(took.parse().ok()?),
            bytes: bytes.parse().ok()?,
            begins: begins.parse().ok()?,
            hashes: Mark::from_text(hashes)?,
            first: Mark::from_text(first)?,
            last: Mark::from_text(last)?,
            end: match *end {
                "-" => None,
                end => Some(end.parse().ok()?),
            },
            before: Vec::new(),
        })
    }

    /// Each report before the wallet's start, as seconds, the height
    /// reported and megabytes by then. The library reports every
    /// thousandth height there, whether it is given hashes, ten thousand
    /// to an answer, or blocks, which it does not scan below where the
    /// wallet begins: by how far the height moves between two reports,
    /// a second apart, and what came meanwhile, the two can be told
    /// apart.
    fn before_the_start(&self) -> String {
        let marks: Vec<String> = self
            .before
            .iter()
            .map(|mark| {
                format!(
                    "{:.1} s {} {:.1} MB",
                    mark.at.as_secs_f64(),
                    mark.height,
                    mark.bytes as f64 / 1e6
                )
            })
            .collect();
        format!(
            "{} reports before block {}: {}",
            marks.len(),
            self.begins,
            marks.join(" | ")
        )
    }
}

impl std::fmt::Display for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let megabytes = |bytes: u64| bytes as f64 / 1e6;
        let mut done = Mark {
            at: Duration::ZERO,
            bytes: 0,
            height: self.begins,
        };
        if let Some(hashes) = self.hashes {
            let again_from = self.begins / FIRST_REFRESH_GRANULARITY * FIRST_REFRESH_GRANULARITY;
            write!(
                f,
                "before block {}, hashes where there were any, the {} blocks from \
                 block {again_from} fetched again and whatever helpers fetched ahead \
                 meanwhile: {:.1} s, {:.1} MB; ",
                self.begins,
                self.begins - again_from,
                hashes.at.as_secs_f64(),
                megabytes(hashes.bytes)
            )?;
            done = hashes;
        }
        match self.first {
            Some(first) => write!(
                f,
                "the first answer of blocks, and of waiting transactions: {:.1} s, {:.1} MB",
                (first.at - done.at).as_secs_f64(),
                megabytes(first.bytes - done.bytes)
            )?,
            None => write!(
                f,
                "after that, to the end, with no report of blocks: {:.1} s, {:.1} MB",
                (self.took - done.at).as_secs_f64(),
                megabytes(self.bytes - done.bytes)
            )?,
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
        let begins = height.saturating_sub(BLOCKS_TO_SCAN);
        core.set_restore_height(begins);
        let (synchronised, timing) =
            Timing::of(&flow, begins, |report| core.sync_with_progress(report));
        match synchronised {
            Ok(progress) => {
                println!(
                    "synchronised to height {}: {timing}",
                    progress.wallet_height
                );
                println!("{}", timing.before_the_start());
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
    let (synchronised, timing) =
        Timing::of(&flow, begins, |report| core.sync_with_any(&order, report));
    let progress = synchronised.expect("no public node carried the synchronisation over Tor");
    println!(
        "{} blocks from {} with helpers {} and the next in their place: {timing}",
        progress.wallet_height - begins,
        core.nodes().sync(),
        helper_names(&core),
    );
    println!("{}", timing.before_the_start());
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

/// Not a check: what holds a download back. A copy of one wallet that has
/// everything before the newest thousand blocks or so scans them eight
/// times: with the sync node alone, then with twelve helpers besides it
/// through one Tor, through two and through three, each Tor with a first
/// relay of its own, and then the same again the other way round, so that
/// a node having the blocks in memory by then favours no spread. The wallet
/// reaches the nodes through a proxy of a few lines in front of the Tors'
/// listeners ([`Splitter`]), which hands each node to its Tor; the sync
/// node and the helpers are dealt to the Tors in turn. Before each run
/// every Tor is asked whether its nodes are there, so that each run begins
/// with its ways through Tor found. Each run says how many blocks came a
/// second, what came through each Tor, and the processor time it took:
/// the wallet's threads and Tor's, and how busy the busiest of each was.
///
/// How to read it: if more Tors fetch clearly faster than one, what all
/// the connections of one Tor share holds a download back, its first relay
/// or the Tor client itself. If not, and a thread of the wallet was busy
/// for most of a run, the wallet's own work does. If neither, the machine's
/// line or the nodes. Nothing is sent; fails only when no run ends.
#[test]
#[ignore = "no check: what holds a download back; run it with ../check.sh speed"]
fn what_holds_a_download_back() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let root: PathBuf =
        std::env::temp_dir().join(format!("veil-core-holds-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let template = root.join("template");
    let tor_roots: Vec<PathBuf> = (0..TORS_AT_MOST)
        .map(|number| root.join(format!("tor-{number}")))
        .collect();
    // The first Tor makes the wallet every run continues, and then goes on
    // with what it has learned, its first relay among it.
    let (stands, chain_end) = make_template(&lib, &tor_roots[0], &template, BLOCKS_WITH_HELPERS);
    println!(
        "every run continues a wallet that stands at {stands}, {} blocks below the end of the \
         chain at {chain_end}",
        chain_end - stands
    );
    let tors: Vec<TorService> = tor_roots
        .iter()
        .map(|tor_root| {
            TorService::start(TorConfig {
                state_dir: tor_root.join("tor-state"),
                cache_dir: tor_root.join("tor-cache"),
                bridges: Bridges::none(),
            })
            .expect("Tor starts")
        })
        .collect();
    for (number, tor) in tors.iter().enumerate() {
        let took = wait_for_tor_service(tor);
        println!("Tor {} ready after {:.0} s", number + 1, took.as_secs_f64());
    }

    let nodes = candidates();
    let there = whether_there(&tors[0], &nodes.iter().collect::<Vec<_>>());
    let answering: Vec<OnionNode> = nodes
        .iter()
        .zip(&there)
        .filter(|(_, there)| **there)
        .map(|(node, _)| node.clone())
        .collect();
    println!(
        "{} of {} public nodes are there",
        answering.len(),
        nodes.len()
    );
    assert!(
        answering.len() >= 2,
        "fewer than two public nodes are there"
    );
    let sync = answering[0].clone();
    let helpers: Vec<OnionNode> = answering[1..]
        .iter()
        .take(veil_core::HELPERS_LISTED)
        .cloned()
        .collect();
    println!(
        "sync node {sync}; helpers {}, {} at a time",
        helpers
            .iter()
            .map(short_name)
            .collect::<Vec<_>>()
            .join(", "),
        veil_core::HELPERS_AT_ONCE
    );

    let splitter = Splitter::start(
        tors.iter()
            .map(|tor| tor.socks_port(veil_tor::Purpose::Sync))
            .collect(),
    );
    let flows: Vec<Arc<Flow>> = tors.iter().map(TorService::sync_flow).collect();
    let spreads: Vec<Spread> = SPREADS
        .iter()
        .chain(SPREADS.iter().rev())
        .copied()
        .collect();
    let mut runs: Vec<(Spread, Download)> = Vec::new();
    for (number, spread) in spreads.into_iter().enumerate() {
        let download = Download::run(DownloadJob {
            lib: &lib,
            template: &template,
            dir: &root.join(format!("run-{number}")),
            tors: &tors,
            flows: &flows,
            splitter: &splitter,
            sync: &sync,
            helpers: &helpers,
            spread,
            stands,
        });
        println!("{}: {download}", spread.name());
        runs.push((spread, download));
    }

    println!(
        "what holds a download back, blocks a second, on {} processors:",
        processors()
    );
    let alone = mean_speed(&runs, Spread::Alone);
    for spread in SPREADS {
        let speeds: Vec<String> = runs
            .iter()
            .filter(|(each, _)| *each == spread)
            .map(|(_, download)| match download.blocks_a_second() {
                Some(speed) => format!("{speed:.1}"),
                None => "-".to_owned(),
            })
            .collect();
        let against = match (mean_speed(&runs, spread), alone) {
            (Some(speed), Some(alone)) if alone > 0.0 => {
                format!(", {:.2} times the sync node alone", speed / alone)
            }
            _ => String::new(),
        };
        println!("  {}: {}{against}", spread.name(), speeds.join(" and "));
    }
    for tor in tors {
        tor.stop();
    }
    for (number, tor_root) in tor_roots.iter().enumerate() {
        println!("Tor {}: first relay {}", number + 1, first_relay(tor_root));
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        runs.iter().any(|(_, download)| download.failure.is_none()),
        "no run ended"
    );
}

/// The most Tors [`what_holds_a_download_back`] spreads a download over.
const TORS_AT_MOST: usize = 3;
/// The spreads of [`what_holds_a_download_back`], in the order of its first
/// four runs.
const SPREADS: [Spread; 4] = [
    Spread::Alone,
    Spread::Tors(1),
    Spread::Tors(2),
    Spread::Tors(TORS_AT_MOST),
];
/// The longest a run of [`what_holds_a_download_back`] may take.
const RUN_AT_MOST: Duration = Duration::from_secs(240);
/// How long nodes are given to say through Tor that they are there.
const THERE_WITHIN: Duration = Duration::from_secs(60);

/// How a download of [`what_holds_a_download_back`] is spread.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spread {
    /// The sync node alone, through the first Tor.
    Alone,
    /// The sync node and the helpers, dealt in turn to so many Tors.
    Tors(usize),
}

impl Spread {
    fn name(self) -> String {
        match self {
            Spread::Alone => "the sync node alone".to_owned(),
            Spread::Tors(1) => format!("with {} helpers, one Tor", veil_core::HELPERS_AT_ONCE),
            Spread::Tors(tors) => {
                format!("with {} helpers, {tors} Tors", veil_core::HELPERS_AT_ONCE)
            }
        }
    }

    fn tors(self) -> usize {
        match self {
            Spread::Alone => 1,
            Spread::Tors(tors) => tors,
        }
    }
}

/// What one run of [`what_holds_a_download_back`] is given.
struct DownloadJob<'a> {
    lib: &'a WalletLibrary,
    template: &'a Path,
    dir: &'a Path,
    tors: &'a [TorService],
    flows: &'a [Arc<Flow>],
    splitter: &'a Splitter,
    sync: &'a OnionNode,
    helpers: &'a [OnionNode],
    spread: Spread,
    stands: u64,
}

/// How one run of [`what_holds_a_download_back`] went.
struct Download {
    blocks: u64,
    took: Duration,
    /// What came back through each Tor.
    bytes: Vec<u64>,
    /// What came back from each node, by the first label of its name, the
    /// most first.
    by_node: Vec<(String, u64)>,
    cpu: CpuUse,
    failure: Option<String>,
}

impl Download {
    fn run(job: DownloadJob<'_>) -> Download {
        let tors = job.spread.tors();
        let sources: Vec<&OnionNode> = std::iter::once(job.sync)
            .chain(match job.spread {
                Spread::Alone => [].iter(),
                Spread::Tors(_) => job.helpers.iter(),
            })
            .collect();
        job.splitter.route(
            sources
                .iter()
                .enumerate()
                .map(|(number, node)| (node.host().to_owned(), number % tors))
                .collect(),
        );
        for (tor, service) in job.tors.iter().enumerate().take(tors) {
            let its: Vec<&OnionNode> = sources
                .iter()
                .enumerate()
                .filter(|(number, _)| number % tors == tor)
                .map(|(_, node)| *node)
                .collect();
            whether_there(service, &its);
        }
        copy_template(job.template, job.dir);
        let mut wallet =
            Wallet::open(job.lib, &job.dir.join("wallet"), PASSWORD, Network::Mainnet).unwrap();
        let as_node = |node: &OnionNode| veil_wallet::Node::Onion {
            host: node.host().to_owned(),
            port: node.port(),
            socks_port: job.splitter.port,
        };
        wallet.connect(&as_node(job.sync)).unwrap();
        if job.spread != Spread::Alone {
            let helpers: Vec<veil_wallet::Node> = job.helpers.iter().map(as_node).collect();
            wallet
                .set_helpers(&helpers, veil_core::HELPERS_AT_ONCE, veil_core::SILENT_FOR)
                .unwrap();
        }
        let bytes_before: Vec<u64> = job.flows.iter().map(|flow| flow.received()).collect();
        let by_node_before = job.splitter.received();
        let cpu_before = Cpu::now();
        let started = Instant::now();
        let outcome = wallet.refresh_until(&|| started.elapsed() >= RUN_AT_MOST, &mut |_| {});
        let took = started.elapsed();
        let cpu = Cpu::now().since(&cpu_before);
        let mut by_node: Vec<(String, u64)> = job
            .splitter
            .received()
            .into_iter()
            .map(|(host, bytes)| {
                let before = by_node_before.get(&host).copied().unwrap_or(0);
                (host.chars().take(8).collect(), bytes - before)
            })
            .filter(|(_, bytes)| *bytes > 0)
            .collect();
        by_node.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        let bytes = job
            .flows
            .iter()
            .zip(&bytes_before)
            .map(|(flow, before)| flow.received() - before)
            .collect();
        let blocks = wallet
            .sync_progress()
            .wallet_height
            .saturating_sub(job.stands);
        drop(wallet.close());
        let _ = std::fs::remove_dir_all(job.dir);
        Download {
            blocks,
            took,
            bytes,
            by_node,
            cpu,
            failure: outcome.err().map(|error| error.to_string()),
        }
    }

    fn blocks_a_second(&self) -> Option<f64> {
        (self.failure.is_none() && self.blocks > 0)
            .then(|| self.blocks as f64 / self.took.as_secs_f64())
    }
}

impl std::fmt::Display for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let seconds = self.took.as_secs_f64();
        let share = |of: Duration| 100.0 * of.as_secs_f64() / seconds;
        let through: Vec<String> = self
            .bytes
            .iter()
            .enumerate()
            .filter(|(_, bytes)| **bytes > 0)
            .map(|(tor, bytes)| format!("Tor {} {:.1} MB", tor + 1, *bytes as f64 / 1e6))
            .collect();
        write!(
            f,
            "{} blocks in {seconds:.1} s, {:.1} blocks/s, {:.1} MB ({}); processor: the wallet \
             {:.1} s, its busiest thread {:.0}% of the run; Tor {:.1} s, its busiest thread \
             {:.0}%; all {:.1} s",
            self.blocks,
            self.blocks as f64 / seconds,
            self.bytes.iter().sum::<u64>() as f64 / 1e6,
            through.join(", "),
            self.cpu.wallet.as_secs_f64(),
            share(self.cpu.wallet_busiest),
            self.cpu.tor.as_secs_f64(),
            share(self.cpu.tor_busiest),
            self.cpu.all.as_secs_f64()
        )?;
        let by_node: Vec<String> = self
            .by_node
            .iter()
            .map(|(node, bytes)| format!("{node} {:.1}", *bytes as f64 / 1e6))
            .collect();
        write!(f, "; MB by node: {}", by_node.join(", "))?;
        if let Some(failure) = &self.failure {
            write!(f, "; ended with: {failure}")?;
        }
        Ok(())
    }
}

/// The mean of the blocks a second of the runs of `spread` that ended.
fn mean_speed(runs: &[(Spread, Download)], spread: Spread) -> Option<f64> {
    let speeds: Vec<f64> = runs
        .iter()
        .filter(|(each, _)| *each == spread)
        .filter_map(|(_, download)| download.blocks_a_second())
        .collect();
    (!speeds.is_empty()).then(|| speeds.iter().sum::<f64>() / speeds.len() as f64)
}

fn processors() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// The first label of a node's name, for lists.
fn short_name(node: &OnionNode) -> String {
    node.host().chars().take(8).collect()
}

/// Waits for `tor` to be ready and says how long that took.
fn wait_for_tor_service(tor: &TorService) -> Duration {
    let started = Instant::now();
    loop {
        let status = tor.status();
        match status.state {
            State::Ready => return started.elapsed(),
            State::Failed => panic!("Tor failed to start: {:?}", status.message),
            State::Lost | State::Bootstrapping => {}
        }
        assert!(
            started.elapsed() < BOOTSTRAP_TIMEOUT,
            "Tor did not bootstrap in {BOOTSTRAP_TIMEOUT:?}: {:?}",
            status.message
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Which of `nodes` say through `tor` that they are there within
/// [`THERE_WITHIN`]. Leaves `tor` with a way to each that does, which it
/// keeps for ten minutes.
fn whether_there(tor: &TorService, nodes: &[&OnionNode]) -> Vec<bool> {
    let answers = tor.ask_whether_there(
        nodes
            .iter()
            .map(|node| (node.host().to_owned(), node.port()))
            .collect(),
    );
    let mut there = vec![false; nodes.len()];
    let until = Instant::now() + THERE_WITHIN;
    for _ in 0..nodes.len() {
        let Some(left) = until.checked_duration_since(Instant::now()) else {
            break;
        };
        match answers.recv_timeout(left) {
            Ok((position, yes)) => there[position] = yes,
            Err(_) => break,
        }
    }
    there
}

/// The first relay a Tor that kept its state in `tor_root` had confirmed,
/// as Arti wrote it down, or why that is not known.
fn first_relay(tor_root: &Path) -> String {
    let Some(file) = find_file(&tor_root.join("tor-state"), "guards.json") else {
        return "not known: no guards.json".to_owned();
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return "not known: guards.json cannot be read".to_owned();
    };
    let Ok(guards) = serde_json::from_str::<serde_json::Value>(&text) else {
        return "not known: guards.json is no JSON".to_owned();
    };
    // Arti keeps several sets of guards; the one for circuits without
    // bridges is `default`.
    match guards
        .get("default")
        .and_then(|set| set.get("confirmed"))
        .and_then(|confirmed| confirmed.get(0))
    {
        Some(first) => first.to_string().chars().take(120).collect(),
        None => "not known: none confirmed".to_owned(),
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if entry.file_name() == name {
            return Some(path);
        }
    }
    None
}

/// Copies the files of the wallet in `template` into a new `dir`, without
/// its lock.
fn copy_template(template: &Path, dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    for entry in std::fs::read_dir(template).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if entry.file_type().unwrap().is_file() && !name.to_string_lossy().ends_with(".lock") {
            std::fs::copy(entry.path(), dir.join(&name)).unwrap();
        }
    }
}

/// A SOCKS proxy on loopback, in front of several Tors' sync listeners,
/// that hands each connection to the Tor its node is routed to, the first
/// where it is routed nowhere. It reads the request the wallet library
/// sends, which is SOCKS4a with the node's name in it, and passes it on as
/// it came; what follows passes both ways untouched.
struct Splitter {
    port: u16,
    routes: Arc<Mutex<std::collections::HashMap<String, usize>>>,
    /// What came back from each node, by its name, since the start.
    from: Arc<Mutex<std::collections::HashMap<String, Arc<AtomicU64>>>>,
}

impl Splitter {
    fn start(listeners: Vec<u16>) -> Splitter {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let routes: Arc<Mutex<std::collections::HashMap<String, usize>>> = Arc::default();
        let from: Arc<Mutex<std::collections::HashMap<String, Arc<AtomicU64>>>> = Arc::default();
        let looked_up = Arc::clone(&routes);
        let counted = Arc::clone(&from);
        let listeners = Arc::new(listeners);
        std::thread::Builder::new()
            .name("veil-splitter".into())
            .spawn(move || {
                for client in listener.incoming() {
                    let Ok(client) = client else { return };
                    let routes = Arc::clone(&looked_up);
                    let from = Arc::clone(&counted);
                    let listeners = Arc::clone(&listeners);
                    let _ = std::thread::Builder::new()
                        .name("veil-splitter".into())
                        .spawn(move || drop(split(client, &routes, &from, &listeners)));
                }
            })
            .unwrap();
        Splitter { port, routes, from }
    }

    /// What has come back from each node so far, by its name.
    fn received(&self) -> std::collections::HashMap<String, u64> {
        self.from
            .lock()
            .unwrap()
            .iter()
            .map(|(host, bytes)| (host.clone(), bytes.load(Ordering::SeqCst)))
            .collect()
    }

    /// Hands each node named from now on to the Tor its number says.
    fn route(&self, routes: std::collections::HashMap<String, usize>) {
        *self.routes.lock().unwrap() = routes;
    }
}

fn split(
    mut client: std::net::TcpStream,
    routes: &Mutex<std::collections::HashMap<String, usize>>,
    from: &Mutex<std::collections::HashMap<String, Arc<AtomicU64>>>,
    listeners: &[u16],
) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let mut request = vec![0u8; 8];
    client.read_exact(&mut request)?;
    if request[0] != 4 {
        return Err(std::io::Error::other("not SOCKS4a"));
    }
    // A user's name ending in a zero byte, and, where the address is
    // 0.0.0.x, a name of the host ending in another.
    let ends = if request[4..7] == [0, 0, 0] && request[7] != 0 {
        2
    } else {
        1
    };
    let mut zeros = 0;
    let mut host = Vec::new();
    while zeros < ends {
        let mut byte = [0u8];
        client.read_exact(&mut byte)?;
        request.push(byte[0]);
        if byte[0] == 0 {
            zeros += 1;
        } else if zeros == 1 {
            host.push(byte[0]);
        }
    }
    let host = String::from_utf8_lossy(&host).into_owned();
    let tor = routes.lock().unwrap().get(&host).copied().unwrap_or(0);
    let mut upstream = std::net::TcpStream::connect(("127.0.0.1", listeners[tor]))?;
    upstream.write_all(&request)?;
    let (mut from_client, mut to_upstream) = (client.try_clone()?, upstream.try_clone()?);
    std::thread::Builder::new()
        .name("veil-splitter".into())
        .spawn(move || {
            let _ = std::io::copy(&mut from_client, &mut to_upstream);
            let _ = to_upstream.shutdown(std::net::Shutdown::Write);
        })?;
    let counter = Arc::clone(from.lock().unwrap().entry(host).or_default());
    let mut chunk = [0u8; 16384];
    while let Ok(read @ 1..) = upstream.read(&mut chunk) {
        counter.fetch_add(read as u64, Ordering::SeqCst);
        if client.write_all(&chunk[..read]).is_err() {
            break;
        }
    }
    let _ = client.shutdown(std::net::Shutdown::Write);
    Ok(())
}

/// Processor time of this process: of each of its threads, by the name the
/// thread has, and of all of them, those that have ended included.
struct Cpu {
    threads: std::collections::HashMap<String, (String, Duration)>,
    all: Duration,
}

/// Processor time between two [`Cpu`]s: of the threads named `veil-tor`,
/// which are the Tors', of the others but the proxy's, which are the
/// wallet's and the wallet library's, and of the busiest of each.
struct CpuUse {
    wallet: Duration,
    wallet_busiest: Duration,
    tor: Duration,
    tor_busiest: Duration,
    all: Duration,
}

impl Cpu {
    fn now() -> Cpu {
        // SAFETY: sysconf reads a setting of the system and touches no
        // memory of ours.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let mut threads = std::collections::HashMap::new();
        for entry in std::fs::read_dir("/proc/self/task")
            .into_iter()
            .flatten()
            .flatten()
        {
            let id = entry.file_name().to_string_lossy().into_owned();
            let (Ok(name), Ok(stat)) = (
                std::fs::read_to_string(entry.path().join("comm")),
                std::fs::read_to_string(entry.path().join("stat")),
            ) else {
                continue;
            };
            // After the name in brackets: the state, then twelve more
            // fields, of which the last two are the time in user mode and
            // in the kernel, in ticks.
            let Some(rest) = stat.rsplit_once(')').map(|(_, rest)| rest) else {
                continue;
            };
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let (Some(user), Some(kernel)) = (
                fields.get(11).and_then(|value| value.parse::<u64>().ok()),
                fields.get(12).and_then(|value| value.parse::<u64>().ok()),
            ) else {
                continue;
            };
            let time = Duration::from_secs_f64((user + kernel) as f64 / ticks);
            threads.insert(id, (name.trim().to_owned(), time));
        }
        // SAFETY: an all-zero rusage is a valid value, and getrusage writes
        // only into the one it is given.
        let all = unsafe {
            let mut usage: libc::rusage = std::mem::zeroed();
            libc::getrusage(libc::RUSAGE_SELF, &mut usage);
            let seconds = |time: libc::timeval| {
                Duration::from_secs(time.tv_sec as u64) + Duration::from_micros(time.tv_usec as u64)
            };
            seconds(usage.ru_utime) + seconds(usage.ru_stime)
        };
        Cpu { threads, all }
    }

    fn since(&self, before: &Cpu) -> CpuUse {
        let mut usage = CpuUse {
            wallet: Duration::ZERO,
            wallet_busiest: Duration::ZERO,
            tor: Duration::ZERO,
            tor_busiest: Duration::ZERO,
            all: self.all.saturating_sub(before.all),
        };
        for (id, (name, time)) in &self.threads {
            let earlier = before
                .threads
                .get(id)
                .map_or(Duration::ZERO, |(_, time)| *time);
            let spent = time.saturating_sub(earlier);
            if name.starts_with("veil-tor") {
                usage.tor += spent;
                usage.tor_busiest = usage.tor_busiest.max(spent);
            } else if !name.starts_with("veil-splitter") {
                usage.wallet += spent;
                usage.wallet_busiest = usage.wallet_busiest.max(spent);
            }
        }
        usage
    }
}

/// The proxy of [`what_holds_a_download_back`] hands each node to the
/// listener it is routed to, the first where it is routed nowhere, passes
/// the request on as it came, and then what follows both ways. Needs no
/// network.
#[test]
fn the_splitter_hands_each_node_to_its_tor() {
    use std::io::{Read, Write};
    let listeners: Vec<std::net::TcpListener> = (0..2)
        .map(|_| std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap())
        .collect();
    let splitter = Splitter::start(
        listeners
            .iter()
            .map(|listener| listener.local_addr().unwrap().port())
            .collect(),
    );
    splitter.route([("b.onion".to_owned(), 1)].into_iter().collect());
    for (host, routed_to) in [("a.onion", 0), ("b.onion", 1), ("a.onion", 0)] {
        let mut request = vec![4, 1, 0x46, 0x99, 0, 0, 0, 1];
        request.extend_from_slice(b"veil\0");
        request.extend_from_slice(host.as_bytes());
        request.push(0);
        let mut client = std::net::TcpStream::connect(("127.0.0.1", splitter.port)).unwrap();
        client.write_all(&request).unwrap();
        client.write_all(b"ping").unwrap();
        let mut upstream = accept_within(&listeners[routed_to], Duration::from_secs(5))
            .unwrap_or_else(|| panic!("{host} did not come to listener {routed_to}"));
        let mut came = vec![0u8; request.len() + 4];
        upstream.read_exact(&mut came).unwrap();
        assert_eq!(came[..request.len()], request[..], "{host}");
        assert_eq!(&came[request.len()..], b"ping");
        upstream.write_all(&[0, 0x5a, 0, 0, 0, 0, 0, 0]).unwrap();
        upstream.write_all(b"pong").unwrap();
        let mut back = [0u8; 12];
        client.read_exact(&mut back).unwrap();
        assert_eq!(back[1], 0x5a);
        assert_eq!(&back[8..], b"pong");
        let counted = splitter.received().get(host).copied().unwrap_or(0);
        assert!(counted >= 12, "{host}: {counted} bytes counted");
        let other = &listeners[1 - routed_to];
        assert!(
            accept_within(other, Duration::from_millis(100)).is_none(),
            "{host} came to listener {} too",
            1 - routed_to
        );
    }
}

fn accept_within(
    listener: &std::net::TcpListener,
    within: Duration,
) -> Option<std::net::TcpStream> {
    listener.set_nonblocking(true).unwrap();
    let until = Instant::now() + within;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                return Some(stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= until {
                    return None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("accept: {error}"),
        }
    }
}

/// [`what_holds_a_download_back`] counts processor time by the thread it
/// was spent on: a thread named as Tor's threads are is Tor's, another is
/// the wallet's. Needs no network.
#[test]
fn processor_time_is_told_by_the_thread_it_was_spent_on() {
    let stop = Arc::new(AtomicBool::new(false));
    let busy = |name: &str| {
        let stop = Arc::clone(&stop);
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let mut count = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    count = std::hint::black_box(count.wrapping_add(1));
                }
            })
            .unwrap()
    };
    let before = Cpu::now();
    let threads = [busy("veil-tor"), busy("someone else")];
    std::thread::sleep(Duration::from_millis(400));
    // While they still run: a thread that has ended is gone from /proc.
    let after = Cpu::now();
    stop.store(true, Ordering::Relaxed);
    for thread in threads {
        thread.join().unwrap();
    }
    let usage = after.since(&before);
    assert!(
        usage.tor >= Duration::from_millis(40),
        "Tor's: {:?}",
        usage.tor
    );
    assert!(usage.tor_busiest >= Duration::from_millis(40));
    assert!(
        usage.wallet >= Duration::from_millis(40),
        "the wallet's: {:?}",
        usage.wallet
    );
    assert!(usage.all >= usage.tor_busiest + usage.wallet_busiest);
}

/// What a worker process of `../check.sh nodes` says of a timing is what
/// the test that started it reads back. Needs no network.
#[test]
fn a_timing_crosses_from_one_process_to_another() {
    let mark = |at, bytes, height| {
        Some(Mark {
            at: Duration::from_millis(at),
            bytes,
            height,
        })
    };
    for timing in [
        Timing {
            took: Duration::from_millis(61_234),
            bytes: 25_000_123,
            begins: 3_818_700,
            hashes: None,
            first: mark(4_100, 1_200_000, 3_818_800),
            last: mark(60_900, 24_900_000, 3_819_190),
            end: Some(3_819_201),
            before: Vec::new(),
        },
        Timing {
            took: Duration::from_millis(40_800),
            bytes: 20_000_000,
            begins: 3_819_190,
            hashes: mark(9_000, 1_500_000, 3_819_190),
            first: None,
            last: None,
            end: None,
            before: Vec::new(),
        },
    ] {
        let line = timing.to_line();
        let back = Timing::from_line(&line).expect("the line reads back");
        assert_eq!(back.to_line(), line);
        assert_eq!(back.to_string(), timing.to_string());
    }
    assert!(Timing::from_line("1 2 3").is_none());
    assert!(Timing::from_line("1 2 3 - - - x").is_none());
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
    /// blocks from the last multiple of 128 below where the copy stands,
    /// which the first refresh of a wallet opened anew fetches again, and
    /// the first answer of blocks; what follows is its speed.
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
    // wallet that has everything before them, several at a time. Each
    // worker is a process of its own with a Tor of its own: with several
    // wallets of the wallet library at work in one process the first run
    // of this ended after twenty-seven minutes with a fault of memory, on
    // 2 December 2026, and a process that ends takes only the candidate it
    // was timing along, and says where it was (`report_faults`).
    let template = root.join("template");
    let (stands, chain_end) = make_template(
        &lib,
        &root.join("tor-template"),
        &template,
        TEMPLATE_BEGINS_BELOW,
    );
    let at_once = std::env::var("VEIL_NODES_AT_ONCE")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(TIMED_AT_ONCE)
        .max(1);
    println!(
        "the wallet each candidate continues stands at block {stands}, {} below the end of \
         the chain; {} candidates are timed {at_once} at a time, each for {:.0?} of blocks \
         and {:.0?} in all at most ({:.0?} since the start)",
        chain_end - stands,
        there.len(),
        TIMED_FOR,
        TIMED_AT_MOST,
        began.elapsed()
    );
    let there_in: Vec<Option<Duration>> = found.iter().map(|m| m.there).collect();
    let results = Mutex::new(Vec::new());
    let timed_from = Instant::now();
    std::thread::scope(|scope| {
        for worker in 0..at_once {
            let share: Vec<usize> = there
                .iter()
                .copied()
                .skip(worker)
                .step_by(at_once)
                .collect();
            let (results, list, root, template, there_in) =
                (&results, &list, &root, &template, &there_in);
            scope.spawn(move || {
                let job = TimingJob {
                    tor: root.join(format!("tor-{worker}")),
                    dir: root.join(format!("worker-{worker}")),
                    template: template.clone(),
                    begins: stands,
                    began,
                };
                for (i, mut measured) in job.time_in_processes(list, share) {
                    measured.there = there_in[i];
                    println!("{}: {}", list[i].0, describe(&measured));
                    results.lock().unwrap().push((i, measured));
                }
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
/// one of the app's own nodes, and was stopped once its first blocks, not
/// its first hashes, were scanned. Returns where it stands and where the
/// chain ended.
fn make_template(lib: &WalletLibrary, tor_root: &Path, dir: &Path, below: u64) -> (u64, u64) {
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
    let begins = height - below;
    core.set_restore_height(begins);
    let scanned = AtomicBool::new(false);
    let outcome = core.sync_with_any_until(
        &order,
        &|| scanned.load(Ordering::SeqCst),
        &mut |progress| {
            if progress.wallet_height > begins {
                scanned.store(true, Ordering::SeqCst);
            }
        },
    );
    match outcome {
        Ok(_) | Err(CoreError::Wallet(veil_wallet::Error::SyncStopped)) => {}
        Err(error) => panic!("the wallet the candidates continue was not made: {error}"),
    }
    let stands = core.sync_progress().wallet_height;
    core.close().unwrap();
    assert!(
        stands > begins && height.saturating_sub(stands) >= below / 4,
        "the wallet the candidates continue stands at {stands}, where it was to stand \
         a little above {begins} and well below {height}"
    );
    (stands, height)
}

/// What a worker of [`candidate_nodes_are_measured`] is given: a Tor's
/// folder, a folder of its own, the wallet every candidate continues and
/// the block it stands at, and when the measurement began.
struct TimingJob {
    tor: PathBuf,
    dir: PathBuf,
    template: PathBuf,
    begins: u64,
    began: Instant,
}

impl TimingJob {
    /// Times the candidates `share` names in processes of their own, one
    /// after the other in each, and a new process where one ends before its
    /// last: the candidate it was timing is then a failure of its own, with
    /// how the process ended.
    fn time_in_processes(
        &self,
        list: &[(OnionNode, bool)],
        share: Vec<usize>,
    ) -> Vec<(usize, Measured)> {
        let mut done = Vec::new();
        let mut left = share;
        while !left.is_empty() {
            let (timed, ended) = self.time_in_one_process(list, &left);
            left.retain(|i| !timed.iter().any(|(timed, _)| timed == i));
            done.extend(timed);
            match ended {
                Some((Some(i), how)) => {
                    left.retain(|&other| other != i);
                    done.push((
                        i,
                        Measured {
                            failure: Some(format!("the measuring process ended: {how}")),
                            ..Measured::default()
                        },
                    ));
                }
                Some((None, how)) => {
                    for i in left.drain(..) {
                        done.push((
                            i,
                            Measured {
                                failure: Some(format!("not timed: the measuring process {how}")),
                                ..Measured::default()
                            },
                        ));
                    }
                }
                None => {}
            }
        }
        done
    }

    /// One process of [`TimingJob::time_in_processes`]: what it timed, and,
    /// where it ended before its last candidate, which one it was timing
    /// and how it ended.
    #[allow(clippy::type_complexity)]
    fn time_in_one_process(
        &self,
        list: &[(OnionNode, bool)],
        candidates: &[usize],
    ) -> (Vec<(usize, Measured)>, Option<(Option<usize>, String)>) {
        use std::io::BufRead;
        let names: Vec<String> = candidates.iter().map(|&i| list[i].0.to_string()).collect();
        let mut child = match std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "candidate_nodes_timing_worker",
                "--include-ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("VEIL_TIMING_CANDIDATES", names.join(","))
            .env("VEIL_TIMING_TOR", &self.tor)
            .env("VEIL_TIMING_DIR", &self.dir)
            .env("VEIL_TIMING_TEMPLATE", &self.template)
            .env("VEIL_TIMING_BEGINS", self.begins.to_string())
            .stdout(std::process::Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => return (Vec::new(), Some((None, format!("did not start: {error}")))),
        };
        let index_of = |name: &str| {
            candidates
                .iter()
                .copied()
                .find(|&i| list[i].0.to_string() == name)
        };
        let since_began = self.began.elapsed();
        let mut timed = Vec::new();
        let mut timing_now = None;
        for line in std::io::BufReader::new(child.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
        {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["timing", name] => timing_now = index_of(name),
                ["timed", name, height, failure, timing] => {
                    let Some(i) = index_of(name) else { continue };
                    timing_now = None;
                    let height = height.split_once(',').and_then(|(height, at)| {
                        Some((
                            height.parse().ok()?,
                            since_began + Duration::from_millis(at.parse().ok()?),
                        ))
                    });
                    timed.push((
                        i,
                        Measured {
                            height,
                            timing: Timing::from_line(timing),
                            failure: (!failure.is_empty()).then(|| failure.to_string()),
                            ..Measured::default()
                        },
                    ));
                }
                _ => {}
            }
        }
        let status = child.wait();
        let finished = timed.len() == candidates.len();
        match status {
            Ok(status) if status.success() && finished => (timed, None),
            Ok(status) => (timed, Some((timing_now, format!("{status}")))),
            Err(error) => (
                timed,
                Some((timing_now, format!("could not be waited for: {error}"))),
            ),
        }
    }
}

/// One worker of [`candidate_nodes_are_measured`], in a process of its
/// own, which that test starts; started any other way it does nothing.
/// For each candidate it is given it says that it is timing it, times it
/// ([`time_candidate`]) and says what was found, one line each.
#[test]
#[ignore = "no check: started by candidate_nodes_are_measured as a process of its own"]
fn candidate_nodes_timing_worker() {
    let Ok(candidates) = std::env::var("VEIL_TIMING_CANDIDATES") else {
        return;
    };
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    report_faults();
    let Some(lib) = library() else { return };
    let path = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let number = |name: &str| -> u64 {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .expect(name)
    };
    let (tor, dir, template) = (
        path("VEIL_TIMING_TOR"),
        path("VEIL_TIMING_DIR"),
        path("VEIL_TIMING_TEMPLATE"),
    );
    let begins = number("VEIL_TIMING_BEGINS");
    // Heights are told by the time since this process began, which the
    // test that started it adds to the time it had been at work by then.
    let began = Instant::now();
    let say = |line: String| {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    };
    // The test harness has written the test's name without ending its
    // line; what this says begins on a line of its own.
    say(String::new());
    for name in candidates.split(',') {
        let node: OnionNode = name.parse().expect("host.onion:port");
        say(format!("timing\t{node}"));
        let measured = time_candidate(&lib, &tor, &template, &dir, &node, began, begins);
        let height = measured.height.map_or("-".to_owned(), |(height, at)| {
            format!("{height},{}", at.as_millis())
        });
        let failure = measured
            .failure
            .unwrap_or_default()
            .replace(['\t', '\n'], " ");
        let timing = measured
            .timing
            .as_ref()
            .map_or("-".to_owned(), Timing::to_line);
        say(format!("timed\t{node}\t{height}\t{failure}\t{timing}"));
    }
}

/// So that a fault of memory, in the wallet library or anywhere else,
/// says where it was before the process ends: the frames, as glibc's
/// `backtrace_symbols_fd` writes them to standard error, with the place in
/// each library, which the library's symbols name. Only with glibc;
/// elsewhere nothing is said.
fn report_faults() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn backtrace(buffer: *mut *mut libc::c_void, size: libc::c_int) -> libc::c_int;
            fn backtrace_symbols_fd(
                buffer: *const *mut libc::c_void,
                size: libc::c_int,
                fd: libc::c_int,
            );
        }
        extern "C" fn report(signal: libc::c_int) {
            let mut frames = [std::ptr::null_mut(); 64];
            let text = b"\nthe measuring process ends with a fault; its frames:\n";
            // SAFETY: only calls that write to a file descriptor or put the
            // default handling back are made here, with a buffer of this
            // frame's own; this runs once, as the process ends.
            unsafe {
                libc::write(2, text.as_ptr().cast(), text.len());
                let count = backtrace(frames.as_mut_ptr(), frames.len() as libc::c_int);
                backtrace_symbols_fd(frames.as_ptr(), count, 2);
                libc::signal(signal, libc::SIG_DFL);
                libc::raise(signal);
            }
        }
        for signal in [
            libc::SIGSEGV,
            libc::SIGBUS,
            libc::SIGABRT,
            libc::SIGILL,
            libc::SIGFPE,
        ] {
            // SAFETY: `report` is a plain function that stays for the life
            // of the process.
            unsafe {
                libc::signal(
                    signal,
                    report as extern "C" fn(libc::c_int) as libc::sighandler_t,
                );
            }
        }
    }
}

/// Times `node` over the blocks after those of the wallet in `template`,
/// which stands at block `begins`, with a copy of that wallet in `dir`,
/// through a Tor that keeps what it learns in `tor_root`: where it says
/// its chain ends (and when, since `began`), how soon its first answer of
/// blocks comes, and how fast the rest does, for [`TIMED_FOR`] after the
/// first blocks and [`TIMED_AT_MOST`] in all.
fn time_candidate(
    lib: &WalletLibrary,
    tor_root: &Path,
    template: &Path,
    dir: &Path,
    node: &OnionNode,
    began: Instant,
    begins: u64,
) -> Measured {
    let mut measured = Measured::default();
    copy_template(template, dir);
    let wallet = match Wallet::open(lib, &dir.join("wallet"), PASSWORD, Network::Mainnet) {
        Ok(wallet) => wallet,
        Err(error) => {
            measured.failure = Some(format!("the copy of the wallet: {error}"));
            return measured;
        }
    };
    let (mut core, flow) = core_on_tor_in(tor_root, wallet, Nodes::single(node.clone()), false);
    let started = Instant::now();
    // When the first blocks were scanned, in milliseconds since `started`;
    // nothing yet while it is zero.
    let blocks_from = std::sync::atomic::AtomicU64::new(0);
    let enough = || {
        let from = blocks_from.load(Ordering::SeqCst);
        (from != 0 && started.elapsed() >= Duration::from_millis(from) + TIMED_FOR)
            || started.elapsed() >= TIMED_AT_MOST
    };
    let mut told = None;
    let (outcome, timing) = Timing::of(&flow, begins, |report| {
        core.continue_sync_told(
            &mut SyncAttempt::through(std::slice::from_ref(node)),
            &enough,
            &mut |progress| told = Some((progress.node_height, began.elapsed())),
            &mut |progress| {
                if progress.wallet_height > begins {
                    let _ = blocks_from.compare_exchange(
                        0,
                        started.elapsed().as_millis().max(1) as u64,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    );
                }
                report(progress);
            },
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
            (None, _) => format!(
                "; no blocks in {:.1} s, {:.1} MB",
                timing.took.as_secs_f64(),
                timing.bytes as f64 / 1e6
            ),
        },
        None => String::new(),
    };
    let failure = match &m.failure {
        Some(failure) => format!("; {failure}"),
        None => String::new(),
    };
    format!("{there}{height}{timed}{failure}")
}
