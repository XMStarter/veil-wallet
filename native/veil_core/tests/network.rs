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
//! One test times each public node over the same stretch of blocks, and
//! the asking of all of them at once: numbers for deciding how a wallet
//! should choose its node, and no judgement of any node.
//!
//! The one test with `through_bridges` in its name does the same with Tor
//! reached through obfs4 bridges, and needs a program for obfs4 installed.
//! It belongs to `../check.sh bridges`, and the `tor` level leaves it out.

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

const BOOTSTRAP_TIMEOUT: Duration = Duration::from_secs(300);
/// How many of the newest blocks the test wallet scans.
const BLOCKS_TO_SCAN: u64 = 10;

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
/// It says what each node answered. It fails when fewer than two answer,
/// since a transaction goes to another node than the one a wallet
/// synchronises with, and when a node that answers is more than a few
/// blocks behind the one that is furthest. A node that does not answer is
/// said and is no failure: public nodes come and go, and the wallet passes
/// over one that is not there.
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
        heights.len() >= 2,
        "fewer than two public nodes answered: a wallet could not send"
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
