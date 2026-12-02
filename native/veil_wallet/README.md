# veil_wallet

Wallet operations for Veil: create, restore, receive, send. A safe Rust
layer over the official Monero wallet library, which does all cryptography.
See [`../wallet_lib`](../wallet_lib) for the library itself.

## What this crate adds

- **Onion nodes only.** `Wallet::connect` accepts a `.onion` host reached
  through a local SOCKS proxy and nothing else. The direct connection used
  by tests exists only behind the `regtest` feature.
- **A separate node for sending.** With `set_broadcast_node`, a
  transaction is handed to that node and the wallet is pointed back at its
  sync node afterwards, whatever the outcome.
- **A fresh address per payment.** `receive_address` returns the latest
  issued subaddress until something arrives on it, even unconfirmed, and
  then issues the next. The primary address is never handed out.
- **A cap on unused addresses.** At most 20 addresses in a row may be
  unused, far below the 200 a restored wallet looks ahead, so a restore
  always finds every payment.
- **Exact amounts.** `Amount` is an integer number of atomic units. Parsing
  rejects anything ambiguous instead of rounding. A comma is taken as a
  decimal separator, except where it could as well be grouping thousands
  (`1,250`): that is refused, and the same digits with a point are taken
  as they stand.
- **No accidental "send everything".** Sending the whole balance is a
  separate, explicit choice; an amount of zero is an error.
- **Review before sending.** `prepare_send` builds and signs a transaction
  and reports its fee. Nothing is broadcast until `commit`.
- **A node is asked before it is given a transaction.**
  `PendingSend::commit_through` takes the nodes to try in order and hands
  the transaction to the first that answers. If none does, it fails with
  `NoNodeToSendThrough`, and nothing has left the device.
- **One payment, one transaction.** A payment that the library would
  split into several transactions is refused with `SeveralTransactions`.
  The library sends such transactions one after another and stops at the
  first that fails, which would leave a payment that went out in part.
- **Secrets are wiped.** Recovery phrases and passwords are zeroed in memory
  after use and never appear in debug output or error messages.
- **On Windows, nothing rides in with the library.** Windows would look for
  the DLLs a library needs in the current folder and along `PATH`, where
  anyone could have put a file with the right name. The wallet library is
  loaded so that only its own folder and the system folder are searched.

## Library behaviours this crate guards against

Found while testing against the real library. Each has a test.

| Behaviour of the library | What this crate does |
|---|---|
| A refresh reports success without scanning when the node is unreachable or still syncing | `refresh` checks both first and returns `NodeUnreachable` or `NodeSyncing` |
| A refresh can report success having scanned nothing | `refresh` fails if blocks are missing and none were scanned |
| Setting a node moves the scan start of any wallet with nothing scanned yet to the node's current height. That includes a restored wallet closed before its first sync, which would then show a zero balance | `connect` keeps the stored start height: the creation date, the phrase's date, or the chosen height |
| An amount of zero means "send everything" | Zero is rejected; `SendAmount::Everything` is the only way to sweep |
| Transaction ids are gone once a transaction is broadcast | They are read before broadcasting |
| An empty list is returned as a static string that must not be freed | Empty strings are never freed |
| On Windows, a wallet in a folder whose name is not ASCII is not recognised as existing | Before creating or restoring, the system is asked as well as the library, and either answer refuses; a Veil patch makes the library read paths as UTF-8 |
| The library sets itself up on its first call and checks for "already done" without a lock, so threads that make their first call together each do it. On Windows, with Veil's setting for paths in it, that replaces a locale other threads are reading paths with | Veil's patch makes the setting up happen once (`wallet_lib/README.md`, `monero/0004`); `the_first_calls_into_the_library_may_come_at_once` makes that first call from sixteen threads at once, in several processes |
| Unloading the library after a wallet was opened waits for ever on Windows: its clean-up joins threads that cannot finish while it runs | The library is loaded once and never unloaded |
| The library locks the keys file of a wallet it has opened, but not of one it has just created or restored: that one can be opened a second time while it is open, by a second window of the app for one, and the two then overwrite each other's data | Every open wallet holds a lock of Veil's own on a file next to it (`<wallet>.lock`), which the system lets go of when the process ends; a second `create`, `restore` or `open` fails with `WalletInUse`. The library's own refusal, which comes from a wallet program that does not know of that lock, is reported the same way, and in neither case is a file touched: setting the data file aside, as for a damaged one, would take it from under the wallet that is running. Veil's lock is of the kind that goes with the open file (`flock`), and a program that is being started holds the open files of the one that starts it for a moment; so the lock, when it is taken, is asked for again for half a second before the wallet is said to be in use. (The library's own is of the other kind, which belongs to the program alone.) Without that, a wallet closed and opened again at once was "in use" whenever the program was starting another just then, which a test showed |
| A wallet whose data file is damaged does not open at all, although its keys file is intact | `open` sets the unreadable file aside and opens the wallet from its keys; `was_rebuilt_from_keys` says so, and the next synchronisation finds the funds again |
| A new password is reported as failed when the keys file has been written under it and the data file, saved right after, could not be: the same answer as when the keys file was not written at all (`wallet2::change_password`, `store_to`) | `change_password` reads the keys file before and after. When the library says it failed and the file is another, the new password is in force and the change is reported as done; when the file is as it was, as failed; when the file could not be read, as `PasswordUncertain`. A rewritten keys file always differs, since the library encrypts it with a new random nonce. A test puts a folder where each of the two files is written first and shows both outcomes |
| A start height changed after the wallet was made is forgotten when the wallet is closed: it lives in the keys file, which is written when the wallet is made and again only when its password is changed | Documented on `set_restore_height`, and nothing in Veil depends on it: the height that counts is given at creation or restore, and a test checks that it is still there after reopening. Tests on a private chain set it again each time they open a wallet |
| A connection lost while a transaction is handed over is reported like a node that was never reached, though the node may have the transaction | `commit` fails with `SendOutcomeUnknown`, which says to synchronise and check the history before sending again. The wallet records nothing; the next synchronisation shows the transaction if it went out |
| A connection lost in the middle of a refresh is reported as a line of text | `refresh` fails with `NodeUnreachable`, the same as for a node that never answered. While blocks are being downloaded the library first asks again three times by itself, so a single lost connection there is not an error at all |
| A refresh cannot be left while it waits for a node: the library's stop takes effect between two batches of blocks. A stop asked for before the refresh has got going is forgotten | `refresh_until` asks for the stop again every fiftieth of a second until the refresh returns, and reports `SyncStopped` if blocks are left; what was scanned is kept. A request the node never answers still has to run into the library's timeout |
| The library's record of the last block scanned is not reset when a refresh starts | Progress is reported only once that record has moved, so a report always means that this refresh has scanned something |
| The password the library keeps for an open wallet is empty when the wallet was created or restored in this session, and the keys file, which could tell, is locked while the wallet is open and on Windows cannot be read then | `is_password` compares with the password the wallet was opened with, which `Wallet` keeps in memory, wiped when it is dropped. `change_password` does not need the old one from the library: the keys are held decrypted, and a test changes the password of a wallet made in the same session and opens it with the new one |
| Building or sending a transaction switches on a thread that synchronises the wallet every ten seconds through whichever node is set | Every wallet is opened with that thread switched off (a Veil patch to the library); the regtest scenario in `veil_core` checks that nothing is contacted |
| When a wallet is opened, before its password is even checked, the library makes a "shared ring database" outside the wallet's folder: `~/.shared-ringdb` on Linux and, on Windows, in a folder that all users of the machine share (`C:\ProgramData\.shared-ringdb`). It stays when the wallet is removed and shows that a Monero wallet was used on the machine. If its file is cut short or damaged, opening any wallet ends the process. A wallet that is created or restored has no such database until it is opened again | No wallet has one: a Veil patch takes it out of the library. `tests/offline.rs` creates, restores, opens and uses wallets in a process whose home is an empty folder, and finds that folder empty afterwards. What is given up is said below |
| Next to a wallet it creates or restores on any network but the main one, the library writes the wallet's primary address as plain text (`<wallet>.address.txt`): an address Veil never shows, readable without the password. When the password is changed it writes the file again, if it finds one | The file is removed as soon as a wallet is made or opened, so a wallet made before Veil did this loses it the first time it is opened, and the library, finding none, does not write it again. A test makes and restores wallets on all three networks, opens one that still has the file, and changes its password |
| A node is asked for blocks without a limit and sends up to a thousand in one answer; a refresh is stopped only between two answers, and the answer on its way is thrown away when it is | Every wallet asks for a hundred at a time (`BLOCKS_IN_ONE_ANSWER`, a Veil patch to the library; "Blocks a hundred at a time" below); `a_node_is_asked_for_a_hundred_blocks_at_a_time` in `veil_core` reads the number in what the node is sent |
| The first refresh of a wallet opened in a process, through a node that is not trusted, which for Veil is every node, asks for blocks from the last multiple of 1024 at or below where the wallet stands (`FIRST_REFRESH_GRANULARITY`, `wallet2::refresh`): the blocks from there to where it stands, which it has or, for a new wallet, does not scan, come again and are thrown away. So every opening of a wallet fetched some five hundred blocks it had, on average, on top of the new ones: at the `tor` level of 2 December 2026, 761 blocks and 20 MB, half a minute, before a new wallet's first ten blocks. The library's commit says "on first refresh, start off with a quantized height"; the rounding keeps the node from being told exactly where the wallet stood | A Veil patch makes it 128 (`monero/0009`): some sixty blocks on average, and the node knows where the wallet stood to within some four hours of the chain instead of some thirty-four. `a_wallet_opened_again_asks_for_few_blocks_it_has`, on a private chain, opens a wallet that stands at 1300 again and reads the history in its first request for blocks on the way to the daemon: it ends at 1279, where the library's own rounding would end it at 1023 |
| A node that does not list the protocol upgrades with its version, as old nodes do not, is asked a second question, and when that question fails the library decides from a variable nothing has set (`wallet2::check_hard_fork_version`) | Not guarded against. Every node kept up to date sends the list, and the library then never gets there. The fake node of `veil_core`'s tests did not send it, and one test began to call it incompatible after an unrelated change; it sends the list now. A wallet could meet this with an old node: it would be told, now and then, that the node is incompatible, and go on to the next |

Without the ring database the library does not remember which decoys it
chose for a coin. When a transaction is built a second time for the same
coin (a review that was cancelled, a send that failed or whose outcome was
unknown and is tried again) the node is asked for a new set of decoys, and
the coin being spent is the one output both requests have in common. The
node the wallet synchronises with can see that, and if the first
transaction did go out, so can anyone who received both. What they learn
is which earlier output the payment spends, not an address and not an
amount. The library kept that record only for a wallet that had been
opened, never for one made in the same session. The database's other use,
a list of outputs known to be spent that are not taken as decoys, is
filled by a separate Monero tool and was always empty for Veil.

The library encrypted its connection to a node with TLS whenever the node
offered it, as `monerod` does by default, on top of what Tor provides,
although Veil asked it for none; patch `monero/0008` makes it do as it is
asked. See "Helpers" below for what that cost.

### Blocks a hundred at a time

A node answers a request for blocks with as many as it likes, up to a
thousand, unless the request says fewer. On the main network a block is
about 54 kilobytes as the library asks for them, so a thousand is about 54
megabytes, three minutes at 300 kilobytes a second over Tor. The library
can stop a refresh only when an answer has arrived, and throws that answer
away when it does; so whatever stopped a synchronisation (a command of the
app, the wallet's own saving every ten minutes, closing) waited for the
answer on its way and then lost it. Every wallet now asks for a hundred,
about five megabytes: a few seconds to a minute over Tor, and that much
lost at most. What it costs is a request more for each hundred blocks,
about fifty for a week of them where there were five; each is a round trip
through Tor, part of which the library hides by asking for the next answer
while it reads the one before. That was reckoned, not measured. A node too
old to know the field sends what it always did.

### Helpers

`Wallet::set_helpers` names other nodes that serve blocks, a hundred at a
time, at the same time as the sync node while a refresh has a long way to
go (Veil's patch `monero/0007`; `native/wallet_lib/README.md`). They are
reached through the sync node's proxy and are onion services; the crate
refuses anything else. Their connections carry no TLS: inside a
connection to an onion service it adds nothing, and a client of the
library set up for it first makes a key of its own, RSA of 4096 bits,
which took long enough that the helpers began one by one. The library
did the same for the sync node's own connection whenever the wallet was
pointed at a node, although Veil asks for no TLS there: it left that wish
unread (`WalletImpl::doInit`), until patch `monero/0008`. The library holds every block a helper sends to
the sync node's list of hashes and the numbers of its outputs to those
before it, and leaves a helper that is slow, silent or wrong for the next
one named. It cannot hold the bodies of the transactions to anything,
from a helper or from the sync node. When two helpers find another chain
than the sync node's, the refresh fails with a message of its own, which
this crate reports as `Error::NodeDisagrees`, a fault of the node's like
one that cannot be reached; the library then refuses every refresh
through that node at once, until the wallet is pointed at another. Which
nodes are helpers, and how many at a time, is `veil_core`'s to say.

A consequence of keeping the stored start height: a new wallet's first sync
scans everything from its start. The library starts a new wallet a month
before the creation date to be safe against clock drift, and writes that
into the keys file, which it writes only once. On the main network
`Wallet::create` moves the start to a week back and has the library write
the keys file again, the way a new password does, under the same password;
if that fails the wallet keeps its month. A device clock more than about a
week ahead would start such a wallet after the chain's end.

## Tests

```bash
cargo test -p veil_wallet
```

Tests that need the library are skipped unless `VEIL_WALLET_LIB` points at
it. The scenario on a private chain also needs `VEIL_MONEROD` and the
`regtest` feature:

```bash
export VEIL_WALLET_LIB=~/veil-wallet-lib/out/libmonero_wallet2_api_c.so
export VEIL_MONEROD=~/veil-wallet-lib/out/monerod
cargo test -p veil_wallet --features regtest
```

`tests/crash.rs` kills a process in the middle of saving a wallet, again and
again, and checks each time that the wallet still opens and is the same
wallet. It needs the library and no network. The private-chain tests are a
scenario of receiving, sending and restoring, and a restore of a wallet
whose payments arrived past two full runs of unused addresses, followed by
the same wallet rebuilt from its keys after its data file was damaged.

Set `VEIL_REQUIRE_WALLET_LIB=1` to turn a missing library into a failure
instead of a skip. The private-chain scenario starts a Monero daemon, so it
runs on a machine you control and never in hosted CI; on a CI runner it
fails before the daemon is started. `../check.sh regtest` sets the
variables and keeps a log.

## Not done yet

- A payment to one of the wallet's own addresses appears in the history as
  an outgoing transfer of zero plus the fee once it is confirmed, with no
  incoming entry. That is how the library reports it; the balance is right.
  The interface will have to say "to yourself".

- Changing the start height of an existing wallet so that it lasts, for a
  user who restored with too late a date. It needs the library to rewrite
  the keys file, and a rescan.
- The interface's warning when a payment combines coins from different
  addresses rests on `PendingSend::source_addresses`. Index 0 there is
  where change comes back to, so a payment from change and from one
  address counts as two.
- Choosing the restore height from a date.
- Background sync with progress reporting.
