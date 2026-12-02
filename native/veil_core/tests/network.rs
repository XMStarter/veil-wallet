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
//! One test scans a thousand blocks with a public node and three others
//! serving blocks besides it, and says how fast that was.
//!
//! One test times each public node over the same stretch of blocks, and
//! the asking of all of them at once: numbers for deciding how a wallet
//! should choose its node, and no judgement of any node.
//!
//! The one test with `through_bridges` in its name does the same with Tor
//! reached through obfs4 bridges, and needs a program for obfs4 installed.
//! It belongs to `../check.sh bridges`, and the `tor` level leaves it out.
//!
//! The one test with `candidate_nodes` in its name is no check: it asks
//! every node of a list of candidates for the public list whether it is
//! there, where its chain ends and how fast it serves blocks, and prints a
//! table for the owner to choose from. It belongs to `../check.sh nodes`,
//! and the `tor` level leaves it out.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use veil_core::{Core, Nodes, OnionNode};
use veil_tor::{Bridges, State, TorConfig, TorService};
use veil_wallet::{Amount, Network, Wallet, WalletLibrary};

/// A block comes about every two minutes.
const BLOCKS_A_DAY: u64 = 720;

/// How far behind the others a node may be, in blocks, before it is said
/// to be on a chain of its own or not keeping up. A block comes every two
/// minutes, and asking the nodes one after the other takes a while.
const BLOCKS_APART: u64 = 10;

/// How many of the newest blocks each node is asked for when it is timed.
/// A node hands out up to a thousand blocks, or twenty thousand
/// transactions, in one answer, so this is one answer or two of the size
/// a wallet gets all day long.
const BLOCKS_TO_TIME: u64 = 600;

/// How many of the newest blocks each candidate is asked for when it is
/// timed: about five megabytes, one answer, so that a list of a hundred
/// candidates is measured within an hour or two.
const BLOCKS_TO_MEASURE: u64 = 100;
/// How many candidates are asked at once whether they are there, and how
/// often those that said nothing are asked again. All of a hundred at once
/// on a Tor that has just started is more than it answers in time.
const ASK_IN_GROUPS_OF: usize = 10;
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
fn core_on_the_main_network(lib: &WalletLibrary, root: &std::path::Path, bridges: Bridges) -> Core {
    let _ = std::fs::remove_dir_all(root);
    std::fs::create_dir_all(root).unwrap();
    let tor = TorService::start(TorConfig {
        state_dir: root.join("tor-state"),
        cache_dir: root.join("tor-cache"),
        bridges,
    })
    .expect("Tor starts");
    let (wallet, _) = Wallet::create(
        lib,
        &root.join("wallet"),
        "not a real wallet",
        Network::Mainnet,
    )
    .unwrap();
    let nodes = candidates();
    assert!(nodes.len() >= 2, "two nodes are needed");
    let core = Core::new(
        tor,
        wallet,
        Nodes::separate(nodes[0].clone(), nodes[1].clone()).unwrap(),
    )
    .unwrap();
    wait_until_ready(&core);
    core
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
    let started = Instant::now();
    let mut last_percent = u8::MAX;
    loop {
        let status = core.tor_status();
        if status.percent != last_percent {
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
    let mut core = core_on_the_main_network(&lib, &root, Bridges::none());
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
        // scanned.
        core.set_restore_height(height.saturating_sub(BLOCKS_TO_SCAN));
        let started = Instant::now();
        match core.sync() {
            Ok(progress) => {
                println!(
                    "synchronised to height {} in {:.0?}",
                    progress.wallet_height,
                    started.elapsed()
                );
                outcome = Some((height, progress));
                break;
            }
            Err(error) => println!(
                "node {node}: synchronising failed: {error} ({:.0?})",
                started.elapsed()
            ),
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
/// answers, the next one kept for sending and the three after that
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
    let mut core = core_on_the_main_network(&lib, &root, Bridges::none());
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

    core.set_restore_height(height.saturating_sub(BLOCKS_WITH_HELPERS));
    let before = core.received_from_nodes();
    let started = Instant::now();
    let progress = core
        .sync_with_any(&order, &mut |_| {})
        .expect("no public node carried the synchronisation over Tor");
    let took = started.elapsed();
    let bytes = core.received_from_nodes() - before;
    let helpers: Vec<String> = core
        .nodes()
        .helpers()
        .iter()
        .take(veil_core::HELPERS_AT_ONCE)
        .map(|node| node.host().chars().take(8).collect())
        .collect();
    println!(
        "{} blocks from {} with helpers {} and the next in their place, in {took:.0?}: \
         {:.1} MB, {:.0} kB/s",
        progress.wallet_height - height.saturating_sub(BLOCKS_WITH_HELPERS),
        core.nodes().sync(),
        helpers.join(", "),
        bytes as f64 / 1e6,
        bytes as f64 / 1e3 / took.as_secs_f64().max(0.001),
    );
    assert_eq!(progress.blocks_left(), 0);
    assert_eq!(core.balance().total, Amount::ZERO);
    assert!(core.history().unwrap().is_empty());

    core.close().unwrap();
    let _ = std::fs::remove_dir_all(root);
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
    let mut core = core_on_the_main_network(&lib, &root, Bridges::none());
    let nodes = candidates();

    let mut heights = Vec::new();
    for (position, node) in nodes.iter().enumerate() {
        let other = nodes[(position + 1) % nodes.len()].clone();
        core.set_nodes(Nodes::separate(node.clone(), other).unwrap())
            .unwrap();
        let asked = Instant::now();
        match core.node_height() {
            Ok(height) => {
                println!(
                    "node {node} is at height {height} ({:.0?})",
                    asked.elapsed()
                );
                heights.push((node.clone(), height));
            }
            Err(error) => println!("node {node}: {error} ({:.0?})", asked.elapsed()),
        }
    }
    println!("{} of {} nodes answered", heights.len(), nodes.len());
    core.close().unwrap();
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

/// How fast each public node serves blocks through Tor, and how long the
/// nodes take to say that they are there when all are asked at once.
///
/// A wallet spends its synchronisation downloading, and which node it
/// downloads from is the one thing about that it can choose. Whether the
/// choice matters is not known: this prints, for each node, the bytes it
/// sent and the time it took for the same number of the newest blocks,
/// each on a Tor of its own with an empty wallet of its own, so no node
/// is helped by what another left behind. It fails only when no node
/// served the blocks; what it is for is the numbers.
#[test]
#[ignore = "needs the Tor network and the public Monero nodes"]
fn how_fast_each_public_node_serves_blocks() {
    veil_test_guard::refuse_in_hosted_ci("connecting to the Tor network");
    let Some(lib) = library() else { return };
    let nodes = candidates();
    let mut served = 0;

    for (position, node) in nodes.iter().enumerate() {
        let root: PathBuf =
            std::env::temp_dir().join(format!("veil-core-speed-{}-{position}", std::process::id()));
        let mut core = core_on_the_main_network(&lib, &root, Bridges::none());

        if position == 0 {
            // All at once, on a Tor that has asked nobody yet: which
            // node the wallet would begin with, and how soon it knows.
            let asked = Instant::now();
            let first = core.first_to_answer(&nodes, &|| false);
            match first {
                Some(first) => println!(
                    "asked all {} nodes at once: begins with {} ({:.1} s)",
                    nodes.len(),
                    nodes[first],
                    asked.elapsed().as_secs_f64()
                ),
                None => println!(
                    "asked all {} nodes at once: none said it was there ({:.1} s)",
                    nodes.len(),
                    asked.elapsed().as_secs_f64()
                ),
            }
        }

        let other = nodes[(position + 1) % nodes.len()].clone();
        core.set_nodes(Nodes::separate(node.clone(), other).unwrap())
            .unwrap();
        let asked = Instant::now();
        match core.node_height() {
            Ok(height) => {
                let answered = asked.elapsed();
                core.set_restore_height(height.saturating_sub(BLOCKS_TO_TIME));
                let before = core.received_from_nodes();
                let began = Instant::now();
                match core.sync() {
                    Ok(_) => {
                        let seconds = began.elapsed().as_secs_f64();
                        let kilobytes = (core.received_from_nodes() - before) as f64 / 1024.0;
                        println!(
                            "node {node}: answered in {:.1} s; {BLOCKS_TO_TIME} blocks, \
                             {kilobytes:.0} kB in {seconds:.1} s, {:.0} kB/s",
                            answered.as_secs_f64(),
                            kilobytes / seconds.max(0.001)
                        );
                        served += 1;
                    }
                    Err(error) => println!(
                        "node {node}: answered in {:.1} s; synchronising failed after \
                         {:.1} s with {:.0} kB: {error}",
                        answered.as_secs_f64(),
                        began.elapsed().as_secs_f64(),
                        (core.received_from_nodes() - before) as f64 / 1024.0
                    ),
                }
            }
            Err(error) => println!("node {node}: {error} ({:.0?})", asked.elapsed()),
        }
        core.close().unwrap();
        let _ = std::fs::remove_dir_all(root);
    }

    println!(
        "{served} of {} nodes served {BLOCKS_TO_TIME} blocks",
        nodes.len()
    );
    assert_ne!(served, 0, "no public node served blocks through Tor");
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
/// again is ready in seconds.
fn core_on_shared_tor(
    lib: &WalletLibrary,
    tor_root: &std::path::Path,
    wallet_dir: &std::path::Path,
    nodes: Nodes,
) -> Core {
    let _ = std::fs::remove_dir_all(wallet_dir);
    std::fs::create_dir_all(wallet_dir).unwrap();
    let tor = TorService::start(TorConfig {
        state_dir: tor_root.join("tor-state"),
        cache_dir: tor_root.join("tor-cache"),
        bridges: Bridges::none(),
    })
    .expect("Tor starts");
    let (wallet, _) = Wallet::create(
        lib,
        &wallet_dir.join("wallet"),
        "not a real wallet",
        Network::Mainnet,
    )
    .unwrap();
    let core = Core::new(tor, wallet, nodes).unwrap();
    wait_until_ready(&core);
    core
}

/// The two nodes a wallet is pointed at when it is to talk to `node`: it,
/// and any other candidate on another onion service, which this never
/// sends anything to.
fn pointed_at(node: &OnionNode, list: &[(OnionNode, bool)]) -> Nodes {
    let other = list
        .iter()
        .map(|(other, _)| other)
        .find(|other| other.host() != node.host())
        .expect("two onion services among the candidates");
    Nodes::separate(node.clone(), other.clone()).unwrap()
}

/// What was found about one candidate.
#[derive(Default)]
struct Measured {
    /// How long it took to take a connection, if it did.
    there: Option<Duration>,
    /// Where it said its chain ends, and when that was asked.
    height: Option<(u64, Duration)>,
    /// Blocks above or below the others asked about the same time.
    apart: Option<i64>,
    /// Kilobytes a second over [`BLOCKS_TO_MEASURE`] blocks, scanning
    /// included, as a wallet gets them.
    speed: Option<f64>,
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

    // Where each that is there says its chain ends, asked by a wallet as a
    // wallet asks, one after the other.
    let there: Vec<usize> = (0..list.len())
        .filter(|&i| found[i].there.is_some())
        .collect();
    if !there.is_empty() {
        let mut core = core_on_shared_tor(
            &lib,
            &root,
            &root.join("heights"),
            pointed_at(&list[there[0]].0, &list),
        );
        for &i in &there {
            if let Err(error) = core.set_nodes(pointed_at(&list[i].0, &list)) {
                found[i].failure = Some(format!("height: {error}"));
                continue;
            }
            match core.node_height() {
                Ok(height) => found[i].height = Some((height, began.elapsed())),
                Err(error) => found[i].failure = Some(format!("height: {error}")),
            }
        }
        drop(core.close());
    }
    // Each held against the middle of those asked about the same time: a
    // node far above them shows a chain of its own, one far below is
    // behind or still synchronising.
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
    println!(
        "asked where their chain ends: {} answered ({:.0?} since the start)",
        found.iter().filter(|m| m.height.is_some()).count(),
        began.elapsed()
    );

    // How fast each that agrees serves the newest blocks, each to a new
    // wallet of its own on the Tor that has been at work all along.
    for i in 0..list.len() {
        if found[i]
            .apart
            .is_none_or(|apart| apart.unsigned_abs() > BLOCKS_APART)
        {
            continue;
        }
        let node = &list[i].0;
        let mut core = core_on_shared_tor(
            &lib,
            &root,
            &root.join(format!("speed-{i}")),
            pointed_at(node, &list),
        );
        match core.node_height() {
            Ok(height) => {
                core.set_restore_height(height.saturating_sub(BLOCKS_TO_MEASURE));
                let before = core.received_from_nodes();
                let timed = Instant::now();
                match core.sync() {
                    Ok(_) => {
                        let kilobytes = (core.received_from_nodes() - before) as f64 / 1024.0;
                        found[i].speed = Some(kilobytes / timed.elapsed().as_secs_f64().max(0.001));
                    }
                    Err(error) => {
                        found[i].failure =
                            Some(format!("blocks: {error} after {:.0?}", timed.elapsed()))
                    }
                }
            }
            Err(error) => found[i].failure = Some(format!("height, asked again: {error}")),
        }
        println!("{node}: {}", describe(&found[i]));
        drop(core.close());
        let _ = std::fs::remove_dir_all(root.join(format!("speed-{i}")));
    }

    // The table, fastest first, then those that got less far.
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |m: &Measured| {
            (
                m.speed.is_none(),
                m.apart.is_none(),
                m.there.is_none(),
                -(m.speed.unwrap_or(0.0) as i64),
            )
        };
        key(&found[a]).cmp(&key(&found[b]))
    });
    println!();
    println!(
        "candidates measured in {:.0?}, fastest first ('app' = on the app's list now):",
        began.elapsed()
    );
    for i in order {
        println!(
            "{:<3} {} {}: {}",
            i + 1,
            if list[i].1 { "app" } else { "   " },
            list[i].0,
            describe(&found[i])
        );
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        found.iter().any(|m| m.there.is_some()),
        "no candidate took a connection: is Tor reaching its network?"
    );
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
        _ => String::new(),
    };
    let speed = match m.speed {
        Some(speed) => format!("; {speed:.0} kB/s"),
        None => String::new(),
    };
    let failure = match &m.failure {
        Some(failure) => format!("; {failure}"),
        None => String::new(),
    };
    format!("{there}{height}{speed}{failure}")
}
