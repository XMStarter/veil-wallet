//! The core of Veil: a Monero wallet joined to the embedded Tor client.
//!
//! [`veil_wallet`] knows how to run a wallet against a node behind a SOCKS
//! proxy, and [`veil_tor`] provides such proxies that lead only into Tor.
//! This crate puts the two together and is the only way the rest of the app
//! reaches a wallet, so the rules below cannot be bypassed from outside:
//!
//! * **Tor or nothing.** A [`Core`] is built from a running [`TorService`].
//!   Its wallet is pointed at that service's loopback listeners and at no
//!   other address. While Tor is not ready, every call that needs a node
//!   fails with [`CoreError::TorNotReady`] before the wallet is asked to do
//!   anything. If Tor loses its network later, calls fail with
//!   [`CoreError::TorLost`] and go on being tried through Tor. There is no
//!   direct connection to fall back to.
//! * **Onion nodes only.** A node is an [`OnionNode`]. Nothing else can be
//!   named.
//! * **Sync and spend apart.** The wallet synchronises through one listener
//!   and sends transactions through the other, which uses a new Tor circuit
//!   for every connection, and by default through a different node
//!   ([`Nodes::separate`]).
//! * **Helpers are held to the sync node.** While a synchronisation has a
//!   long way to go, other nodes serve blocks at the same time as the sync
//!   node ([`HELPERS_AT_ONCE`]), through the same listener, and every block
//!   they send has to be the sync node's.

pub mod ffi;
mod node;
mod prices;
mod public_nodes;
mod session;
pub mod transports;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use veil_tor::{Purpose, State, Status, TorService, Transport};
use veil_wallet::{
    Balance, Node, PendingSend, ReceiveAddress, SeedPhrase, SendAmount, SyncProgress, Transfer,
    Wallet,
};

pub use node::{Nodes, OnionNode};
pub use prices::{price_in, price_written};
pub use public_nodes::{candidates, public_nodes, stagenet_candidates};
pub use session::{
    Phase, Problem, ProblemKind, SendState, Session, SessionConfig, SessionState, SyncState,
    WalletSource,
};

/// Why a call on the core failed.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// Tor is still connecting. Nothing was sent anywhere.
    #[error("Tor is not ready yet ({percent}%)")]
    TorNotReady {
        /// Bootstrap progress, 0 to 100.
        percent: u8,
        /// Why Tor is stuck, when known. Usually the network blocks Tor.
        message: Option<String>,
    },

    /// Tor could not start. Nothing was sent anywhere.
    #[error("Tor could not start: {}", message.as_deref().unwrap_or("no reason given"))]
    TorFailed { message: Option<String> },

    /// Tor was ready and cannot reach its own network now, which is what
    /// a device without a network looks like. No node is to blame. Tor
    /// goes on trying with every call, and the first that gets through
    /// ends this.
    #[error("Tor cannot reach its network: {}", message.as_deref().unwrap_or("no reason given"))]
    TorLost { message: Option<String> },

    /// Not `host.onion:port`.
    #[error("a node is written as host.onion:port")]
    InvalidNode,

    /// The sync node and the broadcast node are the same onion service.
    #[error("the node for sending must differ from the node for synchronising")]
    SameNode,

    /// None of the nodes that were tried could be used.
    #[error("none of the {tried} nodes answered; the last one: {last}")]
    NoNodeAnswered {
        tried: usize,
        /// What the last node tried failed with.
        last: veil_wallet::Error,
    },

    /// The wallet reported an error.
    #[error(transparent)]
    Wallet(#[from] veil_wallet::Error),
}

/// An open wallet and the Tor client that carries all of its traffic.
///
/// Like the wallet inside it, a `Core` is not thread-safe: give it to one
/// thread and talk to that thread. Calls that contact a node block until the
/// node has answered.
pub struct Core {
    // Declared before `transport` so that the wallet is closed first.
    wallet: Wallet,
    transport: Box<dyn Transport>,
    nodes: Nodes,
    /// See [`SILENT_FOR`]; tests wait less.
    silent_for: Duration,
    /// See [`HELPERS_AT_ONCE`].
    helpers_at_once: usize,
}

/// How long a node may say nothing in the middle of a synchronisation,
/// while the wallet scans nothing either, before its connection is closed
/// and the next node takes over. The wallet library would wait three and
/// a half minutes. It gives a node twenty seconds to take a connection,
/// so this has to be longer than that; and a node that sends slowly is
/// not silent, however slowly.
pub const SILENT_FOR: Duration = Duration::from_secs(40);

/// How often the watch for a silent node looks.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// How long a synchronisation that was stopped may wait to be continued
/// with the wallet library left as it is: on the connection it has, with
/// what it remembers of its node. The library remembers a node's height
/// for half a minute, and a connection nobody uses for longer may have
/// been closed at the other end; after this the wallet is pointed at the
/// node anew, as at the start of a synchronisation.
const STAYS_POINTED: Duration = Duration::from_secs(30);

/// How long a node earlier in the list is waited for once a later one has
/// said that it is there ([`Core::first_to_answer`]). The order of the
/// list is a preference, and the node at its head is the one the wallet
/// synchronised with last: it is worth two seconds, not twenty.
const WAIT_FOR_AN_EARLIER_NODE: Duration = Duration::from_secs(2);

/// How long the nodes of one group are given to say that they are there,
/// all told.
const ANSWERS_WITHIN: Duration = Duration::from_secs(25);

/// How many nodes are asked at once whether they are there
/// ([`Core::first_to_answer`]). Every node asked learns that a wallet is
/// being opened, so the public list is not asked whole: the first group
/// of its order, which is new and random each session, and the next group
/// only if nobody in that one answered. Six, so that a group in which no
/// node answers is rare where most public nodes do.
pub const ASK_AT_ONCE: usize = 6;

/// How many other nodes serve blocks at the same time as the sync node
/// while a synchronisation has a long way to go, by the owner's decisions
/// of 2 December 2026: three at first, seven the same day, and twelve
/// after that (`docs/concept.md`, "Decided after the first release").
/// Each of them learns what the sync node learns from a synchronisation:
/// that somebody synchronises, from about where. See
/// [`veil_wallet::Wallet::set_helpers`] for what is checked of them.
pub const HELPERS_AT_ONCE: usize = 12;

/// With bridges every connection goes through the one bridge Tor uses,
/// whose own speed is the limit: one helper is as much as is worth asking.
pub const HELPERS_AT_ONCE_WITH_BRIDGES: usize = 1;

/// How many helpers may take the place of ones that were slow, silent or
/// wrong in one synchronisation with one sync node. No node beyond them is
/// asked, so that a bad network does not show the synchronisation to the
/// whole list.
pub const HELPER_REPLACEMENTS: usize = 6;

/// The helpers named to the wallet: those that work and those that may
/// take their place.
pub const HELPERS_LISTED: usize = HELPERS_AT_ONCE + HELPER_REPLACEMENTS;

/// How many blocks a synchronisation has to have to go before the wallet
/// library shares them with helpers, by its own reckoning with the twelve
/// helpers and the sync node: a first answer of its smallest chunk, twenty
/// blocks, three more such chunks, and the twenty at the top it leaves to
/// the sync node (patch `monero/0007`, `helper_chunk_blocks`). From there
/// on the helpers that will be asked are asked whether they are there as
/// soon as the sync node has said where its chain ends, so that Tor has
/// found its way to each when the library connects a moment later; Tor
/// keeps such a way for ten minutes after its last use. Below it nobody
/// is asked: those helpers would not be either.
const HELPERS_FROM_BLOCKS: u64 = 100;

/// One synchronisation through a list of nodes, which can be stopped on the
/// way and continued: see [`Core::continue_sync`].
#[derive(Debug)]
pub struct SyncAttempt {
    candidates: Vec<OnionNode>,
    /// The candidate to synchronise through next. Those before it failed.
    position: usize,
    /// What the last candidate that failed, failed with.
    last: veil_wallet::Error,
    /// When the attempt was last stopped on the way, with the wallet
    /// pointed at the candidate at `position`; `None` before the first
    /// node was asked and after a candidate has failed.
    left: Option<Instant>,
}

impl SyncAttempt {
    /// An attempt that tries `candidates` in order, as
    /// [`Core::sync_with_any`] does.
    pub fn through(candidates: &[OnionNode]) -> SyncAttempt {
        SyncAttempt {
            candidates: candidates.to_vec(),
            position: 0,
            last: veil_wallet::Error::NodeUnreachable,
            left: None,
        }
    }
}

impl Core {
    /// Joins `wallet` to `tor`. Contacts nothing.
    ///
    /// `tor` may still be bootstrapping; calls that need a node fail with
    /// [`CoreError::TorNotReady`] until it is ready.
    pub fn new(tor: TorService, wallet: Wallet, nodes: Nodes) -> Result<Core, CoreError> {
        Core::with_transport(Box::new(tor), wallet, nodes)
    }

    fn with_transport(
        transport: Box<dyn Transport>,
        wallet: Wallet,
        nodes: Nodes,
    ) -> Result<Core, CoreError> {
        let mut core = Core {
            wallet,
            transport,
            nodes,
            silent_for: SILENT_FOR,
            helpers_at_once: HELPERS_AT_ONCE,
        };
        core.point_wallet_at_nodes()?;
        Ok(core)
    }

    /// Tells the wallet which node to reach through which listener.
    fn point_wallet_at_nodes(&mut self) -> Result<(), CoreError> {
        let sync = self.node_behind(Purpose::Sync);
        let broadcast = self.node_behind(Purpose::Broadcast);
        self.wallet.connect(&sync)?;
        self.wallet.set_broadcast_node(Some(broadcast))?;
        self.point_wallet_at_helpers()
    }

    /// Tells the wallet which nodes may serve blocks besides the sync node,
    /// behind the same listener.
    fn point_wallet_at_helpers(&mut self) -> Result<(), CoreError> {
        let socks_port = self.transport.socks_port(Purpose::Sync);
        let helpers: Vec<Node> = self
            .nodes
            .helpers()
            .iter()
            .map(|helper| Node::Onion {
                host: helper.host().to_owned(),
                port: helper.port(),
                socks_port,
            })
            .collect();
        self.wallet
            .set_helpers(&helpers, self.helpers_at_once, self.silent_for)?;
        Ok(())
    }

    fn node_behind(&self, purpose: Purpose) -> Node {
        let node = match purpose {
            Purpose::Sync => self.nodes.sync(),
            Purpose::Broadcast => self.nodes.broadcast(),
        };
        Node::Onion {
            host: node.host().to_owned(),
            port: node.port(),
            socks_port: self.transport.socks_port(purpose),
        }
    }

    /// Fails unless Tor may be asked for a connection right now.
    fn require_tor(&self) -> Result<(), CoreError> {
        require_tor(self.transport.as_ref())
    }

    /// State of the Tor client, for display.
    pub fn tor_status(&self) -> Status {
        self.transport.status()
    }

    /// A way to ask what XMR costs, for the thread that keeps a price.
    pub(crate) fn price_asker(&self) -> veil_tor::PriceAsker {
        self.transport.price_asker()
    }

    /// What kind of failure Tor's last connection ended in, if it failed,
    /// in the Tor client's own words. For finding out why no node could
    /// be reached; it names no relay and no node.
    pub fn tor_last_failure(&self) -> Option<String> {
        self.transport.last_failure()
    }

    pub fn nodes(&self) -> &Nodes {
        &self.nodes
    }

    /// Switches to other nodes, for example after one stopped answering.
    /// Contacts nothing.
    pub fn set_nodes(&mut self, nodes: Nodes) -> Result<(), CoreError> {
        self.nodes = nodes;
        self.point_wallet_at_nodes()
    }

    /// The nodes to use when the candidate at `position` synchronises: the
    /// candidate after it, wrapping around, broadcasts. With no second onion
    /// service among the candidates that one node does both. The
    /// candidates after those, in the same order, are the helpers
    /// ([`Nodes::with_helpers`]).
    fn nodes_from(candidates: &[OnionNode], position: usize) -> Result<Nodes, CoreError> {
        let sync = &candidates[position];
        let after = || {
            candidates
                .iter()
                .cycle()
                .skip(position + 1)
                .take(candidates.len() - 1)
        };
        let broadcast = after().find(|other| other.host() != sync.host());
        let nodes = match broadcast {
            Some(broadcast) => Nodes::separate(sync.clone(), broadcast.clone())?,
            None => Nodes::single(sync.clone()),
        };
        Ok(nodes.with_helpers(after().cloned()))
    }

    /// Goes through `candidates` in order and settles on the first node
    /// that answers and has the whole chain. Returns that node's height.
    ///
    /// The candidate after it, wrapping around, becomes the broadcast node;
    /// it is not contacted now. With a single candidate that node does both.
    /// The caller decides the order, which is how a node gets picked at
    /// random.
    pub fn settle_on_nodes(&mut self, candidates: &[OnionNode]) -> Result<u64, CoreError> {
        let mut last = veil_wallet::Error::NodeUnreachable;
        for position in 0..candidates.len() {
            self.require_tor()?;
            self.set_nodes(Self::nodes_from(candidates, position)?)?;
            match self.wallet.node_height() {
                Ok(height) => return Ok(height),
                Err(error) if is_the_nodes_fault(&error) => last = error,
                Err(other) => return Err(other.into()),
            }
        }
        Err(no_node_answered(
            self.transport.as_ref(),
            candidates.len(),
            last,
        ))
    }

    /// Asks the sync node for the height of its chain. Scans nothing.
    pub fn node_height(&mut self) -> Result<u64, CoreError> {
        self.require_tor()?;
        let transport = self.transport.as_ref();
        self.wallet
            .node_height()
            .map_err(|error| node_failure(transport, error))
    }

    /// Downloads and scans new blocks until the wallet has caught up with
    /// the sync node.
    ///
    /// If the connection is lost on the way, this fails with the wallet's
    /// [`NodeUnreachable`](veil_wallet::Error::NodeUnreachable), or with
    /// [`CoreError::TorLost`] when it was Tor that lost its network. What
    /// was scanned until then is kept, and the next synchronisation
    /// continues from there.
    pub fn sync(&mut self) -> Result<SyncProgress, CoreError> {
        self.sync_with_progress(&mut |_| {})
    }

    /// Like [`Core::sync`], and calls `report` about once a second with how
    /// far scanning has come. `report` runs on another thread.
    pub fn sync_with_progress(
        &mut self,
        report: &mut (dyn FnMut(SyncProgress) + Send),
    ) -> Result<SyncProgress, CoreError> {
        self.require_tor()?;
        let transport = self.transport.as_ref();
        self.wallet
            .refresh_with_progress(report)
            .map_err(|error| node_failure(transport, error))
    }

    /// Synchronises through the first of `candidates` that carries the
    /// synchronisation to its end, with progress reports as in
    /// [`Core::sync_with_progress`].
    ///
    /// A node that cannot be reached, is not usable, or stops answering part
    /// way is left for the next candidate, which continues where the scan
    /// stopped. Nodes are chosen as in [`Core::settle_on_nodes`], and the
    /// core stays on the node that finished.
    ///
    /// If Tor loses its network on the way, the candidates that are left
    /// are asked all the same: only a connection that gets through shows
    /// that the network is back, and each of them is such a try. If none
    /// does, the outcome is [`CoreError::TorLost`], not a complaint about
    /// the nodes.
    pub fn sync_with_any(
        &mut self,
        candidates: &[OnionNode],
        report: &mut (dyn FnMut(SyncProgress) + Send),
    ) -> Result<SyncProgress, CoreError> {
        self.sync_with_any_until(candidates, &|| false, report)
    }

    /// Like [`Core::sync_with_any`], and gives up as soon as `stop` says
    /// so, with the wallet's
    /// [`SyncStopped`](veil_wallet::Error::SyncStopped). See
    /// [`Core::continue_sync`], which this is one call of.
    pub fn sync_with_any_until(
        &mut self,
        candidates: &[OnionNode],
        stop: &(dyn Fn() -> bool + Sync),
        report: &mut (dyn FnMut(SyncProgress) + Send),
    ) -> Result<SyncProgress, CoreError> {
        self.continue_sync(&mut SyncAttempt::through(candidates), stop, report)
    }

    /// Goes on with `attempt` until the wallet is level with a node, every
    /// candidate left has failed, or `stop` says to stop.
    ///
    /// `stop` is asked often, on another thread. When it says yes, this
    /// ends with the wallet's
    /// [`SyncStopped`](veil_wallet::Error::SyncStopped) and tries no
    /// further node; see [`Wallet::refresh_until`] for how soon. Everything
    /// scanned so far is kept in the open wallet, and [`Core::save`] writes
    /// it to disk. Calling this again with the same `attempt` continues
    /// through the node it was stopped at: candidates that have failed are
    /// not gone back to, so an attempt that is stopped again and again
    /// still comes to an end.
    pub fn continue_sync(
        &mut self,
        attempt: &mut SyncAttempt,
        stop: &(dyn Fn() -> bool + Sync),
        report: &mut (dyn FnMut(SyncProgress) + Send),
    ) -> Result<SyncProgress, CoreError> {
        self.continue_sync_told(attempt, stop, &mut |_| {}, report)
    }

    /// Like [`Core::continue_sync`], and calls `answered` each time a node
    /// has said where its chain ends, before any block is asked of it,
    /// with where the wallet stands; see [`Wallet::refresh_told`].
    pub fn continue_sync_told(
        &mut self,
        attempt: &mut SyncAttempt,
        stop: &(dyn Fn() -> bool + Sync),
        answered: &mut dyn FnMut(SyncProgress),
        report: &mut (dyn FnMut(SyncProgress) + Send),
    ) -> Result<SyncProgress, CoreError> {
        while attempt.position < attempt.candidates.len() {
            self.require_tor()?;
            let nodes = Self::nodes_from(&attempt.candidates, attempt.position)?;
            // An attempt that was stopped a moment ago goes on where it
            // was: pointing the wallet at its node again would close the
            // connection it has and ask the node everything a
            // synchronisation begins with once more, which over Tor is
            // many seconds each time, and a long scan is stopped every
            // few minutes to be saved.
            let goes_on = attempt
                .left
                .take()
                .is_some_and(|left| left.elapsed() < STAYS_POINTED)
                && self.nodes == nodes;
            if !goes_on {
                self.set_nodes(nodes)?;
            }
            match self.refresh_watched(stop, answered, report) {
                Ok(progress) => return Ok(progress),
                Err(error) if is_the_nodes_fault(&error) => {
                    attempt.last = error;
                    attempt.position += 1;
                }
                Err(veil_wallet::Error::SyncStopped) => {
                    attempt.left = Some(Instant::now());
                    return Err(veil_wallet::Error::SyncStopped.into());
                }
                Err(other) => return Err(other.into()),
            }
        }
        Err(no_node_answered(
            self.transport.as_ref(),
            attempt.candidates.len(),
            std::mem::replace(&mut attempt.last, veil_wallet::Error::NodeUnreachable),
        ))
    }

    /// [`Wallet::refresh_told`], with a watch for a node that has stopped
    /// talking: when nothing has come back from any node for
    /// [`SILENT_FOR`] and the wallet has scanned nothing in that time
    /// either, the sync listener's connections are closed. The library,
    /// which would have waited minutes for the rest of an answer, fails
    /// at once with the node being unreachable, and the caller goes on to
    /// the next node.
    ///
    /// A wallet that is busy scanning a batch it has already downloaded
    /// is not waiting for anybody: the block it stands at moves, and the
    /// watch counts that like an answer.
    fn refresh_watched(
        &mut self,
        stop: &(dyn Fn() -> bool + Sync),
        answered: &mut dyn FnMut(SyncProgress),
        report: &mut (dyn FnMut(SyncProgress) + Send),
    ) -> Result<SyncProgress, veil_wallet::Error> {
        let flow = self.transport.sync_flow();
        let silent_for = self.silent_for;
        let began = Instant::now();
        let transport = self.transport.as_ref();
        let to_warm: Vec<(String, u16)> = self
            .nodes
            .helpers()
            .iter()
            .take(self.helpers_at_once)
            .map(|helper| (helper.host().to_owned(), helper.port()))
            .collect();
        let mut answered = |progress: SyncProgress| {
            if !to_warm.is_empty() && progress.blocks_left() >= HELPERS_FROM_BLOCKS {
                // Nobody waits for the answers: the asking is what counts.
                drop(transport.ask_whether_there(to_warm.clone()));
            }
            answered(progress);
        };
        let done = AtomicBool::new(false);
        // The block the wallet stood at when it last moved, and when that
        // was, in milliseconds since `began`.
        let stands_at = AtomicU64::new(0);
        let moved_at = AtomicU64::new(0);
        let wallet = &mut self.wallet;
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut heard = flow.received();
                let mut heard_at = Instant::now();
                while !done.load(Ordering::SeqCst) {
                    std::thread::sleep(LOOK_EVERY);
                    let now = flow.received();
                    if now != heard {
                        heard = now;
                        heard_at = Instant::now();
                    }
                    let moved = began + Duration::from_millis(moved_at.load(Ordering::SeqCst));
                    if heard_at.max(moved).elapsed() >= silent_for {
                        flow.hang_up();
                        // The next node gets as long as this one had.
                        heard_at = Instant::now();
                    }
                }
            });
            let refreshed = wallet.refresh_told(stop, &mut answered, &mut |progress| {
                if stands_at.swap(progress.wallet_height, Ordering::SeqCst)
                    != progress.wallet_height
                {
                    moved_at.store(began.elapsed().as_millis() as u64, Ordering::SeqCst);
                }
                report(progress);
            });
            done.store(true, Ordering::SeqCst);
            refreshed
        })
    }

    /// How long a node may say nothing before it is left; see
    /// [`SILENT_FOR`], which is what a core starts with.
    pub fn leave_a_node_silent_for(&mut self, silent_for: Duration) {
        self.silent_for = silent_for;
        // Cannot fail: the helpers were taken by the wallet before, behind
        // the same listener, and only the time changes.
        let _ = self.point_wallet_at_helpers();
    }

    /// How many helpers serve blocks at a time; see [`HELPERS_AT_ONCE`],
    /// which is what a core starts with, and
    /// [`HELPERS_AT_ONCE_WITH_BRIDGES`]. Zero synchronises with the sync
    /// node alone.
    pub fn ask_helpers_at_once(&mut self, at_once: usize) {
        self.helpers_at_once = at_once;
        // Cannot fail, as above.
        let _ = self.point_wallet_at_helpers();
    }

    /// How many bytes nodes have sent back to the wallet through Tor
    /// since Tor was started: for telling how fast a node serves.
    pub fn received_from_nodes(&self) -> u64 {
        self.transport.sync_flow().received()
    }

    /// Asks `candidates` whether they are there, [`ASK_AT_ONCE`] at a
    /// time in the order of the list, and returns the position of the one
    /// to synchronise with first: the earliest in the list among those of
    /// the first group in which any said yes. The next group is asked only
    /// when nobody of the one before said yes. `None` if none did, if there
    /// are fewer than two to choose between, if Tor may not be asked now,
    /// or if `stop` said to stop.
    ///
    /// A connection is opened to each through Tor and closed again;
    /// nothing is sent, so a node learns no more than that somebody
    /// looked. What it saves: the wallet library gives a node twenty
    /// seconds to take a connection, and asked one after the other, each
    /// node that is down costs those twenty seconds before the next is
    /// tried.
    ///
    /// The first in the list is the node the wallet prefers, so when it
    /// says yes nothing else is waited for. When a later node of the same
    /// group says yes first, those before it get
    /// [`WAIT_FOR_AN_EARLIER_NODE`] more to say so too.
    pub fn first_to_answer(
        &self,
        candidates: &[OnionNode],
        stop: &dyn Fn() -> bool,
    ) -> Option<usize> {
        if candidates.len() < 2 || self.require_tor().is_err() {
            return None;
        }
        for (number, group) in candidates.chunks(ASK_AT_ONCE).enumerate() {
            if let Some(position) = self.first_of_group_to_answer(group, stop) {
                return Some(number * ASK_AT_ONCE + position);
            }
            if stop() {
                return None;
            }
        }
        None
    }

    /// [`Core::first_to_answer`] for one group, all of it asked at once.
    fn first_of_group_to_answer(
        &self,
        group: &[OnionNode],
        stop: &dyn Fn() -> bool,
    ) -> Option<usize> {
        let answers = self.transport.ask_whether_there(
            group
                .iter()
                .map(|node| (node.host().to_owned(), node.port()))
                .collect(),
        );
        let asked = Instant::now();
        let mut there: Vec<Option<bool>> = vec![None; group.len()];
        let mut first_yes: Option<Instant> = None;
        loop {
            let waited = first_yes.is_some_and(|at| at.elapsed() >= WAIT_FOR_AN_EARLIER_NODE);
            match begin_with(&there, waited) {
                Begin::With(position) => return Some(position),
                Begin::WithNone => return None,
                Begin::NotKnownYet => {}
            }
            if stop() {
                return None;
            }
            // Whoever has said yes by now is taken; nobody else is
            // waited for any longer.
            let out_of_time = asked.elapsed() >= ANSWERS_WITHIN;
            match answers.recv_timeout(LOOK_EVERY) {
                Ok((position, yes)) => {
                    if let Some(answer) = there.get_mut(position) {
                        *answer = Some(yes);
                    }
                    if yes {
                        first_yes.get_or_insert_with(Instant::now);
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !out_of_time => {}
                // Out of time, or nobody is left to answer because Tor
                // was stopped.
                Err(_) => return there.iter().position(|answer| *answer == Some(true)),
            }
        }
    }

    /// How far the last synchronisation got. Contacts nothing.
    pub fn sync_progress(&self) -> SyncProgress {
        self.wallet.sync_progress()
    }

    /// Funds as of the last synchronisation.
    pub fn balance(&self) -> Balance {
        self.wallet.balance()
    }

    /// The address to show on the Receive screen. See
    /// [`Wallet::receive_address`].
    pub fn receive_address(&mut self) -> Result<ReceiveAddress, CoreError> {
        Ok(self.wallet.receive_address()?)
    }

    /// Issues an additional address although the current one is unused. See
    /// [`Wallet::new_receive_address`].
    pub fn new_receive_address(&mut self) -> Result<ReceiveAddress, CoreError> {
        Ok(self.wallet.new_receive_address()?)
    }

    /// The wallet's transfers as of the last synchronisation, oldest first.
    pub fn history(&mut self) -> Result<Vec<Transfer>, CoreError> {
        Ok(self.wallet.history()?)
    }

    pub fn is_valid_address(&self, address: &str) -> bool {
        self.wallet.is_valid_address(address)
    }

    /// Builds and signs a transaction without sending it, so the user can
    /// review the fee first. Asks the sync node for what a transaction needs.
    ///
    /// [`PendingSend::commit`] then hands the transaction to the broadcast
    /// node through the broadcast listener, and
    /// [`PendingSend::commit_through`] to the first node of
    /// [`Core::broadcast_route`] that answers. If Tor has stopped or lost
    /// its network in the meantime, that listener refuses the connection
    /// and the commit fails; nothing leaves any other way.
    pub fn prepare_send(
        &mut self,
        to: &str,
        amount: SendAmount,
    ) -> Result<PendingSend<'_>, CoreError> {
        self.require_tor()?;
        let transport = self.transport.as_ref();
        self.wallet
            .prepare_send(to, amount)
            .map_err(|error| node_failure(transport, error))
    }

    /// The nodes a transaction may be handed to, in the order to try
    /// them, each behind the broadcast listener: for
    /// [`PendingSend::commit_through`], which hands the transaction to
    /// the first that answers.
    ///
    /// `preferred` comes first, if there is one: the node the last send
    /// of the session went through. Then the broadcast node in place,
    /// then every other candidate that is another service than the sync
    /// node and the helpers, then the helpers. The sync node itself comes
    /// last: if nothing else answers, the transaction goes through it, on
    /// a circuit of its own, rather than not at all. A node synchronised
    /// with can tell that somebody spends, which is what the separate node
    /// is there to prevent, and a helper has served the same
    /// synchronisation; but a payment that cannot be sent is the worse
    /// failure.
    pub fn broadcast_route(
        &self,
        candidates: &[OnionNode],
        preferred: Option<&OnionNode>,
    ) -> Vec<(OnionNode, Node)> {
        let sync = self.nodes.sync();
        let helpers = self.nodes.helpers();
        let is_helper =
            |node: &OnionNode| helpers.iter().any(|helper| helper.host() == node.host());
        let mut route: Vec<OnionNode> = Vec::new();
        let others = preferred
            .into_iter()
            .chain(std::iter::once(self.nodes.broadcast()))
            .chain(candidates.iter().filter(|node| !is_helper(node)))
            .chain(helpers)
            .filter(|node| node.host() != sync.host());
        for node in others.chain(std::iter::once(sync)) {
            if !route.contains(node) {
                route.push(node.clone());
            }
        }
        let socks_port = self.transport.socks_port(Purpose::Broadcast);
        route
            .into_iter()
            .map(|node| {
                let behind = Node::Onion {
                    host: node.host().to_owned(),
                    port: node.port(),
                    socks_port,
                };
                (node, behind)
            })
            .collect()
    }

    /// Which node of [`Core::broadcast_route`] a transaction would be
    /// handed to right now: the first that answers through the broadcast
    /// listener. `None` if none does. Sends nothing.
    pub fn broadcast_node_that_answers(
        &mut self,
        candidates: &[OnionNode],
    ) -> Result<Option<OnionNode>, CoreError> {
        self.require_tor()?;
        let (names, nodes): (Vec<OnionNode>, Vec<Node>) =
            self.broadcast_route(candidates, None).into_iter().unzip();
        let found = self.wallet.first_that_answers(&nodes)?;
        Ok(found.map(|position| names[position].clone()))
    }

    /// What a failed [`PendingSend::commit_through`] is to be reported as.
    ///
    /// If no node took the transaction and Tor says that it has lost its
    /// network, that is the reason, and the nodes are not to blame. An
    /// outcome that is unknown stays unknown whatever Tor says: the
    /// transaction may have gone out before the network did.
    pub fn commit_failure(&self, error: veil_wallet::Error) -> CoreError {
        if matches!(
            error,
            veil_wallet::Error::NoNodeToSendThrough { .. } | veil_wallet::Error::NodeUnreachable
        ) {
            if let Some(tor) = tor_trouble(self.transport.as_ref()) {
                return tor;
            }
        }
        error.into()
    }

    /// Whether the wallet was opened from its keys alone because its data
    /// file could not be read. See [`Wallet::was_rebuilt_from_keys`].
    pub fn was_rebuilt_from_keys(&self) -> bool {
        self.wallet.was_rebuilt_from_keys()
    }

    /// The height scanning starts from.
    pub fn restore_height(&self) -> u64 {
        self.wallet.restore_height()
    }

    /// Changes where scanning starts, until the wallet is closed. See
    /// [`Wallet::set_restore_height`]: the change is not written to disk.
    pub fn set_restore_height(&mut self, height: u64) {
        self.wallet.set_restore_height(height);
    }

    /// Whether `password` is the wallet's. See [`Wallet::is_password`].
    pub fn is_password(&self, password: &str) -> bool {
        self.wallet.is_password(password)
    }

    /// Gives the wallet a new password. See [`Wallet::change_password`].
    pub fn change_password(&mut self, new: &str) -> Result<(), CoreError> {
        Ok(self.wallet.change_password(new)?)
    }

    /// A short text kept in the wallet's data file. See [`Wallet::note`].
    pub fn note(&self, key: &str) -> Result<String, CoreError> {
        Ok(self.wallet.note(key)?)
    }

    /// Sets the text kept under `key`; the next [`Core::save`] writes it to
    /// disk. See [`Wallet::set_note`].
    pub fn set_note(&mut self, key: &str, value: &str) -> Result<(), CoreError> {
        Ok(self.wallet.set_note(key, value)?)
    }

    /// The wallet's recovery phrase, in the format it was created with.
    pub fn seed_phrase(&self) -> Result<SeedPhrase, CoreError> {
        Ok(self.wallet.seed_phrase()?)
    }

    /// The wallet's keys as a classic 25-word Monero phrase.
    pub fn legacy_seed_phrase(&self) -> Result<SeedPhrase, CoreError> {
        Ok(self.wallet.legacy_seed_phrase()?)
    }

    /// Writes the wallet to disk.
    pub fn save(&mut self) -> Result<(), CoreError> {
        Ok(self.wallet.save()?)
    }

    /// Saves and closes the wallet, then stops Tor.
    pub fn close(self) -> Result<(), CoreError> {
        let Core {
            wallet, transport, ..
        } = self;
        let closed = wallet.close();
        drop(transport);
        Ok(closed?)
    }

    /// Makes the wallet forget what it remembers about its node.
    ///
    /// The wallet library keeps a node's height for half a minute. On a
    /// public network that is harmless; on a private chain blocks appear on
    /// request and a test needs the new height at once.
    #[cfg(feature = "regtest")]
    pub fn forget_node_state(&mut self) -> Result<(), CoreError> {
        self.point_wallet_at_nodes()
    }
}

/// What the answers so far say about the node to begin with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Begin {
    /// With the node at this position.
    With(usize),
    /// Every node has answered, and none is there.
    WithNone,
    /// An answer that would change the choice may still come.
    NotKnownYet,
}

/// Which node to begin with, given what each has answered so far to the
/// question whether it is there (`None` for no answer yet): the earliest
/// in the list that said yes, once every node before it has said no, or
/// once `waited_for_an_earlier`, the time those before it are given after
/// the first yes, is up.
fn begin_with(there: &[Option<bool>], waited_for_an_earlier: bool) -> Begin {
    match there.iter().position(|answer| *answer == Some(true)) {
        Some(position) => {
            let all_before_said_no = there[..position].iter().all(Option::is_some);
            if all_before_said_no || waited_for_an_earlier {
                Begin::With(position)
            } else {
                Begin::NotKnownYet
            }
        }
        None if there.iter().all(Option::is_some) => Begin::WithNone,
        None => Begin::NotKnownYet,
    }
}

/// What is wrong with Tor right now, if anything is.
fn tor_trouble(transport: &dyn Transport) -> Option<CoreError> {
    let status = transport.status();
    match status.state {
        State::Ready => None,
        State::Bootstrapping => Some(CoreError::TorNotReady {
            percent: status.percent,
            message: status.message,
        }),
        State::Failed => Some(CoreError::TorFailed {
            message: status.message,
        }),
        State::Lost => Some(CoreError::TorLost {
            message: status.message,
        }),
    }
}

/// Fails unless Tor may be asked for a connection right now. A Tor that
/// has lost its network may: asking is the only way to learn that the
/// network is back.
fn require_tor(transport: &dyn Transport) -> Result<(), CoreError> {
    match tor_trouble(transport) {
        None | Some(CoreError::TorLost { .. }) => Ok(()),
        Some(trouble) => Err(trouble),
    }
}

/// What to report when the wallet failed to get something from a node. If
/// Tor has stopped being ready or has lost its network, that is the
/// reason, and the node is not to blame.
fn node_failure(transport: &dyn Transport, error: veil_wallet::Error) -> CoreError {
    if matches!(error, veil_wallet::Error::NodeUnreachable) {
        if let Some(tor) = tor_trouble(transport) {
            return tor;
        }
    }
    error.into()
}

/// What to report when every node that was tried has failed, the last of
/// them with `last`: that Tor is the reason, if Tor says so now, and
/// otherwise that no node answered.
fn no_node_answered(
    transport: &dyn Transport,
    tried: usize,
    last: veil_wallet::Error,
) -> CoreError {
    tor_trouble(transport).unwrap_or(CoreError::NoNodeAnswered { tried, last })
}

/// Whether `error` is a reason to try another node.
fn is_the_nodes_fault(error: &veil_wallet::Error) -> bool {
    matches!(
        error,
        veil_wallet::Error::NodeUnreachable
            | veil_wallet::Error::NodeIncompatible
            | veil_wallet::Error::NodeSyncing { .. }
            | veil_wallet::Error::NodeDisagrees
    )
}

#[cfg(test)]
mod tests;
