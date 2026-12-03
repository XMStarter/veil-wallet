# Veil: instructions for Claude

Veil is a hot Monero wallet for Android, on the Monero main network.
By the owner's decisions of 29 November 2026 the app for the desktop
(Linux and Windows) is no longer developed and neither is anything for
stagenet; by those of 3 December 2026 there will be no app for the
desktop at all, only for Android. Nothing of either is taken out of the
code: it stays as it is, no run asks for it, and no work goes into it
unless the owner says so. Do not delete it. The tests are left as they are, except those that
are about the desktop directly. There is one package to build and try,
the app for Android for the main network (`docs/concept.md`, "Decided
after the first release").
Read
[docs/concept.md](docs/concept.md) before making product decisions,
[docs/design.md](docs/design.md) before touching the interface, and
[docs/development.md](docs/development.md) before committing.
[docs/audit.md](docs/audit.md) names, for each thing Veil promises, the
code that keeps it and the test that shows it: when one of those changes,
that document changes with it.

## Language

- Talk to the project owner in Russian.
- Everything that goes into the repository is in English: documentation,
  code comments, commit messages, pull request text.
- The app interface ships in English and Russian. It follows the device
  language and falls back to English.

## Priorities

Reliability, then simplicity, then anonymity. When unsure, choose the option
that cannot lose the user's funds.

## Hard rules

- Do not implement cryptography, key derivation, address encoding, or
  transaction construction. Call the official Monero wallet library.
- Do not add any network call that bypasses the embedded Tor client. There is
  no fallback to a direct connection.
- Do not add analytics, crash reporting, or third-party services. The one
  request to somebody else's service is the price of XMR in dollars, by
  the owner's decision: off unless the user switches it on, asked through
  Tor of the three hosts written in `native/veil_tor/src/outside.rs`
  (Kraken, then CoinGecko, then Hyperliquid) and of no other. Do not add
  a host, a request or a way to name one from outside that file.
- Do not commit secrets, signing keys, or wallet files.
- Do not use real funds in tests. Use a local chain; a test that goes to
  the main network makes an empty wallet there and sends nothing.
- Do not add settings that let the user weaken privacy defaults.
- Do not make the test-only features (`regtest` in `veil_wallet`,
  `stand-in` in `veil_tor`) compile in an optimised build. They are ways
  around Tor.
- Do not add a CI job that connects to the Tor network or starts a Monero
  daemon, on GitHub's runners or on a self-hosted one. CI compiles and runs
  offline tests, nothing else. The full list of what a workflow may do is in
  `docs/development.md`, "Hosted CI and the hosting account".
- Do not start a Monero daemon or connect to the Tor network in a cloud
  session unless the owner says so for that session.

## Workflow

- One task, one branch. Do not push to `main` directly.
- Open a pull request only when the owner asks for one. A pull request
  starts hosted CI.
- Workflows start on pull requests and by hand only. Do not add `push` or
  `schedule` triggers, and do not re-run a failed job to get it to pass.
- Group pushes. Do not create bursts of automated activity on GitHub.
- A step of the build plan is done when the owner's acceptance run passes:
  the checks as Linux programs (`./accept.sh`) and the app on the owner's
  phone, built for the main network. Do not ask for a run as Windows
  programs or for anything on stagenet.
  Ask for that run at the end of a step, not after every commit.
- Run the tests before committing and report failures as they are.
- A package for trying on the phone, "Veil preview"
  (`VEIL_NETWORK=mainnet ./check.sh --android app`), may be built and
  sent without asking first: the owner said so on 2 December 2026, in
  place of the earlier rule that no app is built before the owner
  approves it. A release package and its signature still follow
  `docs/development.md`, "Making a release".
- When behaviour changes, update the documents in `docs/` in the same change.
- The project is licensed under MIT. Keep [DISCLAIMER.md](DISCLAIMER.md)
  linked from the README.

## Layout

- `native/` is one Cargo workspace. Run cargo from there.
  - `veil_tor`: embedded Tor client (Arti) with onion-only loopback SOCKS
    listeners and a C interface. It reads the loss of its network from
    the connections it is asked for (`State::Lost`); its README says how,
    and what that cannot tell. With bridges it keeps Tor's state in a
    folder of its own that starts empty when the bridges change
    (`state.rs`), because Arti does not take a bridge back. The one thing
    it carries out of the Tor network, through an exit relay and not
    through the listeners, is the question for the price of XMR
    (`outside.rs`): three hosts and their requests written there, TLS
    checked against a compiled-in list of authorities, and nothing asked
    unless `PriceAsker::ask` is called. For the core it also counts what
    comes back through the sync listener and can close that listener's
    connections (`Flow`), and asks several onion services at once
    whether they are there, by a connection closed again with nothing
    sent (`ask_whether_there`).
  - `veil_wallet`: wallet operations over the Monero wallet library. Its
    README lists library behaviours the crate guards against; read it
    before changing `wallet.rs`.
  - `veil_core`: joins the two. The app reaches a wallet only through it;
    it points the wallet at Tor's listeners and nowhere else. `Session` is
    what an interface talks to: the core on its own thread. Tests replace
    Tor with `veil_tor`'s stand-in (the `stand-in` feature, never in an app
    build), which can also cut a connection at a chosen point. The fake
    node in its tests is a few lines of test code that answer a node's
    first questions over loopback. It has no chain and is not `monerod`;
    those tests run only where the wallet library is built, so not in
    hosted CI. `prices.rs` asks for the price of XMR on a thread of its
    own while a session has prices on, reads each source's answer for
    its one field, and puts the price into the state (`usd_price`); its
    tests need no wallet library and stand a few lines of test code on
    loopback in each source's place. A synchronisation: the session
    asks six nodes at a time whether they are there before the first one
    and after one that failed (`Core::first_to_answer`), leaves a node
    that has said nothing for forty seconds (`SILENT_FOR`, `refresh_watched`), saves every ten minutes
    of a scan, and goes on after a stop without pointing the wallet at
    its node anew. While it has some hundred blocks or more to go,
    twelve other nodes of the list (one with bridges) serve blocks
    besides the sync node, held to its blocks by the wallet library
    (`HELPERS_AT_ONCE`, `Nodes::with_helpers`,
    `veil_wallet::Wallet::set_helpers`), and are asked whether they are
    there as soon as the sync node has said so (`HELPERS_FROM_BLOCKS`).
  - `veil_cli`: `veil`, the command-line wallet on stagenet. Stagenet
    only; do not add another network to it. Nothing is developed for
    stagenet any more, so nothing is tried with it: it is kept, compiled
    and tested offline, and its two tests on stagenet are run by the
    `stagenet` level, which no run asks for. The app for Android is
    built for the main network and only when that is said
    (`VEIL_NETWORK=mainnet` in front of `check.sh`); no test, script or
    default may make an app the main network's.
  - `wallet_lib`: pinned build script for the wallet library, Veil's
    patches to it, and the bindings generator. After changing a patch, run
    `build.sh` again and regenerate the bindings. It builds at one path
    on every machine, `/srv`, in a view of the folders it makes for
    itself, so that the library does not differ with the folder it was
    built in; when the way it builds changes, say so in `built-how.txt`,
    and every work folder is built again from nothing. `--android` builds it
    for Android on 64-bit ARM from a source tree of its own, with a patch
    only that build has (`patches/android`); the README says why. `src/`
    holds a file of Veil's own that a patch uses, which `build.sh` copies
    in and counts with the patches: `veil_parallel_fetch.h`, which decides
    which node fetches which blocks and knows nothing of Monero. Its
    tests, `tests/parallel_fetch_test.cpp`, are plain C++ and run in the
    `offline` level, once with ThreadSanitizer.
  - `transports`: pinned build script for the transport program the app
    for Android brings along for bridges (the Tor Project's lyrebird,
    for obfs4, Snowflake and WebTunnel), and why it is built the way it
    is. It is under the GPL; the README says what that means.
  - `veil_notices`, `notices.sh`: the licence texts a package of the app
    carries for everything it is built from (`app/assets/licences`).
    `./notices.sh` writes them and `--check` says whether they are still
    right; after a change to `Cargo.lock` or to a pinned version of the
    wallet library or of lyrebird, write them again and commit them.
    `docs/development.md`, "Licence texts".
  - `veil_test_guard`: called first by every test that starts Tor or a
    daemon; fails the test on a CI runner. A new test of that kind calls it
    too. It also starts the daemon for tests, one at a time, and when the
    daemon does not come up it says how it ended and shows the end of its
    log; when it does not answer a test's request for blocks, it says
    why, after how long, from which line of the test, whether the daemon
    still runs, and the end of its log. And it reads a record of network calls for anything that leaves
    the machine (`trace.rs`, `veil-trace-check`), for the `leaks` levels.
    And it makes up input for the tests of whatever reads text or bytes
    from outside (`fuzz.rs`); such a test has `made_up` in its name, and
    a new reader of outside input gets one.
  - `check.sh`: the checks by level (`offline`, `regtest`, `tor`,
    `bridges`, `leaks` and `leaks-chain`, which run the
    tests of the first two with every network call recorded, and `fuzz`,
    which runs the tests on made-up input for a minute each from a seed
    of the run's own) with a log;
    `setup` prepares a machine, and `library` builds the wallet library
    again only where it is not built from the patches of the checkout;
    `regtest` runs only the tests that the `regtest` feature brings,
    since `offline` has run the others; `offline` no longer builds the
    app for the desktop, which `app` does; every step in a log says how
    long it took;
    `daemons` is a diagnosis of the test daemon, not a check, and so is
    `nodes`, which measures candidates for the public nodes through Tor
    (`veil_core/tests/node-candidates.txt`), and `speed`, which says what
    holds a download through Tor back (`what_holds_a_download_back`).
    `stagenet`
    runs the command-line tool's two tests on stagenet; it is kept and
    no part of a run. With
    `--windows` in front, the levels are built for Windows on Linux and run
    as Windows programs through WSL; that is
    kept and no part of a run either. With `--android` in front there are
    four: `ndk` installs the pinned Android NDK, `setup` adds the Android
    SDK, the wallet library and the transport program for Android,
    `offline` lints and builds for Android and runs nothing, and `app`,
    which wants `VEIL_NETWORK=mainnet` in front too and refuses without,
    builds the app as an APK with the core, the wallet library and the
    transport program inside. Both have a build of the core with a
    test-only feature refused. `release`, which wants
    `VEIL_NETWORK=mainnet` in front and a checkout without changes,
    builds the app under its plain identifier and name and leaves the
    package without a signature.
  - `release.sh`: makes the key for releases and signs with it, on the
    owner's machine only, and says for anybody whether two packages
    for Android are the same but for their signatures and who signed
    them. The key is a file outside the checkout; its password is typed
    and kept nowhere. Never make, ask for, or handle the real key or its
    password in a cloud session; a throwaway key in a scratch folder
    (`VEIL_RELEASE_KEY`, `VEIL_RELEASE_DIR`) is how the script is tried
    there. `signature.sh` finds where a signature lies in a package and
    is read by it and by `twice.sh`; `signature-test.sh` tests that on
    made-up archives in the `offline` level. `docs/development.md`,
    "Signed packages".
  - `twice.sh`: builds a part of a package twice, in two folders that
    have nothing in common, and says whether the two came out the same
    byte for byte: the core, the transport program, the wallet library,
    the app. It starts nothing it has built. An optimised build of the
    core goes through `release_build` in `check.sh`, which keeps this
    machine's folders out of it; build the core for an app no other way.
    `docs/development.md`, "The same build twice".
  - `accept.sh`: the owner's acceptance run in one command, step after
    step: the latest commits, the wallet library built again if they
    changed its patches (`check.sh library`), `check.sh` as Linux
    programs, the logs to send and how long it took. `--windows` adds
    the checks as Windows programs and `--app` builds and starts the app
    for Linux, both kept and no part of a run. It starts a daemon, so it
    is not for a cloud session, where only `--no-pull offline` may be
    tried.
  - `windows-app.sh`: kept, and of no use while the app for the desktop
    is not developed; hosted CI no longer builds the file it takes. For the owner's machine, inside WSL. Takes the app
    hosted CI built for Windows (`veil-windows.zip`, downloaded from the
    run's Artifacts), puts the wallet library next to it on a Windows
    disk, and starts it. It refuses a wallet library built from an older
    set of patches. It starts Tor, so in a cloud session only its
    refusals and `--no-start` on made-up folders (`VEIL_WINDOWS_HOME`) may
    be tried.
- `dart/veil_bridge`: the Dart side of the core. It calls the C interface
  in `veil_core/src/ffi.rs`; the state crosses as JSON, pinned by
  `native/veil_core/tests/fixtures`, which both sides test against.
- `app/`: the app, written with Flutter, for Android; its code for
  Linux and Windows is kept and no longer developed
  (`app/android`; the libraries are found there by name, and what only
  the system can do goes through `lib/core/device.dart` to
  `MainActivity`: where the app's files go, no picture of a screen with
  a phrase, Share, a code read with the camera, the clipboard emptied,
  the app kept running while a wallet is open, which is
  `WalletService`, and the password kept by Android for a fingerprint or
  a face, which is `Biometrics`). When the screen is gone with a wallet
  open, the Kotlin side has the core close the wallet in order before
  the process ends (`Core`, the one call it makes into the core, the
  core's `veil_end_every_session` through JNI).
  So
  far the way to an open wallet (create, recovery phrase, restore, unlock),
  Home, the journal of every payment that Home leads to, the screen of
  one payment that a row leads to, Receive, Send,
  and Settings, whose last line leads to About
  Veil: the version, the commit, and the licence texts. A list of
  payments writes an amount with eight decimal places at most
  (`app/lib/core/amount.dart`); the balance, Send and the screen of one
  payment are exact.
  Screens talk to `WalletBackend` (`app/lib/core`), never to the core
  directly; tests use a backend that only pretends, and no test opens a
  real wallet, because that starts Tor. Read
  `app/README.md` and `docs/design.md` before changing it. Colours,
  typefaces and sizes come from `app/lib/theme`; texts from the `.arb`
  files, always in both languages.
- `docs/`: concept, design, development rules, what an audit starts
  from, and `releases.md`, what has been released, from which commit and
  with which checksums; an entry is written after its release.
  `SECURITY.md` at the top says where a finding goes.
- `.github/workflows`: hosted CI, builds and offline tests only. Pin
  actions to commit hashes. `native.yml` runs on pull requests that
  change code; it installs Flutter with `check.sh flutter`, not with an
  action. It has one job, on Linux; the job on Windows, which kept the
  app it built as the artifact `veil-windows`, was taken out when the
  app for the desktop stopped being developed. `release.yml` is started by hand, by the owner, on the
  commit a release is built from: it builds the unsigned release for
  Android a second time and prints its checksum, which means compiling
  the wallet library for Android there, and that the owner allowed for
  this and for nothing else. The owner has to allow a new action in the
  repository's settings before a workflow may use it.

Before committing, in `native/`: `./check.sh offline` (format, lint, and
the tests that need no network; with the wallet library built in
`~/veil-wallet-lib` it also runs the library tests that need no node). The
`regtest` and `tor` levels are the owner's acceptance run, not something a
cloud session runs.

## Status

Done: the Tor component, and the wallet core (create, restore, receive on
fresh addresses, send) tested on a private chain. Step 1.1 of the build plan
is done too: the check script, hosted CI passing on Linux and Windows, and
the owner's acceptance run passing at the `offline`, `regtest`, and `tor`
levels. Step 1.2 is done as well: `veil_core` connects the wallet to Tor,
and the owner's acceptance run passed at all three levels, including a
send through a separate node on a private chain and a new wallet
synchronising with a public onion node over Tor. Step 1.3 is done: `veil`,
the command-line tool on stagenet (`veil_cli`), passed the owner's
acceptance run at all four levels, and a send tried by hand on stagenet
went through a separate node and confirmed. A new wallet's first sync on
stagenet took about two minutes over Tor. Step 1.4, bridges, is done
(`veil_tor::Bridges`, `veil sync --bridges`): the owner's acceptance run
passed at all five levels. Tor connected through obfs4 and through
Snowflake, did not connect when its only bridge did not exist, and the
tool synchronised a wallet through obfs4 bridges, about three and a half
times slower than directly. WebTunnel is configured like the other two but
cannot be tried yet. Step 1.5, the wallet library for Windows, is done:
`wallet_lib/build.sh --windows` cross-builds the DLL and `monerod.exe`, and
`./check.sh --windows` runs the checks as Windows programs. On the owner's
machine the `offline`, `regtest`, `tor` and `stagenet` levels pass that
way, after three fixes those runs found (never unloading the library,
UTF-8 paths, and not trusting the library alone about an existing wallet)
and after the antivirus was told to allow the DLL and `monerod.exe`. That
completes step 1 of the build plan, the core without a user interface.
Step 2, reliability tests, is done: the owner's acceptance run passed as
Linux and as Windows programs. Tested there: a process killed while
saving, a damaged data file (the wallet opens from its keys), a
connection cut in the middle of a synchronisation (retried, reported, or
taken over by another node), a send whose answer is lost (reported as
unknown, found in the history, paid once), and a restore past long runs
of unused addresses. The same run closed what step 1.5 had left open: the
`bridges` level after the library was rebuilt, and the `tor` level as
Windows programs. In the first run of this step one of two test daemons
did not come up on Linux. The cause was never seen. `./check.sh daemons`
then started eighty daemons in pairs there, with and without loopback
ports being taken around them: all came up, the slowest in 4.2 seconds
against a limit of sixty, so neither a race for ports nor a slow start
showed. It has not happened again, and the daemon helper reports it if it
does. The table of what
is tested where is in `docs/development.md`, "Reliability tests". Next is
step 3, the user interface, in the eight parts listed in the build plan.
Step 3.1 is done: `veil_core::Session` runs the core on a thread of its
own for an app, with commands that return at once and a state to draw
from. The owner's acceptance run passed at the `offline` and `regtest`
levels as Linux and as Windows programs, the scenario with funds
included: receiving, a send reviewed and cancelled, a send confirmed, a
send whose answer is lost, and the same wallet in a new session. Step 3.2
is done: the C interface to the session (`veil_core/src/ffi.rs`) and its
Dart side (`dart/veil_bridge`). The owner's acceptance run passed at the
`offline` and `regtest` levels as Linux and as Windows programs, with
Flutter installed by `./check.sh setup` and the Dart tests calling the
real library on Linux. The Dart side has not been run against the Windows
build of the library: there is no Dart for Windows in that setup. Next is
step 3.3, the app shell, which also brought Flutter to hosted CI. It is
done: the Flutter project in `app/` with the visual language of the
design document, English and Russian, and the start screen. On the
owner's machine the `offline` level passed with the app's checks and its
Linux build, and the built app opened its window under WSL. In hosted CI
the app was built for Windows and the Dart side was tested against the
Windows build of the core, both for the first time, and passed. Step 3.4,
the start flow, is done: creating a wallet with its password, showing and
checking the recovery phrase, restoring from a phrase, opening the wallet
on the device, and locking it, on stagenet. Its tests walk that way on a
wallet that only pretends. On the owner's machine the `offline` and
`regtest` levels passed with it, and the owner walked through the app
with a real wallet and reported, after the step had been merged, that the
check of three words worked, Tor connected on the screen after opening,
the wallet opened with its password after the app was started again, and
locking worked. Restoring in the app was not part of that report. Step 3.5, home and
receive, is done. In the core a synchronisation can now be stopped: the
session saves every two minutes of a scan, and any command, closing
included, stops the scan, is dealt with, and the scan goes on. In the app:
Home (balance, Tor and synchronisation in words, recent activity), Receive
(QR code, address in groups of four, copy, new address), and the wallet
synchronises by itself while open. The owner's acceptance run passed at
the `offline` and `regtest` levels as Linux and as Windows programs, the
test that stops a scan with real blocks behind it included
(`a_long_scan_is_saved_on_the_way_gives_way_and_misses_nothing` in
`veil_core`). As Windows programs that test first failed on a step of its
own: it copied the keys file of an open wallet, which the wallet library
keeps locked, and Windows lets nobody else read a locked file. It now
copies that file while the wallet is closed. In the app with a real
wallet the owner confirmed that the synchronisation starts by itself once
Tor is connected, that Receive shows the code and the address and Copy
works, and that locking in the middle of a synchronisation takes seconds.
The owner also reported that the QR code works. No payment has been
received in the app yet. Step 3.6, send, is done.
In the app: a form (address, with paste and payment links, and an amount
or everything), a review (address, amount, fee, total, a warning when
coins from several addresses are combined), and the outcome. In the core:
the review's total and source addresses, a lack of funds as a problem of
its own, and a send whose outcome is unknown is looked for after every
synchronisation, becomes sent when found, blocks other sends until then,
and is settled, never failed, when a synchronisation five minutes later
does not show it. The owner's acceptance run passed: the `offline` level
as Linux and as Windows programs on commit `3c9a853`, and the `regtest`
level both ways on commit `22f44f8`, which differs from it in one test of
`veil_wallet`, one test of `veil_core`, and the change described next; the
`offline` level was run on that last commit in a cloud session only. The
runs found three things. An older test still expected the library's bare
refusal where a lack of funds now has its own error. The session reported
the end of a synchronisation in one change of the state and what it said
about a lost send in the next, and a test, like an interface, could read
the state in between; both are one change now. And the test of the
synchronisation timer failed once as Windows programs while the machine
was busy with the daemons, having passed on the same code before; its
cause was not proven, it now waits as long as the other tests, and it
passed in the next run. Shown on a private chain, on both systems: a
transaction whose answer was lost is found among the node's waiting
transactions before any block and reported as sent; no other send is built
meanwhile; a send to a node that cannot be reached is reported as unknown,
settled by a synchronisation, and sent again, paid once. The owner
reported that sending works in the app. Not tried: a lost connection in
the app itself, which cannot be brought about by hand. Step 3.7,
settings, is done; what its acceptance took is told below. In the app: a Settings screen
with the user's own node, Tor bridges, the password, the auto-lock (one to
sixty minutes, never off, and never in the middle of a synchronisation),
the recovery phrase shown again for the password, language, a dark theme,
and the wallet removed from the device for the password; colours now come
from `VeilPalette.of(context)`. In the core: the password checked and
changed (`Wallet` keeps the one it was opened with in memory, because the
library's own copy is empty for a wallet made in the same session), the
user's own nodes and a send whose outcome is unknown kept in the wallet's
data file as encrypted notes, bridges through the C interface with their
programs looked for by `veil_core::transports` (moved from `veil_cli`),
and a check of bridge lines that starts nothing. The owner asked for the
removal of the wallet and for the unknown send to be remembered on disk
as part of this step. The offline tests pass in a cloud session. On the
owner's machine, on commit `9cbd182`, everything passed as Linux and as
Windows programs, the changed password and the notes in the wallet
included, except one thing in two tests: a session reported its wallet
open and, in a second change of the state, the send an earlier session
had left unknown, and the tests read the state in between. It is one
change now, said last. That failure stopped the `offline` level before
it built the app, so the app the owner then started was the one of the
step before, without Settings. On commit `8d27d89` the `offline` and
`regtest` levels passed as Linux and as Windows programs, a session
closed and opened again while a send was unknown included. In the app
with a real wallet the owner then confirmed the changed password, the
phrase shown for the password, theme and language kept over a restart,
and the removal of the wallet; the auto-lock was not checked; and with a
wrong password the app hung. Which screen was not said. Found for it,
with tests that fail without the fix: on the screen that opens the
wallet, the backend closed the refused session on another isolate with a
function made inside one of its methods, which took the backend and,
through its listeners, the screens along, so the call failed with an
error the screen did not catch and it said "opening" for ever (the tests
had nobody listening to the backend). Fixed with it: screens show any
failure and go on; a password field keeps the keyboard through a
refusal; and the C interface no longer locks the handle for the whole of
a call that waits, which froze the window while a password was checked
during a synchronisation. The owner confirmed that a wrong password no
longer hangs the app, and the run on that commit, `e7acc48`, passed at
the `offline` and `regtest` levels both ways. The owner then
asked for a review of the whole code for faults and for things that only
look as if they worked, and for the findings to be fixed. Fixed after
it, with offline tests unless said otherwise: a send whose outcome is
unknown was written into the wallet but saved only by the next
synchronisation or by closing, so a kill in between lost it; it is saved
at once now (shown on a private chain only, by a copy of the data file
taken while the session is open). A wallet that cannot be written to disk
says so in the state (`not_saved`), on Home, and on the screen that
closing leads to; before, nothing showed it. A cancel that arrives when
the transaction has just gone out no longer takes "sent" off the state:
`cancel_send` drops only what has gone nowhere, and `clear_send` is the
new command for an outcome the user has seen (private chain only). A
transaction is built only after a synchronisation of the same session
that finished; otherwise the session synchronises first, and a send fails
with the synchronisation it waited for. A new wallet's files are written
after Tor has started, not before. A payment that would need several
transactions is refused (`SeveralTransactions`): the library would send
them one by one and stop at the first failure. A wallet opened from its
keys alone waits to be told before it goes to any node, because the
user's own nodes were in the lost file, and says so. An amount with a
comma and exactly three digits after it (`1,250`) is refused as
ambiguous; with a point it is taken as it stands. Changes of the state
that belong together are one change in two more places. In the app: "not
now" is no longer shown as a wrong password, a phrase that was never
checked and cannot be read closes the wallet instead of opening Home,
and locking or closing the window survives a failure of the backend.
Left for tasks of their own, by the owner's decision: the Tor component
reported itself ready from the end of its bootstrap on and did not
notice a network that goes away afterwards, so the difference between a
failure of Tor and of the node existed in the tests only (taken up after
step 3.8, see the end of this section); and the concept says that no node can link
synchronisation and spending, while the node synchronised with is asked
for what a transaction is built from. Also open: a password change that
fails after the keys file was rewritten is reported as failed although
the new password is in force; and `VEIL_CORE_LIB` and `VEIL_WALLET_LIB`
still name the libraries in a release build. On commit `3208ff8` the
owner's run passed at the `offline` and `regtest` levels as Linux and as
Windows programs, the scenario on a private chain included with its two
new checks: the data file as a kill would leave it knows of the send
whose outcome is unknown, and a cancel sent right after a confirmation
leaves the send shown as sent. In the app the owner then got "outcome
unknown" for an ordinary send, where sends had gone through at step 3.6.
Nothing on the way of a transaction to its node had changed since then.
The owner asked each of the four public stagenet nodes with `veil sync
--node`: two did not answer. The node a transaction goes to was the
candidate after the one synchronised with, never asked anything before
the send, so with two of four down about every second session could not
send, and the library reports a node that is not there like a lost
answer. Now `PendingSend::commit_through` asks each node of
`Core::broadcast_route` whether it is there before handing it the
transaction, passes over those that do not answer, uses the node
synchronised with if no other answers, and fails as not sent if none
does. Offline tests show which node is asked and chosen; that a payment
goes out that way is in the scenario on a private chain, which also has
a new kind of cut in the stand-in for a transaction that never arrives
(`BeforeMoreRequestBytes`). On commit `2d187fc`, which adds only
`accept.sh` to that, the owner's run passed at the `offline` and
`regtest` levels as Linux and as Windows programs, the reworked scenario
included, and the owner reported that sending works in the app again.
As Windows programs the `offline` level failed the first time in one
test, `a_wallet_survives_being_killed_while_it_saves`, on its first
line: loading the wallet DLL ended with Windows error 995, an operation
aborted, after about half a minute. Nothing under test had run; the same
test passed minutes later in the same run at the `regtest` level, and
the level passed when run again. The cause was not found; it has
happened once. The auto-lock was never tried in the app with a real
wallet: the owner left it to be checked without one, and its tests on the
wallet that only pretends were widened for that (a key counts as use; it
locks from any screen and leaves no phrase on show; a wallet opened again
locks again; the default is five minutes). They pass, and they say
nothing about a real window's clicks and keys. A synchronisation started with the first candidate every
time, so a first node that was down cost every synchronisation the time
it takes to find that out; since step 3.8 was merged the node that
carried a synchronisation to its end is the one asked first the next
time (shown on a private chain only, near the end of the scenario; it
passed there as Linux programs on commit `23882af`). Bridges changed
in Settings take effect the next time the wallet is opened. Step 3.7 was
merged on the owner's word after hosted CI had passed on Linux and
Windows. Step 3.8, the app on Windows, is done; how it was accepted is
told below. Hosted CI, which already built the app for Windows, now makes that build
complete (`check.sh`: the core as a release build and the three libraries
of Microsoft's C++ runtime next to `veil.exe`) and keeps it with the run
as the artifact `veil-windows`; the owner allowed
`actions/upload-artifact` in the repository's settings for that.
`native/windows-app.sh` takes the downloaded file on the owner's machine,
adds the wallet library, and starts the app from a Windows disk. With it:
a wallet that is open holds a lock of Veil's own (`<wallet>.lock`), and a
second window, session or `veil` on the same wallet fails with
`WalletInUse` before anything is started. That was found while reading
for this step: the library locks the keys file of a wallet it has opened
but not of one it has just made, so a second window could open a new
wallet a second time. Tried in a cloud session: the offline level, and
`windows-app.sh` on made-up folders without starting anything. In hosted
CI the two new parts of the workflow worked the first time they ran: the
Windows job took twenty-four minutes, most of it the core's release
build from nothing, and kept an artifact of nineteen files and twenty
megabytes. On commit `52720ee` the owner's run passed at the `offline`
and `regtest` levels as Linux and as Windows programs; as Windows
programs the offline tests of `veil_wallet` once took two hundred seconds
where they take seventeen, and seventeen again minutes later, which
looks like the slow loading over the WSL share seen once before and was
not looked into. The owner then started the app as a Windows program:
it opened a wallet, coins sent to it from another wallet arrived, and
the owner reported that everything works. Which of the things listed
for that walk were tried was not said; a second window on an open wallet
and the auto-lock had never been seen with a real wallet before it. The
two public faucets named at step 1.3 no longer served: one did not work
and the other was blocked by the owner's antivirus as dangerous, so the
coins came from the owner's own stagenet wallet. Step 3.8 was merged on
the owner's word after that. After it, the state of Tor when the network
goes away, written, run on a private chain, and seen to work once with a
real network. Arti's own status
never goes back once it has connected, so `veil_tor` reads the loss from
the connections it is asked for: one that fails on the way to the first
relay makes a ready Tor `Lost`, one that gets through or is answered
from inside the Tor network makes it ready again, and a timeout changes
nothing, because it is also what a node that is not there looks like.
`veil_core` then reports a failure as Tor's (`TorLost`, `tor_lost`), not
as "no node answered", goes on asking every node through Tor, since a
connection that gets through is the only sign of the network being back,
and a session goes on synchronising on its timer meanwhile. A send that
no node took is reported as not sent for Tor's reason; one whose outcome
is unknown stays unknown. Home and Send say it in both languages. The
stand-in loses its network the same way (`set_network`,
`AfterCut::NetworkLost`), in place of the "not ready after a cut" it had,
which a real Tor never does. The offline tests pass in a cloud session;
the scenario on a private chain has a new end, a send confirmed with the
network gone. On commit `23882af` the owner's run as Linux programs
passed at the `offline` level and failed at `regtest` in that new end,
for a mistake of the test's own: it asked for a payment of one and a
half where the three payments before it had left the wallet under a
half. It asks for a tenth now. The part of the
scenario before it, the node that worked being asked first, passed there
for the first time. The owner then took the network away under the app
with a real wallet open and sent two pictures of Home: first "Tor has
lost its connection" with the synchronisation failed for Tor's reason,
then "Tor is connected" and "Synchronised". So Arti does give the kind
of failure that is read as a loss there, and the wallet found the
network again by itself. Which build it was and how the network was
taken away was not said; the only build with this code was the Linux one
of that run, started under WSL. Not seen: the same in the app for
Windows, which hosted CI builds only on a pull request, a send confirmed
with the network gone, and a loss that shows as nothing but timeouts,
which would still read as nodes that do not answer
(`veil_tor::service::network_after` is the place to change then).
That work was merged on the owner's word after hosted CI had passed on
both systems. Next is step 4, Android, in the six parts listed in the
build plan. Step 4.1, the core for Android, is written; nothing of it can
be run before there is an app on a phone, so no run of the owner's is
asked for until step 4.2. `./check.sh --android offline` lints the Rust
code for Android on 64-bit ARM, builds the core as a library, and
compiles the tests; it passed in a cloud session at the first try, Arti
and its cryptography included, with the NDK release the pinned Flutter
uses (`r28c`, pinned in `check.sh` by checksum). The wallet library for
Android is built by `wallet_lib/build.sh --android` in ten minutes with
Monero's own dependency build, which brings the NDK release of 2018 that
Monero pins. Three things make up for that compiler's age, each in
`build.sh`: the system's `libtinfo` offered under its old name to the
compiler, a patch of three lines to a library monero_c adds (`bc-ur`),
applied in a source tree only the Android build uses, and the name of
the C++ runtime told to the linker. The result needs only what every
Android has, exports the sixty-three functions Veil calls, and is laid
out for devices with 16-kilobyte pages, as the core is. None of it has
been loaded by anything. Hosted CI now also builds the core for Android
on its Linux runner, which downloads the pinned NDK; that part of the
workflow has not run yet. Step 4.2, the app on a phone, is written as
far as a cloud session can take it: `./check.sh --android app` builds an
APK of fifty-four megabytes with the app, the core and the wallet
library, for 64-bit ARM and Android 7 or later. Looked at from outside:
its one permission is the network, nothing of Google's services is in
it, Android copies its data to no backup, and its four libraries lie in
the package the way devices with 16-kilobyte pages want them. It is
signed with the build machine's debug key. It has never been installed
or started: whether the core finds the wallet library by name, whether
Tor starts in an app's storage, and how the screens sit on a phone are
all still to be seen, on the owner's phone. The owner installed the
APK, and both ways to a wallet failed: restoring with "this is not a
recovery phrase", making a new one with "the wallet could not be marked
as open ... try_lock() not supported". One cause: Rust's standard
library has no file locks for Android and says so only when asked, so
the mark that keeps a wallet from being opened twice could not be made.
The lock is now taken with the system's `flock` directly on every
system that has it, which is also what the tests on Linux run. The
restore had hidden the reason because the session called every refusal
of a restore a wrong phrase; a mark that cannot be made is an error of
its own now, and an invalid phrase is shown with what the library said.
What that first try did show: the app starts on a phone, the core finds
the wallet library inside the package, and Tor starts in the app's
storage, since the mark is made after all three. The words of a phrase
are now also taken without full stops, commas and numbers, which a
phone's keyboard or a note adds. The change of the lock made an
unrelated test fail every time, the fake node suddenly "incompatible":
the fake did not list the protocol upgrades with its version, the
library then takes a path that can read a variable nothing has set, and
what it decides there moved with the layout of the program. The fake
lists them now, like every current node; the library's side is noted in
`native/veil_wallet/README.md` and not patched. With the APK built from
commit `a5f5c00` the owner then reported from the phone that everything
works and that coins are sent. So on a phone the wallet opens, Tor
connects, the wallet synchronises, and a payment goes out, on stagenet.
What else was looked at was not said: whether the wallet was made new or
restored, how the screens sit, and the phone and its Android are not
known. That APK was built in a cloud session and signed with that
session's debug key; one built on the owner's machine has another key
and does not install over it. The owner said more afterwards: the phone
is a Samsung Galaxy A17; a wallet made new and a wallet restored from
its phrase both work there; Tor connects and the wallet synchronises;
and nothing on the screens is cut off. The version of Android was not
said. On commit `4dafd44` the owner's run passed at the `offline` and
`regtest` levels as Linux programs, with the lock taken the new way, and
at the `offline` level as Windows programs. The `regtest` level as
Windows programs did not finish: the test program of `veil_core` ended
with status 116 after its first seven tests, none of which touches a
wallet, where a failed test ends with 101. Nothing says which test it
ended in, because the tests run side by side and hold their output back.
The cause is not known. Two readings of the number, neither shown: the
last byte of Windows' code for a damaged heap (`0xC0000374`), or
Linux's "stale file handle", which would point at the file share
between WSL and Windows that has failed in other ways before. The same
tests without the `regtest` feature had passed as Windows programs
minutes earlier in the same run, and the level had passed on `39a19a1`.
`check.sh` now runs the tests again one at a time, with their output,
when a test program ends this way, so that the next run names the test;
that part has only been tried with a stand-in for cargo. Run again by
itself on commit `be063de`, which differs only in that script, the
`regtest` level passed as Windows programs, all fifty-three tests of
`veil_core`. So the ending with 116 has happened once and did not come
back; its cause was not found, and a run that passes afterwards does not
show that nothing is wrong. With that, step 4.2 has passed the owner's
run on both systems and on the phone. Hosted CI then passed on both
systems, its Linux job building the core for Android for the first time,
in twelve minutes where it took six, and steps 4.1 and 4.2 were merged on
the owner's word. Step 4.3, what a phone asks for, is written and has
not been on a phone. No picture can be taken of the app while a recovery
phrase is shown or typed (Android's `FLAG_SECURE`, put up by the four
screens that have a phrase on them and taken down when the last is
gone); every other screen can still be photographed, which is how the
owner reports problems. An address that was copied is taken out of the
clipboard a minute later if it is still there, on every system, and on a
phone when the app is next in front if the minute ran out in the
background. Receive has Share and Send reads a code with the camera,
both only where the device can; the code is read by ZXing through
`zxing-android-embedded`, the app's first dependency on Android besides
Flutter, and the camera is its second permission. The icon is the
profile cut out of the logo, until there is a mark made for it. Tests on
the wallet and device that only pretend cover the Dart side of all of
it; the Kotlin side was compiled into an APK and nothing more. With the
APK built from commit `c0c176c`, installed over the one before on the
same phone, the owner went through five things and reported that all
five work: the icon, no screenshot of the screen with the phrase while
Home can be photographed, a copied address gone from the clipboard after
a minute, Share on Receive, and a code read with the camera into the
form on Send. Not run with it: the owner's run on the desktop, which
waits for the change to the wallet library in pull request 16 so that
the libraries are rebuilt once. The wallet library's "shared
ring database", which the library makes outside Veil's own folder on a
desktop, was noticed here; the end of this section tells what was done
about it. On
commit `39a19a1`, which has the amount put right, the owner's run passed
at the `offline` and `regtest` levels as Windows programs, the scenario
with its new end included: a send confirmed with the network gone is
reported as not sent for Tor's reason, and the wallet holds what it held
once the network is back. The log of the Linux programs of that run was
not sent; `accept.sh` runs them first and stops when they fail, so they
passed, which is a conclusion and not something read in a log. After that, the wallet library's "shared
ring database", by the owner's decision switched off. The library made it
when a wallet was opened, before the password was checked, and never
when one was created or restored: `~/.shared-ringdb` on Linux, and on
Windows, by the library's source, in the folder all users share
(`C:\ProgramData\.shared-ringdb`). It stayed when the wallet was
removed, and a database cut short ended the process when any wallet was
opened; both were seen in a cloud session with a temporary home. The
wallet API at the pinned commit has no call to move it or leave it out,
so a patch does it (`monero/0005`), which the Android build applies as
well, and the owner has to rebuild the library for Linux, for Windows
and for Android (`./check.sh setup`, `--windows setup`, `--android
setup`) and allow the new DLL in the antivirus. What is given up: a transaction built twice for the same coin
gets new decoys the second time, which can show the node which coin is
spent (`docs/concept.md`, "Known limitations"). The offline test
`a_wallet_leaves_nothing_outside_its_folder` makes, restores, opens and
uses wallets in a process whose home, temporary folder and working
folder are empty folders and finds them empty afterwards; it fails on a
library without the patch. It passes in a cloud session on Linux. Not run
anywhere yet: the same test as a Windows program, where the shared
folder cannot be moved out of the way and is looked at before and after
instead, the same look around the scenario on a private chain, and
anything on Android, whose library has not been built with the patch.
Where
an older library has left the folder (`~/.shared-ringdb` on the owner's
machine, and likely the one on Windows), the tests can only see that it
was not written to; with the folder deleted first they see that it does
not come back. Seen on the way, and then removed at the owner's word: on
stagenet and testnet the library writes the wallet's primary address as
plain text next to a wallet it creates or restores
(`wallet.address.txt`). `Wallet` now takes that file away whenever a
wallet is made or opened; the library writes it again only where it
finds it, so that is for good, and a wallet made earlier loses it the
first time it is opened. An offline test shows it on all three networks,
a changed password included, and fails without the removal. This needs
no patch to the library.
That work and step 4.3 then met: `main` was merged into the branch of
step 4.3, with one conflict, in this file. In a cloud session the
libraries for Linux and for Android were rebuilt with the new patch, the
offline level passed on the joined code, the test that looks outside the
wallet's folder included, and an APK was built with the rebuilt library.
On that commit, `42132ee`, the owner rebuilt the library for Linux and
for Windows (`./check.sh setup`, `--windows setup`), and the run passed
at the `offline` and `regtest` levels as Linux and as Windows programs.
With it ran for the first time: the test that looks outside the wallet's
folder as a Windows program, the same look around the scenario on a
private chain on both systems, and the removal of the address file as a
Windows program. Whether the folders an older library had left
(`~/.shared-ringdb`, `C:\ProgramData\.shared-ringdb`) were deleted before
that run is not known; if they were still there, the run shows that they
were not written to and not that they would not come back. The owner
installed the APK with the rebuilt library over the one before and
reported that it works; what was asked for was that the wallet opens and
synchronises. With that, step 4.3 has passed the owner's run on both
systems and on the phone. `./check.sh --android setup`, run on the
owner's machine for the first time, did not get past its first download:
Google's server answered 404 for the pinned NDK, where the same address
answers a cloud session with the file. Why is not known; the script now
names the address it could not download. Nothing depends on it while the
APKs are built in a cloud session, and the owner's machine has no
library for Android. Hosted CI passed on both systems, and step 4.3 was
merged on the owner's word.
Step 4.4, background synchronisation, is written and has not been on a
phone. While a wallet is open the app asks Android to keep it running
outside the screen: `WalletService`, a service "in the foreground" of
the kind for synchronising data, with a notice that says a wallet is
open and whether it is synchronising, no amount, no address, and
nothing on a locked screen. It holds the phone awake only while the
wallet connects, synchronises or sends, ten minutes for each time the
Dart side says so, which it does again every minute. It ends when the
wallet is locked. The Dart side (`Device.walletOpen`, called from
`app.dart` on every change of the state) decides all of it. Four
permissions came with it: two for the service, one to show the notice
(asked for once, the first time a wallet is open), one to keep the
processor running. Back from the first screen now puts the app behind
the others instead of ending its screen. When the screen does end with
a wallet open, by the app being taken off the list of recent apps or by
Android destroying it, the process is ended at once: the wallet lives
in the core, only the Dart side can talk to it, and that side goes with
the screen, so the wallet could neither be kept nor closed in order,
and left alone it would go on running unseen and be "open elsewhere"
at the next start. That last was true before this step, wherever
Android left the process alive, and nobody had met it. The auto-lock
now also goes by the clock when the app comes to the front: a phone's
timers stand still while it sleeps. Home says when Android is set to
stop the app outside the screen. Tests on the wallet and device that
only pretend cover the Dart side; the Kotlin side was compiled into an
APK and nothing more. Not known until a phone shows it: whether a
synchronisation goes on for long with the screen off (Android's
documents promise the network in the phone's deep sleep only to apps
exempted from battery saving, which Veil does not ask for; a service in
the foreground with the processor held awake is said to keep it, and
that is from memory of Android's code, not from its documents), what
Samsung adds to Android's restrictions, and how the six hours a day
that Android 15 gives such a service show. With the APK built from
commit `c652005` the owner went through seven things on the phone and
reported that all but one work. Asked for were: the question about
notices, the notice and what it says, a long synchronisation that has
gone on after ten to fifteen minutes with the screen off, the notice
gone after locking, the auto-lock after more than five minutes behind
other apps, and the app taken off the list of recent apps starting
again with the question for the password and no "open elsewhere". The
one: Back on the first screen sometimes closed the app, took the notice
away and started the synchronisation over, and sometimes did not. That
is the screen being ended, and the process with it as written above.
Why only sometimes was not seen on the phone; the reading that fits is
that Android dealt with Back by itself. Flutter tells Android that it
has nothing to go back to on its first screen, and Android then puts an
app behind the others only if it was started from the home screen, and
ends the screen of one started any other way, such as from the screen
that installed it. Whether that is what happened, and which Android the
phone has, is not known. Two things are done about it, each enough
alone: the app now always tells Android that it deals with Back itself
(`onNavigationNotification` in `app.dart`; a test shows it and fails
without it), so Back reaches `MainActivity.popSystemNavigator`, and
`MainActivity.finish` puts the app behind the others instead of ending
its screen, whoever asks. The second is Kotlin and has only been
compiled. With the APK built from commit `1fd8479` the owner tried Back
on Home with a wallet open both ways, the app opened from the screen
that installed it and from the home screen, and reported that both
work: the app goes behind the others and the wallet stays open. Which
of the two changes did it cannot be told from that, and whether the
reading above was the cause was not shown either. No run on the
owner's desktop was made for this step: neither the core nor the wallet
library changed in it, and the offline level passed in a cloud session.
Hosted CI passed on both systems, and step 4.4 was merged on the owner's
word.
Step 4.5, the wallet opened for a fingerprint or a face, is written and
has not been on a phone. The wallet knows only its password, so the
phone keeps the password: encrypted with a key Android makes and holds
in the phone's secure hardware, which works for one use right after a
fingerprint or a face that Android counts as strong was recognised, and
which Android destroys when the fingerprints or faces change
(`Biometrics.kt`: `AndroidKeyStore`, AES in Galois/Counter mode,
`BiometricPrompt` of the system, no library added). The app writes no
cryptography for it; it calls Android's. It is offered on Android 11 or
later and only if the key really is in secure hardware. It is off until
switched on in Settings, for the password and after a screen that says
what it costs: whoever the phone recognises can open the wallet and
send. It only opens the wallet; the phrase, a new password and removing
the wallet ask for the password. A new password switches it off,
removing the wallet removes what was kept, and a kept password the
wallet refuses is forgotten at once. One more permission came with it,
for Android's question. Fifteen tests on the wallet and device that only
pretend cover the Dart side; the Kotlin side was compiled into an APK
and nothing more, so everything about a real reader is still to be
seen. With the APK built from commit `6dee925` the owner reported from
the phone that everything works. Asked for were: the line in Settings,
a wrong password refused and the right one followed by Android's
question for a fingerprint, the wallet opened with the fingerprint and
still with the password, Cancel leaving it closed, a new password
switching it off, switching it off in Settings, and, if wanted, a new
fingerprint in Android ending it. Which of these were tried one by one
was not said; the owner did say that the fingerprint opens the wallet
after a wrong password was typed, which is as meant on the screen that
opens the wallet. So Android's key store and its question work on that
phone as called. No run on the owner's desktop was made for this step:
neither the core nor the wallet library changed in it. Hosted CI passed
on both systems, and step 4.5 was merged on the owner's word.
Step 4.6, bridges on Android, is written and has not been on a phone.
A phone has no transport programs installed and lets an app start only
what came in its package, so the package now carries one: lyrebird, the
Tor Project's program for obfs4, Snowflake and WebTunnel, built for
Android on 64-bit ARM from source by `native/transports/build.sh` in
half a minute. Its source is pinned by commit, its Go packages by its
own `go.sum`, Go itself by checksum, and the C compiler is the pinned
NDK's; built twice in a cloud session in different folders it came out
the same byte for byte. It is built with the NDK's C compiler because a
Go program on Android finds names on the network only through the
system's C library, and with a linker flag one of Snowflake's packages
needs; the README there says why. It goes into the package as
`liblyrebird.so`, untouched, and the package's native parts are now
unpacked when the app is installed, which is the one place Android lets
an app start a program from; the APK is twenty-nine megabytes where it
was fifty-four, because they are compressed in it now. The core looks
for a transport program first in a folder the app names
(`transport_dir` in a start request and in `veil_check_bridges`,
`veil_core::transports::programs_with`), under its own name or as
`lib<name>.so`; the app for Android names the folder Android unpacked
the package into. Offline tests cover the search and the way through
the C interface and the Dart side. Not known until a phone shows it:
whether Arti can start the program there, which is what the concept's
fallback to the reference Tor implementation was about, and whether a
bridge then carries a connection. lyrebird is under the GNU General
Public License, version 3 or later, and Veil under MIT; they are
separate programs, but a package with lyrebird inside has to be handed
on under lyrebird's terms for that part. That is an open decision in
the concept, for the owner, before a release; it does not stand in the
way of trying the app on the owner's own phone. With the APK built from
commit `ecc8c94` the owner put bridges into Settings on the phone, the
obfs4 bridges built into Tor Browser and then one of its Snowflake
bridges, the lines the `bridges` level uses, and reported: with obfs4
Home first said that the wallet could not synchronise because no node
answered and that it tries again by itself, and then that went away;
Snowflake works. So Arti starts the program from the app's package on a
phone and both transports carry Tor there, which answers the question
the concept's fallback was kept for. What Home said after the message
went away with obfs4 was not said; a message about nodes, and none
about Tor, means Tor had connected through the bridge, and nodes that
do not answer at the first try are what the public stagenet nodes have
done before, here through a connection several times slower. Whether
the bridge had a part in it was not looked into. Not tried: WebTunnel,
and a network that blocks Tor, since the owner's does not. On commit
`241dd5f` the owner's run passed at the `offline` and `regtest` levels
as Linux programs and at the `offline` level as Windows programs. The
`regtest` level as Windows programs failed in one test of `veil_core`,
`a_session_is_driven_through_the_interface_from_start_to_close`: after
its sixty seconds the session was still opening, at its very first
state. The seven other tests that open a wallet and started with it
were reported as running for over a minute too, tests that take
seconds, and then passed; they have no limit of their own. The same
test program had passed minutes earlier in the same run without the
`regtest` feature. That is the picture of the wallet DLL taking over a
minute to load the first time in a freshly built program, which this
machine has shown before in other forms; that it was the loading and
not the first call after it was not seen. Nothing of this step is in
that test's way. The tests that wait with a limit now load the library
first, outside what they time, and a loading that takes five seconds or
more says so in the test's output. On commit `d28e3a5`, which has that
change, the `regtest` level passed as Windows programs, all fifty-six
tests of `veil_core`. No test stood at the start of the program this
time, so the slow loading did not come back, and the run does not show
whether the change would have carried the tests through it: a test that
passes shows none of its output, so how long the loading took is not in
the log either. With that, step 4.6 has passed the owner's run on both
systems and on the phone. The owner said afterwards that obfs4 works on
the phone, and about lyrebird's licence: it will be decided before a
release, and the owner is to be reminded of it then. Whoever takes up
step 6, the release, raises it first: `docs/concept.md`, "Open
decisions", "The licence of the transport program". Hosted CI passed on
both systems, and step 4.6 was merged on the owner's word. That
completes step 4 of the build plan, Android.
Next is step 5, hardening, in three parts: a leak check, fuzzing, and
what an external audit needs. Step 5.1, the leak check, is written.
`./check.sh leaks` runs the Rust tests of the `offline` level once more
under `strace`, which records every network call they and the programs
they start make, and `veil-trace-check` (`veil_test_guard/src/trace.rs`)
reads the record: an address that is not loopback, a name looked up, a
socket bound to every interface, or anything it cannot read fails the
level. `leaks-chain` does the same for the tests on a private chain and
leaves the daemon's own calls out. In a cloud session `leaks` passes:
352 sockets and 665 addresses, the core's tests, the wallet's, and
forty-five runs of the command-line tool among them, and none leaves
the machine. Its first run did report something: four connections to
the system's cache of names, from Tor's code. They were its questions
about who owns its files, a user and a group looked up in the machine's
own lists (seen in the call stacks: `getpwuid_r` and `getgrnam_r`), and
the cache was not running, so nothing was even asked. The reader now
judges that cache by what it is asked: about a host is a finding, about
a user or a group is not. That it does fail was tried on a small
program that connects outside, looks a name up and binds to every
interface: seven findings. What these levels cannot see: the real Tor
client, whose connections leave the machine and are meant to, the app's
window and Flutter's own code, and anything on Windows or Android. On
commit `d4e3d2d` the owner ran both levels and sent the log and the two
records. `leaks` passed there with the same numbers as in a cloud
session, 352 sockets and 665 addresses, none leaving the machine.
`leaks-chain` failed, and not for a leak: its record, 360 sockets and
607 addresses, holds nothing that leaves the machine, and read again
without the daemon left out it still holds nothing, so the test daemon
keeps to loopback too. What failed was one test while it was recorded,
`a_long_scan_is_saved_on_the_way_gives_way_and_misses_nothing`: the
daemon did not answer a request for blocks within the five minutes the
helper gives it. The recording stopped every program at every call it
made, the daemon included, and the test program took eleven minutes
where it takes six. Because cargo stops at the first test program that
fails, the wallet's own tests on a private chain were not recorded at
all. The recording now uses the kernel's own filter (`strace
--seccomp-bpf`), which stops a program only at the calls that are
recorded: the wallet's offline tests take 19 seconds that way where
they took 107, with the same record, 26 unrecorded. And a test that
fails no longer keeps the rest from being recorded. The owner ran
`leaks-chain` again on commit `7e79893` and sent the record, not the
log. Read in a cloud session, it holds 436 sockets and 692 addresses
and nothing that leaves the machine, and nothing either with the six
daemons of that run not left out (442 sockets, 866 addresses). The
wallet's own tests on a private chain are in it this time. Whether the
tests passed while recorded the record does not say: it was made
without the lines for how a program ended, which it has from now on
(`strace -q` in place of `-qq`). The log of that run came afterwards
and says it: the level passed. All fifty-six tests of `veil_core`
passed while recorded, the long scan among them, in 311 seconds where
the first recording took 665; so did the wallet's tests, the two on a
private chain included. With that, step 5.1 has passed the owner's run:
`leaks` on commit `d4e3d2d` and `leaks-chain` on `7e79893`. The last
change, keeping how each program ended in the record, has run in a
cloud session only. Hosted CI passed on both systems, and step 5.1 was
merged on the owner's word.
Step 5.2, fuzzing, is written. Whatever reads text or bytes from outside
has a test that hands it made-up input by the thousand and says what has
to hold for every one: thirteen in Rust (`made_up` in their names, the
input from `veil_test_guard::fuzz`) and four in the app
(`app/test/made_up_test.dart`). The table of what is read and what has
to hold is in `docs/development.md`, "Made-up input". In the `offline`
level they run from a seed that never changes, three thousand inputs
each, fewer where one costs a wallet or a synchronisation;
`./check.sh fuzz` runs them for a minute each from a seed of the run's
own, and a failure names the seed and the input. It is not fuzzing
guided by coverage. What it found, each fixed with the test that shows
it: an amount with a comma, three digits after it and something that is
no digit before it was refused as ambiguous, with the advice to write a
point, where it is simply no amount; a node's port was taken with a plus
sign in front, which the standard library reads as a number; and Tor's
listener let a name with a last dot through (`x.onion.`) and handed it to
Arti as it stood. Arti goes by the ending `.onion` when it decides
between an onion service and a host to reach through an exit relay; the
Arti in use refuses a name with a last dot outright, so nothing went
anywhere, but that was Arti's rule and not Veil's. The name is handed on
without the dot now, and a test asks Arti itself what it takes each name
that is let through for (by its `Debug` output, which is no promise of
Arti's). Two more were seen while reading for these tests and are fixed
with them. A settings file with `5.0` for the auto-lock made the app
fail while it read its settings, before any screen: the reader now takes
any JSON. And the settings file was written in place, so the app ended
in the middle left half a file, which reads as no settings and so as no
bridges; it is written next to itself and then put in place. What that
leaves is in the concept under "Known limitations": a settings file
that cannot be read still takes the bridges with it without a word, and
bridges can be set only behind an open wallet, after Tor has started.
That is for the owner to decide about. What found nothing: the wallet
library given six hundred phrases of the right length with wrong words
and three thousand damaged addresses, and a node that answers the
wallet's questions with made-up bytes, which is the one of these tests
that reaches the library's reading of what comes from the network: over
some hundreds of answers, the synchronisation ended, no block counted
as scanned, and the program was still there. That is little against a
library of that size, and it says nothing about blocks and transactions,
which no test here makes up. Tried in a cloud session: the `offline`
level, which passes with these tests in it, `./check.sh --android
offline`, and the `fuzz` level at thirty seconds a test. There the Rust
tests passed, and one of the app's failed on its ninety-five-thousandth
input for a mistake of the test's own: its second reading of an address
took the spaces off differently from the reader, which takes one
character more off the ends than out of the middle (U+0085). With the
test corrected the app's tests passed from the same seed. On commit
`4a9ce46` the owner's run passed at the `offline`, `regtest` and `fuzz`
levels as Linux programs, the `fuzz` level at its full minute a test,
the app's four included, and at the `offline` and `regtest` levels as
Windows programs. The `fuzz` level as Windows programs failed in one
test, the one of Tor's listener, at its 13,628th input, and not for the
input: the test's own connection to the listener was refused by Windows
with "only one usage of each socket address" (error 10048). The reading
that fits the number: every case is a connection of the test's own and
often a second where Tor is asked, Windows keeps the port of a closed
connection aside for two minutes and has about sixteen thousand to
give, and the test had used them up; it was not seen on the machine.
The listener had answered every input before that. The test now makes
no more than forty connections a second after its first four hundred
cases; with that it passes in a cloud session, the input it had stopped
on included, which shows nothing about Windows. Bringing that input back
showed a fault of the tool's own: the failure's message names a seed and
a number of cases to run again with, and a test with a limit of its own
ran only up to its limit, so the run "passed" without reaching the
input. A number of cases that is asked for is run in full now. The other twelve Rust
tests passed there as Windows programs for their minute, the node that
answers with made-up bytes and the wallet library's two among them.
On commit `6316712`, which has those two changes, the owner ran the
`fuzz` level alone, and it passed as Linux programs, the app's four
tests included, and as Windows programs, all thirteen Rust tests for
their minute, the one of Tor's listener among them. So the listener's
test no longer runs out of ports there; that the ports were what it ran
out of is still a reading and was not looked at on the machine. The
app's tests on made-up input have not run as Windows programs: there is
no Flutter for Windows in that setup, and hosted CI runs them there at
their fixed seed. The `offline` and `regtest` levels were not run again
on that commit on the owner's machine; it differs from `4a9ce46` in that
test, in the tool that makes the input, and in documents, and the
`offline` level passed on it in a cloud session. With that, step 5.2
has passed the owner's run on both systems. Hosted CI passed on both
systems, the app's tests on made-up input running as Windows programs
there for the first time, and step 5.2 was merged on the owner's word.
Step 5.3, what an external audit needs, is written: `docs/audit.md`. It
says what Veil is made of and what of it is Veil's own, with the pinned
versions of what is not; for each promise of the concept the code that
keeps it and the test that would fail if it did not; whom the wallet
defends against and whom it does not; where input from outside comes in;
the `unsafe` code by file; where secrets live and for how long; what
lies on the disk and who can read it; how to build it and run its checks;
what is known to be weak; what was never tried; and where we would look
first. Every statement in it was held against the code, and several did
not hold as first written and were put right. Two rules it names were
only comments before and are checked now. The two features that are ways
around Tor for tests, `regtest` in `veil_wallet` and `stand-in` in
`veil_tor`, do not compile in an optimised build (`compile_error!`), and
`check.sh` shows that after each build of the core for an app
(`no_test_features_in_a_release`). And every `unsafe` block has a comment
that says why it is sound: clippy's `undocumented_unsafe_blocks` is on
for the workspace; three blocks in tests of `veil_tor` had none. Written
down for the first time while doing this: the seven functions of
`veil_tor`'s own C interface are exported from the app's core library,
which does not call them; any program on the machine can use the two
SOCKS listeners of an open wallet to reach onion services; and nothing
checks the pinned packages against a list of known vulnerabilities. None
of the three is changed. The audit itself is the owner's to commission,
and the document has no address to send findings to. Tried in a cloud
session: the `offline` level, with the new step in it, and `./check.sh
--android offline`. The new step runs where a core for an app is built:
on the owner's machine and in hosted CI's Windows job, where it has not
run yet. On commit `c54d0de` the owner's run passed at the `offline`
level as Linux and as Windows programs. As Linux programs the new step
ran after the core for the app was built, and all three builds with a
test-only feature were refused. As Windows programs that step does not
run: no app is built there. With that, step 5.3 has passed the owner's
run; `docs/audit.md` itself is for the owner to read, which no run does.
After that, by the owner's word, bridges before a wallet is open. Two
things were wrong, and the second was found while looking at the first.
A settings file that could not be read gave the app its defaults, which
is no bridges, and Tor was then connected to directly without a word.
And bridges could be set only in Settings, behind an open wallet, while
making, restoring and opening a wallet all start Tor: on a network that
blocks Tor there was no way to a wallet at all. Now the first screen and
the screen that asks for a wallet's password each have a line of words
that says how the bridges stand and leads to the screen where they are
set, the same one Settings leads to; it needs no open wallet. And
settings read from a file that is there and cannot be read, or whose
bridges cannot, are marked as lost (`AppSettings.lost`): the app then
shows a screen of its own in place of every screen that starts Tor
(`SettingsLostScreen`, chosen in `app.dart`), with a warning and two
buttons, set bridges or go on without. Either writes the settings again
and the app goes on to its first screen. No file at all, which is how
every installation begins, is no loss. Only the app changed: neither the
core nor the wallet library. Six tests on the wallet that only pretends
walk both ways, and the test of the settings file on made-up input now
also holds that bridges are the ones written or are said to be lost,
never quietly none. The `offline` level passes in a cloud session with
them. With the APK built from commit `d7d74f2` the owner sent one
picture from the phone and three answers: Home said "Tor has lost its
connection" and that the device's internet connection should be checked,
with Wi-Fi shown as connected; bridges were set; it was right after the
wallet was opened; whether it went away was not looked at. Which bridges
and where they were set was not said, so the picture does not show that
the new line on the first screens was used. The reading: Tor reads the
loss of its network from a connection that fails on the way to the first
relay, with bridges the first relay is a bridge, and some of the obfs4
bridges built into Tor Browser do not answer. That a bridge was the
cause was not seen. The state is left as it is, since the two cannot be
told apart from where it is read; the words are changed. A wallet opened
through bridges (`WalletBackend.viaBridges`) now says that Tor cannot
reach its network through the bridges that are set and that one may not
be answering, on Home and on Send; without bridges the words are as
before. Not known: whether the message goes away by itself there within
a minute or two, as it should when the next connection gets through.
The owner then said that bridges had worked before the last change and
do not now, and, given an APK with the app as it was before the bridges
change (the app of commit `2e11c9d` on the same native parts), that it
does not work with that one either. So the change of the app is not the
cause. What "does not work" looked like, how long it was waited, and
which bridges were set was not said. Looked at in a cloud session: no
code on the way of Tor or of bridges has changed since the APK on which
bridges worked at step 4.6 (`ecc8c94`) but for the last dot of an onion
name being taken off, and the transport program in the new APKs is the
same file byte for byte. And one of the four obfs4 bridges the tests and
the owner use, `212.83.43.95:443`, is no longer among those the Tor
Project serves (`bridges.torproject.org/moat/circumvention/builtin`,
read on 26 November 2026); the other three and both Snowflake bridges
still are. Whether the three answer from the owner's network is not
known, and nothing in a cloud session can tell: the `bridges` level on
the owner's machine can, with the same lines and the same code. The
list in `native/veil_tor/tests/bridges.rs` is left as it is until that
run has been seen, so that it tries what the phone tried.
The owner ran the `bridges` level on commit `c54d0de` and it passed:
Tor was ready through the four obfs4 lines in 22 seconds and through
Snowflake in 28, an onion service answered through each, and the tool
synchronised a new wallet through the obfs4 bridges in 951 seconds. So
the bridges answer from the owner's network, the one that is no longer
served among them or not, and the code carries Tor through them on
Linux. On the phone, by the owner's word and a second picture: without
bridges everything works, and with obfs4 and with Snowflake alike Home
says that Tor has lost its connection, with the older APK too. Both
transports failing on the phone and neither on the desktop points at
what only the phone has: the transport program the package brings,
which the desktop does not use (it has the system's `obfs4proxy` and
`snowflake-client`), and how Android lets it be started. Why it worked
there at step 4.6 and does not now is not known. The app shows only
that the way to the first relay failed, not why; the owner was given an
APK built from a change that is not in the repository, which puts the
whole of Arti's error on Home, to read the reason from.
What it showed on the phone, with bridges set: Arti could not download
the onion service's descriptor because it could build no circuit, and
the reason for every attempt was the same, within three thousandths of
a second: `AllGuardsDown`. Of five bridges four were counted as not
running, which is what Arti calls a guard that failed a moment ago, and
the fifth was running but "not suitable", which for a circuit of
several hops means that Arti has no descriptor of that bridge. Arti
gives that the kind that `veil_tor` reads as a lost network, so the
state on Home is as written; the words about the device's connection
were what was wrong. What it did not show is why the four failed: Arti
keeps that for its log, and `veil_tor` sets up no logger. So a transport
program that does not start is neither shown nor ruled out. The phone's
clock was right to within seconds, by the time in the error and the
time of the owner's message. A second such APK, again from a change
that is not in the repository, keeps what Arti logs about transports,
channels, guards and circuits and shows it with the error.
The owner sent thirty-four lines of that log, from the thirtieth second
of a session to the fifty-first; what came before them did not arrive.
They show Arti opening a channel "via obfs4" to one bridge
(`146.57.248.225:22`) three times, ten seconds apart, the first ending
in `ChanTimeout`, and every other circuit refused for want of a guard.
So Arti does go to the transport program, and a channel through it gets
no answer within Arti's ten seconds. Whether the program was started,
is running, or is itself waiting for the bridge, the lines do not say:
its start is in the part that did not arrive, and it keeps a log of its
own only when told to. A third such APK tells it to (`-enableLogging
-logLevel DEBUG`), shows the end of that log first, and leaves out the
line Arti repeats for every circuit it cannot build.
What that one showed, in a text that arrived whole: the transport
program is started from the package, says "accepting connections" within
a fifth of a second, and Arti takes it up; so starting it on the phone
was never the fault. And Arti loads five bridges from its state, two of
them ones that had worked, and takes one as usable: the one bridge it had
never learned more about than its line, `146.57.248.225:22`, which does
not answer from the phone. The other four it does not try at all. Read
in Arti's code, and then shown on it: a bridge that is taken out of the
configuration is marked as no longer listed; put back, it loses the mark
only if Arti had never read its description, because with the
description once read Arti wants it again first, and asks only for the
descriptions of bridges without the mark (`tor-guardmgr` 0.48,
`Guard::update_from_universe`). A test added to a copy of that crate
(`native/veil_tor/upstream/tor-guardmgr-bridge-put-back.patch`) says it
in two lines: never described, put back, usable; described, put back,
not usable. That fits everything the phone did: obfs4 and then Snowflake
worked at step 4.6; obfs4 set again left only the bridge that had never
worked; Snowflake set again left none; the older APK failed on the same
files; without bridges everything worked; and the desktop's tests, which
start from empty folders, passed. Whether it is all of the cause the
phone has still to show. No report of it was found, and none was made to
the Tor Project. Veil goes around it: with bridges Tor keeps its state in
a folder of its own (`<state_dir>/bridged`, `veil_tor/src/state.rs`),
beside a note of the bridge lines it belongs to, and the folder starts
empty when the lines are others, in whatever order. Three offline tests
hold that; `bridges_that_are_set_again_carry_tor_again` walks the phone's
way, obfs4, Snowflake, obfs4 on the same files, at the `bridges` level
and has not run.
The offline level passed with it in a cloud session, and the code was
linted for Windows and for Android. With the APK built from commit
`05b8dd9`, installed over the one before, the owner reported that bridges
work again on the phone, obfs4 and Snowflake. Asked for were obfs4, then
Snowflake, then obfs4 again, each after the wallet was closed and opened;
whether obfs4 was set a second time was not said. Not run on the owner's
machine with it: anything. The three tests of the folder have not run as
Windows programs, and the test on the real network has not run at all.
The owner then ran `./accept.sh --no-app offline bridges` on commit
`fecd2a3`. The `offline` level passed as Linux programs, the three tests
of the folder among them. The `bridges` level failed in the new test and
nowhere else, and for the test's own haste: its first Tor, through
obfs4, was ready in 14 seconds and an onion service answered; its
second, through Snowflake on the same files, called itself ready after 4
seconds, having found the directory the first had kept, and refused both
connections asked of it at once with the answer that reads as a lost
network. The test asked once and gave up; it never came to obfs4 again.
The two older tests, each from empty folders, passed in the same run,
Snowflake ready in 11 seconds. The reading, not seen in a log: with a
directory already there Arti is ready before it has the description of a
bridge it has not used before, and until then it has no bridge to build
a circuit with. A wallet asks again every minute, so in the app this is
"Tor cannot reach its network through the bridges" for up to a minute
after bridges were changed; whether it also shows at every start with
the same bridges is not known. The test now asks again every five
seconds for three minutes, as a wallet would, and prints at which try it
was answered, which will say how long that state lasts. Because the run
stopped there, nothing ran as Windows programs.
On commit `215f5cb` the same run passed: the `offline` level as Linux
and as Windows programs, the three tests of the folder both ways, and
the `bridges` level. In the new test Tor was ready through obfs4 in 15
seconds and answered at the first try; through Snowflake on the same
files it was ready in 4 seconds, refused the first try's two connections
and carried the second try's, 18 seconds after it was ready; through
obfs4 again it was ready in 3 seconds and answered at the first try. So
the way that failed on the phone works on Linux with the folder of its
own, and the state in which Tor is ready and of no use lasted under 18
seconds there, once, with bridges it had not used. In the app that
would be the words about bridges on Home until the next
synchronisation, a minute later; the owner has not seen them on the
phone, where everything works by the owner's word. Nothing is changed
for it; `native/veil_tor/README.md` has it. In the same run the older
test through obfs4 took 64 seconds to be ready, with Arti saying once
that it could not make progress, where it took 19 an hour before; the
tool synchronised a new wallet through obfs4 in 543 seconds. The list
of obfs4 bridges in the two tests still has `212.83.43.95:443`, which
the Tor Project no longer serves: the level passes with it, and it is
to be replaced when the level fails for it (`VEIL_TEST_OBFS4_BRIDGES`
names other lines meanwhile). With that, the bridges before a wallet,
the words for a lost Tor with bridges, and the folder of its own have
passed the owner's run on both systems and work on the phone. Which of
the new screens the owner used there was not said. Hosted CI passed on
both systems, the three tests of the folder as Windows programs there
too, and its Windows job ran the step that has a build with a test-only
feature refused for the first time: all three were. Step 5.3 and the
three changes about bridges were merged on the owner's word. That
completes step 5 of the build plan, hardening.
Next is step 6, the release, in the six parts now listed in the build
plan: what a package owes others, the same build twice, signed
packages, the main network, F-Droid, and the release itself. The owner
was reminded of the licence of the transport program first, as asked,
and of the other things that are the owner's to decide before anything
is published: when Veil may hold real money, the name and the
identifier Android knows the app by, and who holds the key for
releases. The README's status, which still said that there was no app,
says what there is. The owner answered all four at once: the transport
program stays in the package for Android and is handed on under its own
terms; the first release is for the main network, without an audit
before it; the name Veil and the identifier `io.github.xmstarter.veil`
stay; and the key for releases never leaves the owner's machine, where
a script signs with it. They are in `docs/concept.md` under "Decided
for the release", and `docs/development.md` no longer says that hosted
CI is given signing keys. Until the part of this step that brings the
main network, the app and the tool know stagenet only, and the rules
above about real funds in tests and about `veil_cli` stand.
Step 6.1, what a package owes others, is written. Every package of the
app carries the licence texts of what it is built from, in
`app/assets/licences`, and the app shows them under Settings, About
Veil, with its version and the commit it was built from, which
`check.sh` now tells the build. Six files: Veil's own licence; the
texts of the 382 Rust packages in the core, read from each package by a
new crate, `veil_notices`, which asks `cargo metadata` what is in the
core on each of the four systems an app is built for and leaves out
what only builds or tests; those of the wallet library and its sixteen
parts, with the GNU General Public License that the Lesser one of
monero_c and polyseed builds on; those of lyrebird, Go and the sixty Go
packages the program says are in it; the three typefaces; and the
Android libraries, a list by hand. `native/notices.sh` writes them and
with `--check` says whether they are still right, which the `offline`
level asks as Linux programs. The wallet library's and the transport
program's can be checked only where their source is, which in hosted CI
is nowhere. Found while reading for it: the library for Linux is linked
with whatever the machine has of Boost, OpenSSL and the like, as shared
libraries that are in no package, so a package for Linux is not
complete in itself yet; that is for the part about the same build
twice. And on Android the library is not linked with readline, which is
under the GPL and which Monero's dependency build makes: the script
that collects the texts reads the line the library is linked with and
stops at a part it does not know. Nobody who knows licences has looked
at any of this. Tests: eight of the crate, twelve of the app, on a
package that only pretends and on the files as they are.
On commit `fd944d6` the owner's run passed at the `offline` level as
Linux and as Windows programs, the app built there with its commit told
to it. The check of the licence texts ran and held the four files it
could; the wallet library's it left alone, wrongly: it said that the
source archives were not on the machine, where the library had been
built for Windows. The script looked for them with one `ls` over both
source trees, the one for Linux and Windows and the one for Android,
and `ls` fails when one of the two is not there, which on that machine
the Android one is not. In a cloud session both are, so it had passed.
Each tree is looked at by itself now, in the script that asks and in
the one that reads the archives, where the same mistake would have
ended the script without a word. Tried in a cloud session on folders
with one tree only: with the tree for Linux and Windows the file is
checked, with the one for Android alone it is left and said to be,
since only the build for Windows downloads every archive the file is
written from. The owner then ran the check alone on commit `1c9c092`:
the wallet library's file was held against the source there and its
sixteen parts are as kept; the transport program's is left alone on
that machine, where the program was never built. And the owner reported
that on the phone everything works, the APK being the one built from
`fd944d6`; which lines of About were opened was not said. With that,
step 6.1 has passed the owner's run on both systems and on the phone.
Step 6.4, the main network, was taken up next by the owner's word,
before the two parts between. The wallet code never knew one network
from another, and the tests on a private chain have always made wallets
of the main network's kind; what knew stagenet only was the request a
session is started with, the list of public nodes, the app's folder for
its wallet, and its words. Now a start request names the network,
`mainnet` or `stagenet`, with no default, and the core has a list of
public nodes for each (`veil_core::public_nodes`, `candidates`). The app
is built for one network: `--dart-define=VEIL_NETWORK=mainnet`, which
`check.sh` passes when `VEIL_NETWORK=mainnet` stands in front of it, and
stagenet where nothing is said, tests included
(`app/lib/core/network.dart`). Each network's wallet has a folder of its
own (`<data>/mainnet`, `<data>/stagenet`). An app for the main network
says on its first screen and under About that the money is real and
that nobody outside has audited Veil; one for stagenet says what it
always said. On Android a build for trying is an app of its own,
`io.github.xmstarter.veil.stagenet` or `.preview` with a name to match,
so that it stands beside the released app and can never be installed
over it; the plain identifier is for the build the release step signs.
Both were built in a cloud session and their identifiers read back. The
app the owner has on the phone from earlier steps carries the plain
identifier and stagenet coins; it stays as it is until it is removed.
`veil_cli` stays on stagenet. The public nodes for the main network are
the six the `tor` level has used since step 1.2, from monero.fail, each
of another operator; nobody vetted them, monero.fail could not be read
from a cloud session to see whether they are still listed, and which of
them a release carries is the owner's to say (`docs/concept.md`, "Open
decisions"). The `tor` level now goes by the app's own list and has two
new things, both with an empty wallet and no funds: where a wallet made
today begins to scan, which has to lie behind the end of the chain and
not more than a hundred days behind, and every node of the list asked
where it is, failing when fewer than two answer or one is more than ten
blocks behind the furthest. Neither has run. Nothing here has ever
received or sent a payment on the main network.
On commit `312903b` the owner's run passed at the `offline`, `regtest`
and `tor` levels as Linux and as Windows programs. What the `tor` level
showed on the main network, with an empty wallet: a wallet made that day
begins to scan 21,481 blocks before the end of the chain, a little under
thirty days, and the same to within three blocks half an hour later as
a Windows program; it synchronised its last ten blocks in 14 seconds as
a Linux program and in 243 as a Windows one. Of the six public nodes,
three answered in the first run and five in the second, all at the same
height each time. plowsof, HashVault and SupportXMR answered both
times. Rucknium and the node beginning `xmrnodei` did not answer within
twenty seconds the first time and answered within six the second. The
node beginning `moneronk` was said to be unreachable both times, within
four seconds, which is how a service that is not there shows. So a
wallet can count on three of the six and often on five, and one of the
six may be gone; the list is left as it is until the owner says which
nodes a release carries. The owner said it: the node beginning
`moneronk` is taken off and the other five stay. That is in
`docs/concept.md` under "Decided for the release" now.
With the app for the main network built from that commit, `1a3b22a`,
the owner reported from the phone that everything works with real
money, and one fault, with a picture: after Send payment was pressed,
the screen that confirms a payment stood there with "Sending…" and
nothing in its four lines, no address, no amount, no fee, no total.
So a payment has been made through Veil on the main network; how much,
whether one was received as well, and how long the first
synchronisation took was not said. The fault was the core's: its state
named a payment only while it was under review, and from the
confirmation until a node had answered it said "sending" and nothing
else, while the screen draws what the state says. On stagenet and on a
private chain that moment is too short to see; the app's own test of it
handed the screen a state with everything in it, which the core never
gave. Now `SendState::Sending` carries what `Review` carried
(`SendState::confirmed`), through the C interface too
(`tests/fixtures/state-sending.json`). Offline tests hold the change of
the state, the fixture on both sides, and the screen on a wallet that
pretends the way the core now behaves; the scenario on a private chain
checks the state whenever it catches a payment on its way and fails if
it never does in four payments.
On that commit, `fb781ac`, the owner's run passed at the `offline` and
`regtest` levels as Linux and as Windows programs, the scenario with
its new check both ways; so a payment was caught on its way there at
least once on each system and named what was being paid. How often of
the four the log does not say. The owner installed the two apps built
from that commit, the one for the main network and the one for
stagenet, and reported that on the phone everything works; whether the
lines were looked at while a payment was on its way was not said in so
many words. With that, step 6.4 has passed the owner's run on both
systems and on the phone, with real money. Hosted CI passed on both
systems, and steps 6.1 and 6.4 with the fix were merged on the owner's
word. Left of step 6: the same build twice (6.2), signed packages
(6.3), F-Droid (6.5) and the release itself (6.6). The `tor` level has
not run with the list of five nodes.
Step 6.2, the same build twice, is written. `native/twice.sh` builds a
part of a package twice, in two folders that have nothing in common and
with a home for cargo each, and compares the two byte for byte. In a
cloud session, each pair built one after the other on one machine:
the core differed in 19.6 of 24.3 million bytes, for the paths of the
528 source files that can report an error, most of them under cargo's
folder in the home of whoever builds; every optimised build of the core
now names those folders the same to the compiler (`release_build` in
`check.sh`), and the core for Linux and for Android comes out the same.
The transport program came out the same, as before, and the same as the
file in the packages the owner has. The wallet library had the folder
it was built in written into it some 770 times, and the compiler Monero
brings for Android has no option against that, so its script now builds
at one path on every machine, `/srv`, in a view of the folders it makes
for itself (a mount namespace, for an ordinary user through a user
namespace; tried as an ordinary user only as far as the first
download). With the paths the same, the library for Android still
differed in eight bytes, the name of the commit monero_c makes of its
patches, which had the time of the build in it; those commits have one
date now. The library for Windows then differed in six, the time of
linking in its first bytes and a sum that follows from it; the linker is
told to leave the time out, after which the two were linked again and
were the same; they were not built from nothing a second time. For
Linux, Monero's dependency build was tried, so that the library would
need nothing of the system's: its Boost of 2018 does not compile on
Ubuntu 24.04. So the library for Linux stays linked against the
system's libraries, is the same only where those are, and a package for
Linux is still not complete in itself. It was the same in two builds on
the one machine. Found on the way: it looked for Polyseed in the folder
it had been built in, which worked only because that folder was still
there; Polyseed now lies beside it (`libpolyseed.so.2`), is looked for
there, and goes into the app's bundle with it. The app for Android: all
80 files of the package the same, given the same native parts; the
packages differ in their signatures and nowhere else, which the script
checks by where the signature lies. The app for Linux differed in its
own program, 483 bytes that came from the length of the folder's name
(the place to look for libraries was written over the build folder's
afterwards); it is linked with the final place from the start, and all
25 files are the same. Not compared: the app for Windows, which hosted
CI builds, and anything on a second machine. A work folder of the
wallet library built the old way is emptied and built again from
nothing, which `check.sh` notices by `wallet_lib/built-how.txt`: the
owner has to run `./check.sh setup` and `--windows setup` again and
allow the new DLL and `monerod.exe` in the antivirus. The first offline
run of this step failed in one test of `veil_wallet`, not for anything
of the step: a wallet closed and opened again at once was "in use". The
mark that keeps a wallet from being opened twice is a lock that goes
with the open file, and a program that is being started holds the open
files of the one that starts it for a moment; another test was starting
a program just then. A new test starts programs while a mark is taken
and let go two thousand times and failed within the first hundred
every time; the mark is now asked for again for half a second before
a wallet is refused. It had not been seen before in any run.
Tried in a cloud session with all of that: the `offline` level, the
lint for Windows, and `./check.sh --android offline`; they pass. What
that session built, on Ubuntu 24.04 with its gcc 13.3.0 and its
cross compiler for Windows of the same release, for another machine's
builds of the same commit to be held against (the first sixteen
characters of each SHA-256, which `build.sh` now prints): the wallet
library for Android `e41051ed8baf5e38`, for Windows `c066ba144ef8129b`,
for Linux `f5bbe2c8fc8bb5a3` with Polyseed `93c8dd53fb487964`, and the
transport program `ba57d65aba48a697`.
On that commit, `d39e09f`, the owner built the library again for Linux
and for Windows, which was the first time anything of Veil was built on
two machines and compared. The build's view of the folders worked there
as an ordinary user, at the first try. The run passed at the `offline`
and `regtest` levels as Linux programs and at the `regtest` level as
Windows programs, and the owner reported that on the phone everything
works with the two apps built from that commit. Two things did not come
out as hoped. The sums: Polyseed for Linux was the same file on both
machines; the library for Linux was not (`2864b08445cd6b99` there), and
of another size; the library for Windows was of the same size, 32,185,791
bytes, with another sum (`c8e9b13b1fdd76e2` there). For Linux the cause
was in the owner's log: Monero's build compiles for the processor it
runs on unless told otherwise (`-march=native`), and RandomX inside it
does too. The cloud session's library had some 3,400 instructions of
AVX-512 in it. That was a fault of a package for Linux and not only a
difference: such a library can end with an illegal instruction on a
processor older than its builder's. `build.sh` now says `ARCH=default`,
as Monero's dependency build always did for Windows and Android; built
that way in a cloud session the library has none of those instructions,
the offline level passes with it, and two builds in two folders are the
same (`db59d3709be0fed0`). The script also fixes the language and the
time zone of a build and switches off the compiler cache Monero's
dependency build brings, none of which was seen to matter: of 1,678
compilations of the two Android builds two had come from that cache.
For Windows the owner sent the file, and the two differed in sixteen
bytes of thirty-two million: the nine characters of the name of
Monero's commit, in two places, and the sum over the file. The cloud
session's machine is set to sign its commits, so the commits the build
makes of monero_c's patches were signed there and had another name. The
build now reads none of the machine's settings for git but those for
the network (`GIT_CONFIG_GLOBAL`), makes the owner's commit
(`1429b158a`), and the library for Windows built from nothing in a cloud
session is the owner's file byte for byte, `c8e9b13b1fdd76e2`. That is
the first part of a package seen to be the same on two machines, with
Polyseed.
The other thing: the `offline` level as Windows programs failed, the
test program of `veil_core` ended with status 116 after its first
eleven tests, for the second time (the first was at step 4.2, at the
`regtest` level). The same tests with the `regtest` feature passed
minutes later in the same run, all sixty-four. The diagnosis written
after the first time did not run: it was called at the `regtest` level
only, and at the `offline` level cargo goes on after a program that
fails and ends with 101 whatever happened. Now that level reads what
cargo prints for such an ending (`tests_of_the_workspace`,
`odd_endings` in `check.sh`), and the diagnosis first asks Windows what
it recorded about programs that ended badly (`what_windows_recorded`),
then runs the tests again one at a time; tried on the owner's own log
with stand-ins for cargo and for PowerShell only. The owner put that
question to Windows by hand, and its record names both endings: a
damaged heap (`0xC0000374`, whose last byte is 116), reported from
`ntdll.dll`, in the test program's first second, on 25 and on 26
November. So it was never the file share. The cause was then read in
the code and has not been seen at work: Veil's own patch for paths on
Windows (`monero/0004`) put its setting, a new locale for the program
and for Boost's reading of paths, where the library sets itself up on
its first call, behind the library's check for "already done", which
has no lock. Threads that make their first call together each pass the
check, each puts a new locale in place of the one before, and Boost
1.69 keeps that locale without a lock, so one is destroyed while other
threads read paths with it. A test program makes its first calls from
as many threads as the machine has processors; the app has one thread
that calls the library, so this is not a fault the app can meet as it
is built. The patch now makes the setting up happen once, whoever asks
(a local static, which the compiler guards), and
`the_first_calls_into_the_library_may_come_at_once` in `veil_wallet`
makes the first call from sixteen threads at once in eight processes.
On Linux it passes with either library, since nothing of this is
compiled there. What would have shown the cause: that test as a Windows
program failing on the library built before the change. The owner ran
it there, thirty processes of sixteen threads, and it passed. So the
fault in the patch is real as read and is put right, and that it was
what damaged the heap is not shown; the cause of the two endings is
open. The six endings of `veil.exe` in the same
record, "in a library that was unloaded", are of programs built on 23
November, before the library was kept loaded for good, and Windows
writes such a record again whenever it looks at it again. With all of
that the libraries built in a cloud session, for the owner's to be held
against, are: for Linux `2815398e3e401946` with Polyseed
`93c8dd53fb487964`, for Windows `3a33f0d609df79d4`, for Android
`ffdf870ca1abd41e`. The one for Android was built from nothing; the
other two were built from nothing with the patch as it was and then had
the changed patch applied and what it touches compiled again. The
`offline` level, the lint for Windows and `./check.sh --android offline`
pass with them. `built-how.txt` names the new way, so the owner has to
run both setups once more and allow the new DLL and `monerod.exe` in
the antivirus. The library for Linux is expected to differ there as
long as the distribution's packages do; nobody has compared those.
On that commit, `bc6c898`, the owner built both libraries from nothing
and ran `accept.sh`. All three files are the cloud session's, byte for
byte: the library for Windows, the library for Linux, which says that
the two machines had the same packages of Ubuntu 24.04 that day, and
Polyseed. The run passed at the `offline` and `regtest` levels as Linux
and as Windows programs, the new test of the first calls among them
both ways, and the owner reported that on the phone everything works
with the two apps built from that commit, whose library for Android is
the rebuilt one. With that, step 6.2 has passed the owner's run on both
systems and on the phone. What stays open from it: the damaged heap,
which has happened twice in some fifty runs as Windows programs and
never in the app; if it comes back, `check.sh` prints what Windows
recorded, and the next thing to ask of the owner's machine is a dump of
the program (Windows Error Reporting's `LocalDumps`), which would name
the place. The test can be run for longer and with more threads
(`VEIL_FIRST_CALL_ROUNDS`, `VEIL_FIRST_CALL_THREADS`) against a library
built before the change, which a cloud session can build or has from
the owner (`c8e9b13b1fdd76e2`); that has not been done. Not compared on
two machines: the core, the transport program, the apps. Hosted CI
passed on both systems, and step 6.2 was merged on the owner's word.
Left of step 6: signed packages (6.3), F-Droid (6.5) and the release
itself (6.6).
Step 6.3, signed packages, is written. A release for Android is built
in one place and signed in another. `VEIL_NETWORK=mainnet ./check.sh
--android release` builds the app under its plain identifier,
`io.github.xmstarter.veil`, and its plain name, from a checkout without
changes, and leaves `target/packages/veil-<version>-<commit>-unsigned.apk`:
the package with the signature of the building machine's own key taken
off again, which is the same file for everybody who builds the commit
and which no phone installs. `native/release.sh` is for the owner's
machine: `key` makes the key for releases once, a file outside the
checkout (4096-bit RSA in a PKCS12 file, `~/veil-release-key`) with a
password that is typed and kept nowhere, and prints the checksum of its
certificate; `sign` refuses anything that is not a release, has
Android's `apksigner` sign (schemes 2 and 3, as Android verifies since
version 7), and keeps the result only if the signature holds, the key
is the one `native/release-key.sha256` names, and the package is the
one it was given but for the signature. `compare` and `who` are for
anybody: whether two packages are the same but for their signatures,
and who signed one. The tools are Ubuntu's own packages (`apksigner`,
`aapt`), so nothing has to come from Google's servers, which did not
serve the owner's machine once. Seen on the way: the signing tool puts
up to 4095 empty bytes after a package's last file, which the
comparison allows for and nothing else; and the tool of 2025 in
Android's kit moves the files of a package about unless told not to
(`--alignment-preserved`), which the one of 2021 that Ubuntu packages
neither does nor knows, so the script says it where the tool knows it
and looks at the result either way. Tried in a cloud session with a
throwaway key in a scratch folder: making a key, its refusals (a short
password, two that differ, a key that is there already), signing, a
wrong password, a package that is a build for trying, a key that is not
the recorded one, and the comparisons; the release package built twice
from one commit was the same file; signed with either tool the result
verifies and is the same but for the signature. Not done, and not to be
done in a cloud session: the real key. Not seen: a signed package on a
phone. The app the owner has on the phone from the earliest steps
carries the plain identifier with a cloud session's key and stagenet
coins; Android will not take the release over it, so it has to be
removed first. Nothing signs a package for the desktop, and what a
first release has for the desktop is an open decision in the concept.
On that commit, `10eaa7a`, the owner made the key for releases on the
owner's own machine, signed the release package a cloud session had
built from the commit, and sent what `release.sh compare` said of the
two: the signed package is the unsigned one but for the signature, and
the unsigned one has the checksum the cloud session's had
(`4222057fafe56fca`). The certificate of the key is in
`native/release-key.sha256` (`82ab766ac1dfaf80`), so `sign` now refuses
any other key. The owner's run passed at the `offline` level as Linux
and as Windows programs, the test of the comparison among them both
ways, and the owner reported that on the phone everything works with
the signed package; what was asked for was that it installs, after the
earliest app under the same identifier was removed, and opens under the
name Veil. With that, step 6.3 has passed the owner's run on both
systems and on the phone. That signed package is of a commit that is no
release; it is on the owner's machine and phone and was sent to nobody.
The owner was told to copy the key to something that is not connected
to anything; whether that was done is the owner's to know. Still as it
was: the package was built by a cloud session and by nobody else, since
the owner's machine has not built for Android; before a release is
published, somebody other than that session builds the commit and the
checksums of the unsigned packages are held against each other.
Hosted CI passed on both systems, the test of the comparison running on
Windows itself there for the first time, and step 6.3 was merged on the
owner's word. Left of step 6: F-Droid (6.5) and the release itself
(6.6). The owner was told what each takes: the submission to F-Droid is
a merge request on GitLab that a cloud session cannot make, so it is
prepared here and made by the owner; and a release for Windows could be
built by hosted CI for the main network, started by hand, if the owner
takes that nobody can build it a second time to compare. Which systems
the first release is for is the owner's to say and has not been said.
The owner said it: F-Droid is left out, and the release is made for
Android first and for Windows after it. Step 6.6, the release, is begun
for Android. Written so far, and nothing published: `SECURITY.md`, which
sends a finding through GitHub's private report for the repository, a
setting the owner has to switch on; the README's status and a "Download"
section with the certificate of the key for releases; `docs/releases.md`
with an entry for 0.1.0 that says it is not released yet; and the order
a release is made in (`docs/development.md`, "Making a release"): the
commit on `main`, the owner's run on it with the `tor` level, the
package built on two machines, the signature, the comparison, a phone,
the releases page, the record. The version stays 0.1.0, number 1, which
is also what the signed package of step 6.3 on the owner's phone calls
itself, so the release installs over it. Not done: every step of that
order. Open before publishing, each the owner's: who builds the package
besides a cloud session, and whether somebody who knows licences is
asked first, which the owner had decided to do before a release.
Those documents were merged on the owner's word, and the owner switched
the private report on. No CI ran for that pull request, as none does for
a change of documents only; its code is the code of step 6.3, which CI
had passed. On the commit that made, `11e4a6d`, the owner's run passed
at the `offline`, `regtest` and `tor` levels as Linux and as Windows
programs. The `tor` level ran with the list of five nodes for the first
time: as Linux programs four of the five answered, all at one height,
and the node of plowsof did not within twenty seconds, twice; as Windows
programs all five did. A wallet made that day begins to scan 21,530
blocks before the end of the chain. The owner then decided three things.
The release goes out as it is, without anybody who knows licences having
looked, and says so. It is for Android only; Windows is put off, with no
date, and the documents say that. And the release is built a second time
on GitHub: the owner asked whether that gets the account banned, was
told that nobody can promise it does not, that the terms allow
compiling, that the Monero project builds there, and that the earlier
suspension followed a connection to Tor, and chose it. So
`.github/workflows/release.yml` is new: started by hand, or by a pull
request that changes that file, it runs `./check.sh --android setup` and
`VEIL_NETWORK=mainnet ./check.sh --android release` on GitHub's Ubuntu
and prints the checksum of the unsigned package; `check.sh` lets those
two levels run on a CI runner with `--android` and refuses them without.
Nothing of it has run yet. Because `check.sh` changes, the release is
built from the commit this makes on `main`, not from `11e4a6d`, and the
owner's run is made again on that commit. The unsigned package of
`11e4a6d` that a cloud session built and sent (`5003838b2e6f7f8f`) is
therefore not the release and is not to be signed.
The workflow ran for the first time on that pull request and passed, in
sixteen minutes, with the build's view of the folders working on
GitHub's machine. Its package was not the cloud session's. A cloud
session then built the commit that run had built, the pull request's
merge with `main`, and of the 80 files of the two packages 78 were the
same byte for byte, the core and the app's own code among them; no
machine but a cloud session had built either before. The two that
differed, and why, each read from the two files and from the run's log:
the wallet library, in fifteen thousand bytes of tables and in where
everything after them lies, because GitHub's machines have `flex` and
unbound's build, inside Monero's dependency build, makes the reader of
its settings file anew where it finds flex; and the transport program,
in sixty bytes, two marks Go makes from the command the C compiler is
called by, which is a path under the builder's home. `wallet_lib/build.sh`
now says that there is no flex (`LEX=:`), and with flex installed in a
cloud session the library built from nothing that way is the one built
without it (`ffdf870ca1abd41e`); `built-how.txt` is not changed for it,
since a library built on a machine without flex is the same library,
and the owner's has none, or the library for Windows would not have
been the same file there. `transports/build.sh` builds without the
marks (`-buildid=`), which makes the transport program another file
than the one in every package so far (`d86de391d03a7d16` where it was
`ba57d65aba48a697`), the same code without two notes; it came out the
same with the compiler under two different paths. That file has not
been on a phone. The workflow now prints the checksum of each file in
the package. With the two changes the workflow ran again on the pull
request, and its package is the cloud session's of the same commit,
byte for byte (`76b606f689196bc4`), all 80 files, the wallet library
`ffdf870ca1abd41e` on GitHub's machine too. That is the first package
of Veil built by two machines that have nothing to do with each other
and found the same. Hosted CI passed on both systems, and the pull
request was merged on the owner's word, given beforehand for the case
that every check passed. The commit that made on `main`, `981c6a6`, is
the one the release is to be built from; a cloud session's unsigned
package of it has the checksum
`623396eccc7056ffe01498a0cca968b6775c0796b7965b849f3e7059e3f4b47b`.
The owner started the workflow `release` on `main`, and hosted CI's
package of `981c6a6` has that checksum, all 80 files the same. The
owner's run passed at the `offline`, `regtest` and `tor` levels as Linux
and as Windows programs, on commit `4da75aa`, which is `981c6a6` with
these notes changed and nothing else. At the `tor` level all five public
nodes answered both times, at one height each time, and the node of
plowsof once did not within twenty seconds as the first node a new
wallet asked, as Windows programs, and the wallet went on to the next.
The owner signed that package with the key for releases and sent the
signed file. Held against the unsigned package in a cloud session, it
is the same but for the signature, and it is signed by the recorded
key; its checksum is
`3a03aee92cc67644a430ad748fa7da4cb3bb9ac46e65d55593fe6363c0e2ab55`. The
owner reported that on the phone everything works with it and that
bridges are fine; which bridges, and what else was tried, was not said.
A cloud session may not create a release on GitHub (the request is
refused for this kind of session), so the owner makes the release page
by hand from a text prepared here: tag `v0.1.0` on `981c6a6`, the signed
file attached. The owner published it on 27 November 2026: Veil 0.1.0
for Android, <https://github.com/XMStarter/veil-wallet/releases/tag/v0.1.0>.
Read back from GitHub: the tag `v0.1.0` stands on `981c6a6`, the file
on the page has the checksum of the signed package, and the page's text
is the one prepared. `docs/releases.md` has the entry, with how each
step of the order was met. That completes step 6.6 for Android and,
with F-Droid left out, step 6 of the build plan but for a release for
Windows, which the owner has put off without a date. A release cannot
be taken back; a fault in 0.1.0 is put right by a 0.1.1, whose number
after the `+` in `app/pubspec.yaml` has to be higher than 1. Open, and
nobody's task yet: an audit from outside, somebody who knows licences,
a release for Windows and a package for Linux that is complete in
itself, the damaged heap seen twice as Windows programs, and the bridge
in the tests' list that the Tor Project no longer serves.
After the release the owner decided, on 29 November 2026, what the work
on the next release goes by, in three messages of one day. First: the
desktop and the version for stagenet are given up for now, the desktop
because it takes too much and stagenet because it works unreliably, and
the work goes into Veil for Android on the main network. Then: work for
stagenet stops altogether, one package is meant, and the step that has a
build with a test-only feature refused goes into the build for Android.
Last, and this is what holds: the app for the desktop, for Linux and
for Windows, and everything for stagenet are no longer developed;
nothing is taken out of the code; and the tests are not touched unless
they are about the desktop directly. `docs/concept.md` has it under
"Decided after the first release", with what stays: the tests as Linux
programs, which is where the core is tested at all, the network of an
app having to be said when it is built, and no real funds in tests.
What was changed for it, in three commits. `accept.sh` runs the checks
as Linux programs and nothing else unless `--windows` or `--app` is
given (tried in a cloud session against a stand-in for `check.sh`).
`native.yml` has its Linux job only, which has not run since the
change. `--android app` refuses unless `VEIL_NETWORK=mainnet` stands in
front, so the one package to try on the phone is "Veil preview", beside
the released app, and a payment tried there is made with real coins;
`twice.sh` says the main network for the package it builds twice. The
`bridges` level ends with a new test of the core,
`a_new_wallet_synchronises_through_bridges` in
`veil_core/tests/network.rs`: an empty wallet on the main network
through the four obfs4 lines, going through the public nodes up to three
times; the `tor` level leaves that test out by its name. It compiles and
has not run: it needs Tor. The command-line tool's test that the level
ended with before is kept and is run, with the tool's other test on
stagenet, by the `stagenet` level, which no run asks for. The second of
the three commits had deleted those two tests and that level; the
owner's last word came after it, and the third commit brought them back
as they were, the level now running both. And the step that has a build
with a test-only feature refused (`no_test_features_in_a_release`),
which ran only after a build of the core for the desktop and so had left
hosted CI with the Windows job, now runs for whatever the level builds
for: in `--android offline`, which hosted CI runs on every pull request,
and in `--android app` and `release` before the libraries are put into
the package. In a cloud session `./check.sh --android offline` passed
with it, all three builds refused for the reason they should be, and the
core's library was the same file byte for byte when built again
afterwards; `--android app` was tried only as far as its refusal without
the main network, since the wallet library for Android was not built in
that session, so a package built with the new step has not been seen.
The `offline` level passed on all three commits there without the wallet
library and without Flutter, so the Rust code only. Not changed, and
about the desktop directly, so the owner's word allows changing it and
does not ask for it: the `offline` level still builds the app for Linux
where Flutter is, for stagenet where nothing is said. `--windows` does
what it did, and the code for Windows is no longer compiled by anything,
so it may stop compiling unseen. What the release after 0.1.0 contains
has not been said: nothing on this branch changes the app itself.
After that, by the owner's word, the first screen of the app, on a
branch of its own on top of that one and not pushed. The owner took the
warning about real money off the first screen of an app for the main
network; the same words stay under About Veil and nowhere else in the
app (`NetworkNotice`, `underAbout`), and `docs/concept.md` says under
"Decided after the first release" that the app then tells nobody any of
it before a wallet exists. An app for stagenet says what it said. And
the logo is larger: `app/lib/widgets/veil_logo.dart` shows only the part
of the picture with the drawing and the wordmark, cut out when it is
drawn and not in the file, and never larger than the picture has pixels
for, so that nothing is stretched. The picture is 1280 by 859 and that
part 450 by 548, so on the owner's phone, 1080 pixels across, the
drawing is a third larger than it was and takes about half the width;
the owner asked for larger without a loss of quality, and a logo larger
than that needs a larger picture, which there is not. The logo's small
words, twelve pixels high in the picture, are set as text in the
interface typeface. In the light theme the picture's white is made one
with the screen's ground; in the dark theme the logo stands on a white
card. The logo gives way where a screen is low or the type large; an
app for the main network shows nothing pushed out down to 320 by 480
with type at twice its size, and an app for stagenet, with its notice,
still overflows there by a little at one and a half, where it overflowed
by much more before. Tests on the wallet that only pretends hold all of
it, and the app's checks pass in a cloud session, where the screen was
also drawn as a phone of 1080 by 2340 pixels shows it. It has not been
on a phone. Seen on the way and not changed: with type at 1.6 times its
size the second button's two lines touch its frame.
After that, by the owner's word, dollars on the wallet's page, on a
branch of its own that also holds the two before it. First the display:
under the balance and under each payment, in the muted type, what it is
worth in US dollars at one price, today's, hidden with the other
amounts and absent without a price (`app/lib/core/fiat.dart`, in whole
numbers). Then the price itself. The owner was told that CoinMarketCap
needs a key, which can be in no open and reproducible build, and named
three sources and their order instead: Kraken's ticker, CoinGecko as
the second, and the middle price of XMR's perpetual contract on
Hyperliquid as the last resort. None is an onion service, so this is
the first thing in Veil that leaves the Tor network: through an exit
relay, with TLS to the host. `veil_tor/src/outside.rs` holds the three
hosts and requests and nothing else can name one; `veil_core/src/
prices.rs` asks on a thread of its own, at once and every ten minutes,
the next source only where the one before gave no price, and shows a
price for an hour at most; the state carries it across the C interface
(`usd_price`, `prices` in a start request, the command `set_prices`).
It is off unless the user switches it on under Settings, "Prices in
dollars", where what it means is said on the same screen; that is the
concept's rule for fiat rates, which the owner did not change. One
package came with it, `webpki-roots`, Mozilla's list of certificate
authorities, and the licence texts were written again. Tried in a cloud
session: the client spoke to all three hosts directly, without Tor,
through that session's gateway, which shows a certificate of its own;
with the gateway trusted for a throwaway test all three answered and
named a price, about 420 dollars, and with the compiled-in authorities
the gateway's certificate was refused, as it has to be. Kraken and
CoinGecko stand behind Cloudflare, and CoinGecko answers 403 to a
request that names no sender, so the request names one, the same for
everybody. Not known, and not to be found out in a cloud session: what
the three answer to a Tor exit relay. The `tor` level has a new test
for it, `the_price_of_xmr_is_asked_through_tor`, which says what each
answered and fails only when none names a price. Offline tests stand a
few lines on loopback in each source's place and need no wallet
library: the order, a source passed over, nobody asked while prices are
off or Tor is not ready, a price that is not renewed taken back, and
both readers on made-up input.
Those three were merged on the owner's word, each after hosted CI had
passed on it: `main` is `b572f5f`. In a cloud session the offline level
passed on that tree with the wallet library built there, which was once
more the same file as on the owner's machine (`2815398e3e401946`), and
with Flutter; `./check.sh --android offline` passed; and "Veil preview"
was built from it and sent. The owner's run and the phone were asked
for after the merge, by the owner's word; nothing of them has been
reported but one thing from the phone: Home said "Synchronising" for a
long time and no number of blocks appeared. How long, whether the
wallet was new or restored, and whether prices were on was not said.
Read in the code: Home says "Synchronising" and no number while a
synchronisation is under way and nothing of it has been scanned, and
the first report of progress came with the first blocks. On the main
network the first batch of blocks is tens of megabytes by a rough
reckoning, not measured, and over Tor that is minutes; on stagenet and
on a private chain it is nothing, which is why it was never seen. So
the reading is that nothing hung, and it is not shown: nothing in the
three merged changes was found that holds a synchronisation up, the
price being asked on a thread of its own, and that is from reading
only. What is changed for it, on the session's branch, restarted from
`main`: the wallet says where it stands as soon as the node has said
where the chain ends (`Wallet::refresh_told`, `Core::
continue_sync_told`), the state carries it (`sync_ahead`), and Home
says three steps apart: "connecting to a node" until one has answered,
"so many blocks left" from then on, before the first blocks have come,
and "synchronising" when it is level. What a report of progress means
is left as it was: blocks of this synchronisation were scanned. With
the wallet library and a fake node the new test passes
(`how_far_there_is_to_go_is_said_before_the_first_blocks_have_come`).
Not run: the tests on a private chain, which a cloud session does not
run.
The owner then sent the log of a run made before that change, on
`main` at `b572f5f`: the `offline`, `regtest`, `tor` and `bridges`
levels passed as Linux programs, which is the owner's run for the three
merged changes as far as the machine goes. What it showed that was not
known. The price of XMR through the real Tor: all three sources named
one at the first try, Kraken 417.05 dollars in five seconds, CoinGecko
421.54 in two, Hyperliquid 418.295 in three, so neither of the two
behind Cloudflare turned that exit relay away, once. The new test of
the `bridges` level: Tor was ready through the four obfs4 lines in 12
seconds, the node of plowsof could not be reached within twenty, the
node of Rucknium said its height 21 seconds later, and the empty wallet
was level 44 seconds after that, 99 seconds after Tor had started. The
other test of that level on the same files: obfs4 ready in 30 seconds,
Snowflake ready in 3 and answered at its second try after 16, obfs4
again ready in 4. At the `tor` level a new wallet's first node, again
plowsof, could not be reached within twenty seconds and the wallet went
on to Rucknium; its last ten blocks took 34 seconds; a wallet made that
day begins 21,535 blocks before the end of the chain; and four of the
five public nodes answered, all at one height, SupportXMR not within
twenty seconds. On a private chain all 75 tests of `veil_core` passed,
the long scan among them, and the session's test of a price with the
wallet library. The steps that have a build with a test-only feature
refused ran after the app for Linux was built: all three refused. The
licence texts were held against the source there, the wallet library's
sixteen parts included. Not in that log, and still asked for: the phone.
The run on the branch with the change to what a synchronisation says
came next: on commit `9016c0d` the `offline` and `regtest` levels
passed as Linux programs. Both new tests passed, the one of the session
and the one of the C interface, at both levels, and so did all 77 tests
of `veil_core` on a private chain, the long scan among them. The
offline tests of `veil_core` took 90 seconds there where they took 62
in the run before, and 88 where they took 65 in a cloud session; the
new test of the session takes 20 seconds by itself, and why the whole
takes that much longer was not looked into. With that the change has
passed the owner's run on the machine; the phone has not said which of
the three lines it shows. From the phone the owner reported one more
thing: after the button is pressed where a password was typed, to open
the wallet or to switch the fingerprint on, the app waits twenty
seconds or more while a synchronisation is under way; without one it
was not looked at. Read in the code, not measured: a command that needs
the session's thread waits for the batch of blocks the library is
downloading, up to a thousand blocks in one request on the main
network, since a stop is honoured only between batches. The owner asked
for proposals only, for that and for a faster synchronisation, and then
chose among them: what needs no change to the wallet library. Read in
the library for it, at the pinned commit: a stop is honoured only when
the batch being downloaded has arrived, and that batch is then dropped
unread (`wallet2::refresh`), so each stop costs a batch; the session
stopped every two minutes to save, and after each stop pointed the
wallet at its node anew, which made the library connect again, twice,
and ask everything a synchronisation begins with over again. A node
that says nothing more is waited for for three and a half minutes
(`rpc_timeout`), a node that does not take a connection for twenty
seconds, and the nodes were tried one after the other. None of that
was measured on the phone. What is changed, on commit `b79bbba`: the
session saves every ten minutes of a scan; a synchronisation continued
within half a minute keeps its connection; the sync listener counts
what comes back and can close its connections (`veil_tor::Flow`), and
the core closes them when nothing has come for forty seconds and
nothing was scanned either, so that the next node takes over; before
the first synchronisation of a session and after one that failed, all
nodes are asked at once whether they are there, by a connection through
Tor closed again with nothing sent, and the list begins with the first
in it that is (`Core::first_to_answer`); and the node that carried the
last synchronisation is kept in the wallet as a note and is the first
of the next session. All five public nodes therefore see a connection
when a wallet is opened, where only those tried in turn did; the
concept and the audit document say so. Not done, by the owner's choice:
a new wallet beginning two days back and not a month, and smaller
batches, which needs a patch to the library and is what would shorten
the wait after a password. Offline tests against fake nodes hold each
change, and the one of the kept connection fails without it. One older
test, `a_send_asked_for_during_a_synchronisation_waits_for_its_end`,
had passed only because pointing anew took long enough for its next
command to arrive first; it now says what it is about, that a send
fails in the same change of the state as the synchronisation it waited
for. In a cloud session the `offline` level passed with the wallet
library and Flutter, 81 tests of `veil_core` in 97 seconds, and
`./check.sh --android offline` passed. Not run: anything on a private
chain, where the scenario has a new end (a new session begins with the
node on record) that compiles and nothing more, and where the long scan
is stopped again and again and now goes on each time without pointing
anew; and the `tor` level, which has a new test,
`how_fast_each_public_node_serves_blocks`: each public node timed over
the same six hundred blocks on a Tor of its own, and all of them asked
at once first. It prints numbers and fails only when no node serves;
whether a node should be chosen by its speed waits for them. "Veil
preview" was built from `b79bbba` for the phone
(`e8597f0428826b6e`), the first package built with the step that has a
build with a test-only feature refused: all three were. It has not
been on a phone. What forty seconds of silence and the asking at once
do with real nodes is not known until the phone or the `tor` level
shows it.
The same day, by the owner's word and in another session, the journal,
on a branch of its own (`claude/happy-noether-acsop3`). The wallet's page
listed the latest twenty payments and nothing led to the ones before
them. The owner was shown the screens as pictures first and decided:
Home shows the latest five, and a line under them, there only where the
wallet has more, leads to a screen with all of them, newest first,
under the month each was made in (`app/lib/screens/journal_screen.dart`;
both screens draw a payment with `app/lib/widgets/activity_row.dart`).
In those two lists an amount is written with eight decimal places at
most, to the nearest, with no zeros added and `1.00` keeping its two
places, and exactly where it would otherwise read as nothing
(`app/lib/core/amount.dart`, in whole numbers); the balance stays exact,
which the owner said in so many words, and so does Send. The journal
changes with the wallet while it is open, says when it may be behind
and when a payment in doubt may be missing from it, hides amounts with
Home, and locks with the rest. Decided with it: a screen for one
payment, with its fee and its transaction identifier, is a second step
and is not written; no filter and no search; and nothing is done for
restoring the journal from the chain, which a restored wallet does by
itself with the scan that finds its balance (`docs/concept.md`,
"Decided after the first release", says what comes back and what does
not, and what of that no test of Veil's shows). Only the app changed:
neither the core, nor the wallet library, nor the Kotlin side. The
whole history crosses from the core with every change of the state;
that was not measured and not changed. Fourteen tests on the wallet
that only pretends and one on made-up amounts hold it, a journal of
fifteen hundred payments among them, and the screens were drawn as a
phone of 360 by 780 shows them, in both languages and both themes. The
owner's last word before the code was written confirmed how the
rounding was understood and that the balance stays exact; it did not
say "write it", and the code was written on that. Tried in a cloud
session: the `offline` level, in which every step passed, the app's 206
tests among them, except the last, the app's build for Linux, which
could not be made there: the session has no GTK to build against and
its package sources offer none. That step is the desktop app's, and the
app for the desktop is no longer developed. No app for Android was
built with this, so it has not been on a phone. A build was tried in
that session and did not get past its first step: Ubuntu's package
servers (`archive.ubuntu.com`, `security.ubuntu.com`) answered it with
503, a timeout on the session's gateway, so the packages `--android
setup` installs could not be had; Canonical's mirror answered, and the
session's rules did not allow pointing the package lists at it.
The owner then asked for the second step while the build waited: the
screen of one payment (`app/lib/screens/payment_screen.dart`), which a
row on Home or in the journal leads to. It shows what the core reports
about the payment and nothing else: the amount to its last place, when,
the state, the network fee of a payment that went out, the number of
the address a payment came to, the block, and the identifier of the
transaction, in groups of four like an address, with a button that
copies it for a minute, as an address is copied. No payee, since the
core reports none, and no total of amount and fee, since the interface
adds no money up. Two things on it the owner had not seen in the
pictures: a notice that a website asked about the identifier learns
which transaction the asker is interested in, and that with amounts
hidden the amount, its dollars and the fee are not shown there either.
It follows the wallet while it is open and finds its payment again by
identifier, direction, amount and addresses, because one transaction
that pays two of the wallet's addresses is two entries of the history.
Ten tests on the wallet that only pretends hold it, and the `offline`
level in a cloud session went as before: every step passed, the app's
216 tests among them, but the app's build for Linux, for want of GTK.
The owner said that no app is to be built before the owner approves it,
so none was, and neither step has been on a phone.
Hosted CI passed on that pull request, 34, and it was merged on the
owner's word: `main` is `b4c78e3`. The session of the faster
synchronisation learned of it from the other session's hand-over only
after it had built "Veil preview" from `b79bbba` and told the owner,
wrongly, that the package had the journal in it: its branch stood on
the `main` before. `main` was then merged into that branch, with
conflicts in three documents and none in code, both sides kept. On the
merge, `969556f`, the `offline` level passed in a cloud session with
the wallet library and Flutter, the app's 216 tests and its build for
Linux among them, `./check.sh --android offline` passed, and "Veil
preview" was built again, by the owner's approval of a build for
trying (`10bb2a9cf935ae65`): the first package with the journal, the
screen of one payment, the three steps a synchronisation says, and the
changes for a faster synchronisation together. The package of
`b79bbba` is to be left aside. Nothing of `969556f` has been on a
phone, on a private chain or at the `tor` level.
Three things were then changed on the owner's word, with no package
built, which the owner said to leave. The node a wallet synchronised
with is no longer kept from one session to the next. The session had
told the owner that the list of nodes is tried as written, so that its
first node cost every opening twenty seconds when it was down; that is
so for the tests of the `tor` level only. The app puts the list in a
random order each time (`candidates`), which the concept said and the
session's change had taken out of it. Kept across sessions, one
operator would have seen a wallet session after session, and with all
nodes asked at once there was little time left to save by it. A wallet
that was opened with the package of `969556f` has the note
`veil.sync_node` in its data file; nothing reads it any more. The
notice on the screen of one payment now says first that looking at a
payment in the wallet tells nobody anything about it, and then that a
block explorer learns which transaction the user is interested in only
if the user copies the identifier there; the owner found the first
wording unclear. And the owner said that fees are not to be recorded as
entries of their own, and did not say what was seen. Nothing in the
app lists a fee as an entry. What the session found that fits: the
wallet library reports a transaction that paid nobody but the wallet
itself as having gone out with an amount of nothing wherever the wallet
that looks at it did not make it, after a restore or with the same
wallet in another app (`transaction_history.cpp`: what went in, less
the change, less the fee), and such an entry stood in the lists as
"Sent 0.00" with nothing to it but its fee. Home and the journal leave
those out now (`paymentsListed` in `app/lib/widgets/activity_row.dart`),
and the journal counts what it lists. The fee still comes off the
balance, and no entry accounts for it. That this is what the owner
meant is the session's reading and waits for the owner's word; the
line "Network fee" on the screen of one payment is left as it was. In a
cloud session the `offline` level passed on these changes, 80 tests of
`veil_core` and 217 of the app, and `./check.sh --android offline`
passed. Not run: anything on a private chain or at the `tor` level, and
no package was built.
On 1 December 2026 the owner confirmed that reading of the fees, chose
a week for where a new wallet begins, and said no, for now, to choosing
a node or a Tor circuit by speed, to smaller batches and to
synchronising a locked wallet (`docs/concept.md`, "A new wallet begins
a week back"). The library starts a new wallet a month before where it
reckons from the date that the chain ends and writes that into the keys
file once; on the main network `Wallet::create` now moves it a week
back and has the library write the keys file again under the same
password, as a new password does, keeping the month if that fails.
Restoring and stagenet are as they were. The offline test of the start
height holds that the new wallet begins twenty-three days, plus the age
of the date inside its phrase, after a restore from that phrase, to
within a day, and keeps that on disk; without the week it fails (21,716
blocks apart where 38,275 were expected). The `tor` level fails when a
wallet made that day begins more than two weeks back. In a cloud session
the `offline` level passed with the wallet library, which came out the
same file as before (`2815398e3e401946`); without Flutter, so the app's
steps did not run, and the app did not change. "Veil preview" was built
from that commit by the owner's word, twice, the second time from a
clean build of the app; the two packages hold the same files byte for
byte but for the signature (`7693bd5e9f17bf72`, `5ebd2c69a7f5432d`).
On that commit, `0475259`, the owner's run passed at the `offline`,
`regtest` and `tor` levels as Linux programs: 84 tests of `veil_core` on
a private chain, the new end of the scenario among them, and the week
on the main network: a wallet made that day begins 4,964 blocks before
the chain's end, a little under seven days. The new test of the nodes'
speed, each over the same 600 blocks with the wallet scanning them,
which is 32.6 MB of blocks as the library asks for them (about 54 kB a
block, so a week is about 270 MB): HashVault 648 kB/s, the node
beginning `xmrnodei` 240, SupportXMR 38; plowsof and Rucknium could not
be reached then, plowsof answering in other tests of the same run
minutes before and after. Asked all at once on a Tor that had just
started, none of the five said it was there within twenty seconds,
where one by one, on another Tor of the same run, plowsof answered in
six; so the asking at once of `b79bbba` did nothing for that start, and
why was not looked into. CoinGecko answered once with 429 and then with
a price. The phone has not said anything of this commit yet.
The owner then put the parallel download from several nodes off and
asked for a larger pool of public nodes first. The way to it: the owner
chooses from measurements. `./check.sh nodes`, a diagnosis like
`daemons` and no check, runs `candidate_nodes_are_measured` in
`veil_core/tests/network.rs`, which the `tor` level leaves out: every
candidate in `veil_core/tests/node-candidates.txt` and every public node
the app has now is asked through Tor whether it is there (ten at a time,
three rounds, those that said nothing asked again), where its chain ends
against those asked within three minutes of it, and, where it agrees,
how fast it serves the newest hundred blocks to a new empty wallet on a
Tor that keeps its directory between them; a table follows, fastest
first. The candidates are the 129 onion services of the main network in
monero.fail's `nodes.json`, downloaded on 1 December 2026 by this
session, which has no status, height or operator for any of them;
several names are plainly of one operator, and two of the app's five,
Rucknium and HashVault, are not in it. An offline test reads the list.
In a cloud session the `offline` level passed, the app's build for
Linux included once GTK was installed there. Not run: the diagnosis,
which needs Tor. Nothing of the app's list has changed; once the owner
has chosen, the list grows, and a session is then to ask a random few
of it and not all, since every node asked sees a wallet being opened.
The owner ran `./check.sh nodes` on commit `a4e1d08`; it took two hours
eleven minutes. Of 131 candidates 128 took a connection (124 in the
first round, ten at a time on a Tor ready after ten seconds, so asking
several at once on a fresh Tor worked there), 123 said where their
chain ends, every one of them within a block of the others, and 112
served the newest hundred blocks, at 84 to 758 kB/s, half of them 323
or more, 63 at 300 or more. Each was measured once, one after the
other over two hours, so a difference of less than about twice between
two nodes says little: earlier measurements of one node varied up to
three times. Eleven answered where their chain ends and could not be
reached when asked again later. Of the app's five, HashVault was the
fastest of all (758), the node beginning `xmrnodei` served at 311 and
plowsof's at 242, a sibling of plowsof's (`plowsofe6`) at 724;
Rucknium and SupportXMR took no connection in any round. Nothing tells
who runs a node whose name is no word, and several names are plainly
of one operator (four `doggett`, three of plowsof, two `ravfxmr`, one
host on three ports).
The owner then chose from that table: the twenty fastest of one group
each, HashVault and plowsof (`plowsofe6`) among them, and Rucknium,
SupportXMR and the node beginning `xmrnodei` taken off
(`docs/concept.md`, "Decided after the first release"). One host was
measured on three ports and the fastest was port 80; the list has it on
18089, which also answered and served, because `no_node_is_on_both_networks`
holds every node of the main network to its ports. `Core::first_to_answer`
now asks six at a time (`ASK_AT_ONCE`) in the order of the list, which
is new each session, and the next six only when none of those said yes;
an offline test shows which are asked and which never are. The `tor`
level asks all twenty where their chain ends and fails when fewer than
half answer; the timing of each public node over six hundred blocks,
which would take an hour with twenty, moved from the `tor` level to the
end of the `nodes` level. In a cloud session the `offline` level and
`./check.sh --android offline` passed. Not run: anything with Tor, so
neither the new list in a wallet nor the asking six at a time with real
nodes. "Veil preview" was then built from that commit, `091999a`, by the
owner's word (`c00b83c5adf9da88`): the first package with the twenty
nodes and the week, its native parts the same files as in the package
of `0475259`. It has not been on a phone.
On that commit, `091999a`, the owner's run passed at the `offline`,
`regtest` and `tor` levels as Linux programs, 85 tests of `veil_core` on
a private chain among them. At the `tor` level nineteen of the twenty
nodes said where their chain ends, all within two blocks of each other,
in three to ten seconds each; the node beginning `6ojekl3u` could not be
reached within twenty. A wallet made that day begins 4,924 blocks before
the chain's end, and its last ten blocks came from HashVault in 32
seconds. The level took four minutes where it took twenty-two with the
timing of each node in it.
After that, by the owner's word, blocks a hundred at a time, where on
1 December smaller batches had been put off (`docs/concept.md`). A
node sends up to a thousand blocks in one answer unless the request says
fewer, a synchronisation is stopped only between two answers, and the
answer on its way is thrown away; so a command or the saving every ten
minutes waited for minutes of download over Tor and lost it. A new pair
of patches, `monero/0006` and `monero_c/0003`, sets `max_block_count` in
the library's request for blocks, which the node's request already had
and the library left at nothing, and exports a call for it
(`MONERO_Wallet_setMaxBlockCount`; the bindings were generated again
with bindgen 0.73.2, one function more). `veil_wallet` asks for a
hundred (`BLOCKS_IN_ONE_ANSWER`) for every wallet it opens. The fake
node now keeps the body of each request for blocks, and
`a_node_is_asked_for_a_hundred_blocks_at_a_time` reads the number in
it: a hundred with the change, and no such field at all without it,
which fails. A node too old to know the field sends what it always did.
What it costs, a round trip through Tor for every hundred blocks, was
reckoned and not measured. The library for Linux was built again in a
cloud session with the patch (`0d2f6f6e4ab1cdc7`); the owner has to run
`./check.sh setup` once. At the time of the commit the `offline` level
with that library had passed its format, lint and every Rust test, and
the app's steps and the library for Android were still running. Both
ended well: the `offline` level passed whole, the library for Android
was built again with the patch (`2fab3e11ea1bd5b5`, the new call
exported), `./check.sh --android offline` passed, and "Veil preview"
was built from `8025e74` by the owner's word (`b3ee280672fb10c9`). It
has not been on a phone, and nothing of the change has run with a real
node.
The owner then ran `./check.sh setup` and `./accept.sh offline regtest
tor` on that commit, `d912c2a`. The `offline` level passed, 82 tests of
`veil_core` and 217 of the app among them, with the library with the
hundred blocks built on the owner's machine. The `tor` level passed:
all twenty public nodes said where their chain ends, all at one height;
a wallet made that day begins 4,923 blocks before it; its first node,
HashVault, could not be reached within twenty seconds, and plowsof's
(`plowsofe6`) carried its last ten blocks in 43 seconds; all three
sources named a price, about 384 dollars. The `regtest` level failed in
two tests of `veil_core`, both for what the tests took for granted
about answers of a thousand blocks. In
`lost_connections_lose_no_funds_and_hide_no_send` the balance after a
cut in the middle of a download was 8 where 5 was expected: the second
payment stood at the start of the download, and its hundred blocks had
come and been scanned before the cut, where a thousand had not. What was
found was real, and the test held that nothing would be. The payment now
stands at the end of a long run of blocks. In
`a_long_scan_is_saved_on_the_way_gives_way_and_misses_nothing` the copy
of the data file taken on the way had 397 blocks where at least 500
were asked for, a number made for answers of a thousand; it now asks
for one answer's worth, a hundred. Both compile and have not run.
After that, by the owner's word of the same day, blocks from several
nodes at once, without the measurement of how much several connections
through one Tor carry, which the owner said was not needed, and without
checking samples of the helpers' answers against the sync node, which
was offered and put off (`docs/concept.md`, "Blocks from several nodes
at once", for what was decided). Three other nodes of the list, one with
bridges, serve blocks besides the sync node while a synchronisation has
a long way to go, each on its own connection through the sync listener.
The wallet library does it, in a new pair of patches, `monero/0007` and
`monero_c/0004` (`MONERO_Wallet_setHelperDaemons`; the bindings
generated again, one function more), with a file of Veil's own,
`native/wallet_lib/src/veil_parallel_fetch.h`. That file decides who
fetches which hundred blocks: each source takes the next nobody has as
soon as it is done, two per source at most ahead of the wallet, an
answer twice as late as usual is fetched once more by a source with
nothing else to do, and a helper that is under a third of the others'
median speed after two answers, silent for forty seconds, or wrong is
left for the next of the list, at most six more for one sync node.
`wallet2` says what is checked: every block a helper sends has to be the
one of the sync node's list of hashes (asked once with `gethashes.bin`),
the numbers of its outputs have to go on from those before it, the sync
node's first answer is the start and its last twenty blocks are its
own; the bodies of transactions are not checked from anybody. Two
helpers on another chain than the sync node's, at whatever heights,
make the refresh fail with a message the crate reads as
`Error::NodeDisagrees`, a fault of the node's, so `veil_core` goes on to
the next candidate. Writing the tests showed two things in the plan as
first written: two helpers on another chain had to agree on a height,
which two that fetch different blocks never do; and the wallet could
take two hundred blocks of a sync node on another chain before a helper
had spoken, where the library undoes a hundred. Now the sync node's own
blocks are held back until a helper has found its chain to be theirs,
for a minute at most. In `veil_core` the helpers are the candidates
after the sync and broadcast nodes (`Nodes::with_helpers`, nine at
most), and a payment goes through them only after every other
candidate. Tested in a cloud session: the C++ file on its own against
made-up sources, 218 checks, under ThreadSanitizer and on one processor
five times each; the patches applied from nothing and built, the
library `7901a1cc9384c84c`; the offline tests of which nodes are
helpers and of what the wallet accepts as one. Written and not run: two
tests on a private chain, `helpers_share_a_long_download_and_one_on_
another_chain_is_left`, which also spends what the helpers' blocks
brought, and `a_sync_node_on_another_chain_is_left_when_two_helpers_say_
so`, each with a second daemon whose chain is another; and one at the
`tor` level, `helpers_serve_a_thousand_blocks_through_tor`, which says
how fast that was and fails only when no synchronisation ends. Nothing
of it has run with a real block, through Tor, or on a phone, and how
much faster it is has not been measured. In a cloud session the
`offline` level passed with the library built from the new patches,
without Flutter. The owner has to run `./check.sh
setup` again. The phone's answers about `8025e74` are still to come.
"Veil preview" was then built from `ab4abf0` by the owner's word
(`1857e4d67abf915c`), the first package with helpers. For it the wallet
library for Android was built with the new patches by the compiler of
2018 that Monero's dependency build brings (`f596812ac7c27ec5`, the new
call exported, as it is from the copy in the package, which Gradle
strips), the transport program came out the same file as before
(`d86de391d03a7d16`), and `./check.sh --android offline` passed, all
three builds with a test-only feature refused. It has not been on a
phone.
After that, by the owner's word, a faster acceptance run, on a branch of
its own on top of that one (`claude/nifty-gates-67dw1w`), as proposed:
no check is dropped, the run only stops doing what it did twice or for
nobody. Every step in a log now says how long it took, and the summary
how long each level and the whole run did, since nothing showed that
before. The `offline` level no longer builds the app for the desktop,
with the optimised build of the core for Linux that went with it: the
desktop is not developed and nobody starts that app, and the check that
a release refuses the test-only features runs with every build of the
core for Android (`--android offline`, in hosted CI on every pull
request). `./check.sh app` builds it, and `accept.sh --app` asks for
that. The `regtest` level runs only the tests that the `regtest`
feature brings, found by listing veil_core's tests with the feature and
without (six now), and veil_wallet's file for a private chain (two);
before, it ran every test of the two crates once more, about a hundred
and thirty, in a build with the feature that no app is ever made from.
And `accept.sh` builds the wallet library again, right after taking the
latest commits, where they changed its patches (`./check.sh library`,
which does nothing where the library is current). The run that showed
the need: the owner ran `./check.sh setup` on `d912c2a`, before taking
the commits with the helpers, and `accept.sh` then took them, so
`regtest` and `tor` refused for a library built from the patches
before; the `offline` level of that run passed, the test of the
helpers' scheduler among them, under ThreadSanitizer too, and without
the tests that need the library. Tried in a cloud session: the lists of
tests with and without the feature, which give exactly the eight tests
on a private chain, the `library` level and its refusals, and
`accept.sh` against a stand-in for `check.sh`. How much time it saves
the next run's log says.
The owner then ran `./accept.sh offline regtest tor` on the branch with
the faster run on top (`9257e83`), the library built from the helpers'
patches. `offline` passed, the helpers' scheduler among it. At the
`regtest` level the sync node on another chain was left as it should
be (`a_sync_node_on_another_chain_is_left_when_two_helpers_say_so`
passed), and two tests failed. `a_long_scan_is_saved_..._misses_nothing`
had a second threshold made for answers of a thousand blocks, the wallet
closed in the middle of its scan with 397 blocks where 500 were asked
for, which the fix before had missed; it asks for one answer's worth now.
`helpers_share_a_long_download_and_one_on_another_chain_is_left`
synchronised and found every payment, but of the helpers only one had
been asked, and the sync node's own second connection not at all. The
cause, read in the library: a client of it set up for TLS first makes a
key of its own, RSA of 4096 bits, which takes from a fraction of a
second to seconds; on a busy machine with answers of loopback speed the
helper that had its key first fetched every hundred blocks before the
others had begun. On a phone that wait would be longer. The helpers'
connections now carry no TLS, which inside an onion connection adds
nothing, and the test lets the stand-in pass sixteen kilobytes a second
on each connection, so that each source has work, and checks that the
sync node had a second connection. The library does the same for the
sync node's own connection each time the wallet is pointed at a node
(every `MONERO_Wallet_init`), although Veil asks for no TLS: it leaves
that unread (`WalletImpl::doInit`). That is reported to the owner and
not changed. The `tor` level stopped at its second test, `veil_tor`'s
`bootstraps_and_reaches_an_onion_service`: Tor was ready and gave no
answer to a connection to an onion service within 120 seconds. No code
of `veil_tor` had changed; the level's later tests, the helpers through
Tor among them, did not run.
Then, by the owner's word, seven helpers in place of three
(`HELPERS_AT_ONCE`; one with bridges as before, thirteen named at most),
and no TLS on the sync node's connection either: a new patch,
`monero/0008`, makes `WalletImpl::init` do as it is asked when TLS is
not wanted (`docs/concept.md`, "No TLS on a node's connection"). The
library for Linux built with it is `fb4d96c604e87bef`. With it every
Rust test of the workspace passed in a cloud session, and the offline
tests of `veil_core` took 32 seconds where they had taken 79 with the
library before: the difference is the key of 4096 bits that every
pointing of the wallet at a node made. A node that takes nothing but
TLS can no longer be used; the `tor` level, which asks all twenty public
nodes where their chain ends, will show whether one does.
And, by the owner's word, no bridges in the app for now, the core left
as it is (`docs/concept.md`, "No bridges in the app, for now"). One
switch, `WalletBackend.bridgesOffered`, off in `CoreBackend`: no screen
shows bridges or leads to them, a wallet is opened without the bridges
the settings file holds, which stay in it, and settings that cannot be
read no longer stop the app before a wallet, since what made them matter
was the bridges. The screens for bridges are kept and their tests run
with a backend that offers them; `app/test/bridges_off_test.dart` holds
the app as it is built, and a test on the real core shows that saved
bridges that are no bridges keep nothing from starting. The app's 223
tests pass in a cloud session.
"Veil preview" was built from all of it together, the faster run
included, on `b54d2e5`, by the owner's word (`6913ad9578f11584`): the
wallet library for Android built again with `monero/0007` as changed and
`monero/0008` (`38c0c3e310e6528c`), `./check.sh --android offline`
passed. It is signed with the same cloud session's key as the package of
`ab4abf0` and installs over it, not over earlier ones. The package of
`ab4abf0` is to be left aside. Neither has been on a phone.
The owner then ran `./accept.sh offline regtest tor` twice on this
branch, on `cc43ce0` (three helpers, the sync node's connection still
with TLS) and on `160b604` (seven helpers, no TLS), and every level
passed both times. Each time `accept.sh` built the wallet library again
by itself (`./check.sh library`, 2 min 33 s and 2 min 34 s), and the
library came out the same file as in the cloud session, `28bcdd8c` and
`fb4d96c6`. On a private chain the four tests of this work passed: the
helpers sharing a long download with one on another chain, a sync node
on another chain left for the next, and the two tests put right for
answers of a hundred blocks. The levels took, on `cc43ce0` and on
`160b604`: `offline` 5 min 25 s and 3 min 43 s, `regtest` 7 min 25 s
and 6 min 1 s, `tor` 5 min 30 s and 5 min 23 s, all of it 18 min 20 s
and 15 min 7 s. Most of the difference is the key of 4096 bits that is
no longer made: the Rust tests of `offline` went from 3 min 20 s to
1 min 45 s, the tests of `veil_wallet` on a private chain from 62 s to
27 s. Without TLS nineteen of the twenty public nodes said where their
chain ends, and the twentieth served as a helper minutes before, so
none of them wants TLS. The test of helpers through Tor scanned the
newest thousand blocks, 44 MB, from HashVault and its helpers in 67
seconds both times, at 655 and 664 kB/s: seven helpers fetched no faster
than three, and no faster than HashVault alone had served on 1 December
(648 kB/s). So something every connection shares sets the speed there:
Tor's first relay, the machine's own line, or the Tor client itself,
which the tests build without optimisation, as they build every
dependency; the fastest of 112 nodes measured on 1 December, 758 kB/s,
was near the same mark. Which of these it is was not found out. An app
builds the core optimised, so the phone's numbers may differ.
To find out, by the owner's word: builds for tests and checks now
optimise every dependency, Veil's own crates left as they were, debug
assertions included, so the refusal of the test-only features in an
optimised build is untouched (`native/Cargo.toml`,
`[profile.dev.package."*"]`). The first build after it took 6 min 33 s
on the cloud session's four processors. If the `tor` level's helpers
then fetch faster, the limit was the unoptimised Tor client; if not, it
is Tor's first relay or the machine's line.
With "Veil preview" of `b54d2e5` the owner reported from the phone that
the first synchronisation is several times faster, that no screen shows
bridges, and that after a password there is almost no wait. Asked, the
owner said that the wallet was new and that its first synchronisation
took about two minutes. A new wallet begins a week back, some 4,900
blocks, and by the 44 to 54 kB a block that the `tor` level measured
that is 210 to 270 MB: about two megabytes a second, reckoned and not
measured, some three times what the helpers fetched through Tor on the
owner's machine. So a Tor on a phone carries more than that machine's
runs did, and the limit seen there is the machine's own: its line, its
first relay, or the unoptimised Tor client of its test builds, which the
next run of the `tor` level tells apart. Which of the changes in that
package did how much cannot be told from it: blocks a hundred at a
time, seven helpers, or no key of 4096 bits made for each connection.
So the helpers have served blocks on a phone, on the main network, and
nothing of them was reported as wrong there.
On commit `b04a4bc`, the first with the dependencies optimised, the
owner's run passed at the `offline`, `regtest` and `tor` levels as Linux
programs, in 30 min 24 s: `offline` 18 min 38 s, most of it building
every dependency anew once (clippy 6 min 26 s, the build of the tests
8 min 19 s; the Rust tests themselves ran some 1 min 40 s), `regtest`
6 min 27 s and `tor` 5 min 19 s. The `library` step found the library
current. At the `tor` level the helpers fetched the newest thousand
blocks in 57 seconds, where they took 67 in both runs before, and 62.4
MB were counted, 1,099 kB/s, where 44 MB were counted before. Why 18 MB
more came for as many blocks is not known: blocks fetched twice, by a
source with nothing else to do or by one that was left on the way, are
counted with the rest, and the test cannot tell them apart. And every
such figure has in it the start of a new wallet's synchronisation, which
took 47 seconds for ten blocks in the same run and 14 to 43 in runs
before, without helpers, which come in only with three hundred blocks
or more to go. What that start is spent on was not measured; the wallet
library asks the node for the hash of every block from its last
checkpoint, 3,774,800, to where the wallet begins, ten thousand to an
answer and one answer after the other, five today. So the kB/s of these
tests are not the speed of a download, and the comparison of three
helpers, seven and one node above rested on figures that each carry
that start. What the run does show: with the Tor client optimised the
same thousand blocks took ten seconds less. Nineteen of the twenty
public nodes said where their chain ends, the one beginning `monerof5`
not; all three sources named a price, CoinGecko at its second try after
answering 429.
Then, by the owner's word, the start of a synchronisation set apart from
its blocks in what the tests say, and a faster `./check.sh nodes`, in
tests only. The tests that synchronise through Tor at the `tor` level
now say, from the first report of progress and the sync listener's
count (`Timing` in `veil_core/tests/network.rs`), how long the start
took, to the first blocks scanned, and how fast the blocks came after
it, in kB/s, in blocks a second, which blocks fetched twice do not
inflate, and in kB a block. `how_fast_each_public_node_serves_blocks`
is replaced by `how_much_helpers_add`, at the `nodes` level: the newest
thousand blocks with seven helpers and then with the same node alone,
on a Tor that keeps its first relay between the two, held against each
other by blocks a second; the helpers go first, so that a node with the
blocks still in memory can only help the node alone.
`candidate_nodes_are_measured` asks twenty at a time whether they are
there, where it asked ten, and then times each candidate that is from a
copy of one empty wallet that already has the hashes of the blocks
before the newest three or four hundred: so its start is its first
answer of blocks, not the hashes from the checkpoint, which the
measurement of 1 December had in every figure. Five are timed at a
time, each worker on a Tor of its own (`VEIL_NODES_AT_ONCE` says how
many), for ninety seconds at most, and where a chain ends comes from
the same synchronisation. Besides the table it prints a line with tabs
for each candidate, for putting runs side by side, and how much of the
machine's line the candidates timed together used, since they share
it. By reckoning the level takes some half an hour where it took two
hours eleven minutes. The list of candidates has the 27 onion nodes of
monero.fail's list read on 2 December 2026 that it did not have, 156 in
all. That list names the nodes it finds up when it is read: forty of
those of 1 December were not in it on 2 December and are kept, among
them three of the app's twenty (`woknahuh`, `2cnrtupr` and `monerof5`),
of which the first two said where their chain ends at the `tor` level
that day; HashVault was never in it.
Then, by the owner's word, twelve helpers in place of seven, a short
way shared with them too, and fifty public nodes. Of the slowness with
fewer than four hundred blocks to go the owner said no more than that;
read in the library, that is where helpers began: only with three chunks
of a hundred left after the sync node's first answer of a hundred, some
417 blocks, so that a wallet opened again after hours went from the sync
node alone, a hundred blocks at a time. Now a chunk is a hundred blocks
where the way is long and fewer, twenty at the least, where it is short,
so that every node at work has two, and the sync node's first answer is
no larger than a chunk where helpers will come (`helper_chunk_blocks`,
`m_first_answer_blocks` in patch `monero/0007`): with twelve helpers they
begin with some hundred blocks to go. As soon as the sync node has said
that the way is that long, the core asks the twelve whether they are
there (`HELPERS_FROM_BLOCKS` in `veil_core`), so that Tor has found its
way to each, which it keeps for ten minutes, when the library connects a
moment later; they learn nothing that serving would not tell them. The
scheduler holds sixteen chunks ahead of the wallet at most however many
sources there are (`window_at_most`), so twelve helpers take no more
memory than seven did, some eighty megabytes. The library for Linux was
built again in a cloud session (`dc8722e227862dc4`). Tests: the
scheduler's ceiling (`the_window_stops_growing_with_many_sources`, 301
checks, under ThreadSanitizer and on one processor too), the twelve and
no more asked whether there with a long way and none with a short one
against fake nodes (`the_helpers_to_come_are_asked_whether_they_are_there`),
and on a private chain a way of three hundred blocks that has to be
shared with at least two helpers (`a_short_way_is_shared_with_helpers_too`),
which fails without the change and has not run. The `tor` level's test
of the public nodes asks them five at a time, so that fifty take about a
minute. The fifty themselves are not chosen: the table of 1 December was
in the log of another session, and the measurement of that day had the
hashes of the start in every figure, so they are to be chosen from the
owner's next `nodes` run, by the rule the twenty were. Not run: anything
with a daemon or Tor; the library for Android was not built again and no
package was built.
The owner then sent two runs. On `bd95dfe`, `tor` and `nodes`: the
`tor` level passed, the newest thousand blocks with seven helpers in
94.8 seconds, 61.2 MB, ten blocks of a new wallet in 29.7 seconds,
19.4 MB, eighteen of the twenty public nodes, plowsof's and the one
beginning `monerof5` not. The `nodes` level asked 157 candidates, of which
137 took a connection in the first round and 149 by the third, after 173
seconds, and then ended after 27 minutes with a fault of memory in the
test program (SIGSEGV), 78 candidates timed, with no table. What it
printed by then is no measurement of blocks, for two mistakes of the
session's: every candidate was said to have taken no connection, which
was the printing; and the wallet library reports the hashes it is given
before a wallet's start as it reports blocks (`fast_refresh` calls
`on_new_block` for each), so the wallet every candidate continued was
stopped at its first report, of hashes, 24,383 blocks below the end of
the chain, and each candidate was timed over the rest of the hashes, its
first answer of blocks and some five hundred blocks together. The same
mistake is in what the `tor` level's tests said that day: their "first
blocks" were the first hashes. On `6704432` the library was built again
by `accept.sh` (7 minutes, `dc8722e227862dc4`, the cloud session's file)
and `offline`, `regtest` and `tor` passed, in 14 min 35 s: on a private
chain the seven tests, the short way shared with helpers among them; the
newest thousand blocks with twelve helpers in 48.8 seconds, 49.9 MB; ten
blocks of a new wallet in 40.8 seconds, 20.0 MB; nineteen of the twenty
public nodes, asked five at a time, in 34 seconds.
Of the 20 MB for ten blocks, the hashes from the checkpoint are some
1.5 MB and ten blocks a megabyte at most. The reading for the rest, not
shown: a wallet's first answer of blocks in a session brings the node's
pool of transactions that wait for a block, a public node sends a
hundred of them and the library asks for the rest a hundred at a time,
one request after the other, before it goes on to the next blocks or
starts helpers (`process_pool_info_extent`). Blocks of the main network
that afternoon held 130 to 140 transactions, some 300 kB, where 20 to 80
kB is usual, and at 16:57 UTC a block explorer listed 56 waiting, so
there may have been a queue of thousands, cleared by then. What is put
right, in tests only: `Timing` tells reports at or below where a wallet
began, hashes, from blocks, and says what came between the last hashes
and the first blocks, the first answer with the waiting transactions;
the wallet every candidate continues is stopped after its first blocks;
each worker of the measurement is a process of its own
(`candidate_nodes_timing_worker`, started by `candidate_nodes_are_measured`
with the candidates it is to time), says which candidate it is timing,
and prints its frames when it ends with a fault (`report_faults`, glibc's
`backtrace_symbols_fd`, so that a frame in the wallet library can be
named from the library's symbols, the same file in a cloud session),
and a worker that ends costs only its candidate; a candidate is timed
for a minute of blocks after its first ones and three minutes in all.
Tried in a cloud session: a line of timing read back as written, a
worker given an empty folder in place of the wallet, which fails each
candidate before Tor, read by the test that starts it, and a worker sent
a fault, which printed its frames. Not run: anything with Tor. Why the
test program faulted is not known; the app has one wallet in a process,
where the measurement had five.
The owner then asked how the journal fills when a wallet is restored on
a new device, was told that the scan which finds the balance finds the
payments too, and decided that on a new device the journal starts clean
and the balance stays as it is (`docs/concept.md`, "A restored wallet's
journal begins with the restore"). The session keeps a note in a
restored wallet's data file, `veil.journal_from`: "restored" at once,
saved with the restore, and the height the first node asked afterwards
names as the end of its chain in its place; the state's history then
holds only what lies in a block from that height on, and what lies in
none, waiting or failed (`in_journal`, `Seen::of`). Until a node has
answered, nothing in a block is listed. A wallet made on the device, or
restored before this, has no note and lists everything; a data file
rebuilt from the keys loses the note. Only the core changed, and the
app shows what the state holds. Tests: which payments are listed,
without the library; the note against fake nodes, set on the restore,
replaced by the first node's height and kept when a later node names
another; and on a private chain, at the end of the long scan, a wallet
restored after a payment has that payment in its balance and an empty
journal, and then lists a payment made after the restore and only that
one, which has not run. Seen on the way and not changed: the balance
and the journal reach the screen only when a synchronisation ends, not
during a long one.
On `301f023` the owner's run passed at the `offline`, `regtest` and
`tor` levels, in 12 min 23 s, the library found current. The `tor`
level, with the start now told apart, said something new. Ten blocks of
a new wallet: before its start, 62.3 seconds and 21.2 MB; after that,
to the end, 0.4 seconds and 0.1 MB. A thousand blocks with twelve
helpers: before the start 34.6 seconds and 42.0 MB, the first answer of
blocks with the waiting transactions 1.0 second and 0.8 MB, then 819
blocks, 5.0 MB in 11.7 seconds, 70 blocks a second and 6 kB a block.
So the pool of waiting transactions was not what the 20 MB were: the
reading of the day before was wrong. They come before a new wallet's
start, where by the library's protocol only the hashes from its last
checkpoint should, some 1.5 MB in five answers; and the blocks
themselves are small, so the 44 to 62 MB measured for a thousand
blocks, and the 54 kB a block of 1 December, were mostly that start.
What it is was not found by reading. The tests of the `tor` level now
print each report before the start, a second apart, with the height and
what had come: the library reports every thousandth height there,
whether it is given hashes, ten thousand to an answer, or blocks it does
not scan, a hundred to an answer, so how far the height moves between
reports and what comes with it tells the two apart. Not run yet.
"Veil preview" was then built from `49d1002` by the owner's word
(`ab7fc767c939b23c`): the wallet library for Android built again with
`monero/0007` as changed for short ways (`048f987513616fe4`), all three
builds with a test-only feature refused, the same identifier and the
same cloud session's key as the package of `b54d2e5`, so it installs
over it. What it has that that package had not: twelve helpers, short
ways shared with them and their ways through Tor found first, and the
clean journal of a wallet restored with it. It has not been on a phone.
On `49d1002` the owner's run passed at the `regtest` and `tor` levels,
the library found current: on a private chain the seven tests, the long
scan among them, with a wallet restored after a payment showing an empty
journal and then only the payment made after the restore. The reports
before a wallet's start, printed for the first time, named what the
twenty megabytes are. Ten blocks of a new wallet that begins at
3,819,257: the hashes from the checkpoint reached 3,819,000 in four
seconds and 1.8 MB, and then the height reported stood still for 29
seconds while 19.8 MB came. Read in the library: the first refresh of a
wallet opened in a process, through a node that is not trusted, which
for Veil is every node, sends a history that ends at the last multiple
of 1024 at or below where the wallet stands (`FIRST_REFRESH_GRANULARITY`
in `wallet2.cpp`), and the node sends blocks from there: 761 blocks
here, 26 kB each, which the wallet throws away, from the sync node alone
a hundred at a time, since that test names no helpers. The test of
helpers, from 3,818,267, had 795 such blocks, 40.7 MB in 26 seconds,
and then 966 blocks in 28.6 seconds, 33.7 a second and 26 kB a block.
So the start was neither the hashes nor the pool of waiting
transactions, and the 54 kB a block of 1 December were not blocks. And
it is not a new wallet's alone: every wallet opened again fetches the
blocks from that multiple to where it stands, which it has, some five
hundred on average and 1023 at most, on top of the new ones. Whether
the sync node's first answer is a small one and whether the core asks
the helpers ahead both go by where the wallet stands, so with few new
blocks neither happens; helpers can still begin after that first
answer, by the library's reckoning from it, without having been asked
ahead. The library's
commit is called "on first refresh, start off with a quantized height"
and the code gives no reason; the reading is that the node is not told
exactly where the wallet stood, which could tie one session to the one
before. Nothing is changed in the library; what to do is the owner's to
say. The tests now say it in those words, and `veil_wallet`'s README
lists it among the library's behaviours. Nineteen of the twenty public
nodes said where their chain ends, the one beginning `monerof5` not, and
all three sources named a price, about 385 dollars.
Of the four ways offered (leave it, round to 128, take the rounding out,
or leave it and let the helpers share those blocks) the owner chose the
second: a new patch, `monero/0009`, makes `FIRST_REFRESH_GRANULARITY`
128, some four hours of the main network where 1024 was some
thirty-four, so an opening fetches some sixty blocks it has on average,
and the node a wallet synchronises with learns where the wallet stood,
and so roughly when it last synchronised, to within those four hours
(`docs/concept.md`, "A wallet opened again asks for few blocks it
has"). The library for Linux was built again with it in a cloud session
(`7cd7e18dbf0d240c`); the patch applies to the tree for Android as well,
which was not built again, and no package was built. A new test on a
private chain, `a_wallet_opened_again_asks_for_few_blocks_it_has` in
`veil_wallet`, opens a wallet that stands at 1300 again behind a proxy
of a few lines that keeps what the wallet sends, and reads the first
hash of the history in its first request for blocks: the daemon has to
name block 1279 for it, where the library's own rounding would give
1023. The reading of that field was tried on a real request in a cloud
session (a new wallet's history, the main network's first block); the
test has not run. At the `tor` level what comes before a new wallet's
start is now said with the number of blocks fetched again, which should
be under 128.
"Veil preview" was then built from `25af302` (`bbbb5e7832dcb42c`), by the
owner's word, which also allowed such builds from then on without asking
first: the wallet library for Android built again with `monero/0009`
(`8e5fa345b21772a3`), all three builds with a test-only feature refused,
the same identifier and the same cloud session's key as the package of
`49d1002`, so it installs over it. It has not been on a phone.
On that commit, `25af302`, the owner's run passed at the `offline`,
`regtest` and `tor` levels in 13 min 53 s, `accept.sh` having built the
library again first (2 min 18 s), which came out the cloud session's
file, `7cd7e18dbf0d240c`. On a private chain the new test passed: a
wallet that stands at 1300, opened again, asked for blocks after 1279.
At the `tor` level ten blocks of a new wallet took 4.7 seconds and
2.0 MB in all, where they took 33.3 seconds and 21.6 MB on `49d1002`:
16 blocks were fetched again where 761 were. The newest thousand blocks
with twelve helpers took 31.1 seconds and 33.7 MB in all, where they
took 60.2 seconds and 68.9 MB, with 50 blocks fetched again where 795
were. One run each, hours apart. That test's split at the wallet's start
says less than it seems: helpers begin after the node's first answer,
which starts below the start, and fetch blocks above it while the
wallet is still below, so 14.0 MB came before the start and the 52.9
blocks a second after it are inflated by blocks that had come already;
the tests now say so. The same holds for the 33.7 blocks a second of
`49d1002`, so the reckoning of about 1.3 times for twelve helpers
against one node, made from it, is not to be relied on. Sixteen of the
twenty public nodes said where their chain ends; HashVault, which had
served the two tests before minutes earlier, could not be reached then,
nor could the nodes beginning `yzsivjqx`, `monerof5` and `2cnrtupr`.
All three sources named a price, about 384 dollars.
The owner then asked whether a second Tor for long synchronisations
would make them faster, was told that it would only if what one Tor's
connections share holds a download back, that a Tor started afresh each
time would choose a new first relay each time, which is what a first
relay kept for months is there to prevent, and that a second one has to
keep its own, and chose to measure first. `./check.sh speed`, a
diagnosis and no check, runs `what_holds_a_download_back` in
`veil_core/tests/network.rs`, which replaces `how_much_helpers_add` (the
`nodes` level now only measures candidates): a copy of one empty wallet
that has everything before the newest thousand blocks or so scans them
with the sync node alone and with twelve helpers spread over one, two
and three Tors, each with a state of its own and so a first relay of its
own, and then the same the other way round. The wallet reaches the
nodes through a proxy of a few lines in front of the Tors' listeners
(`Splitter`), which reads the SOCKS4a request the wallet library sends
and hands each node to its Tor; the sync node and the helpers are dealt
to the Tors in turn, and every Tor is asked whether its nodes are there
before each run. Each run says blocks a second, what came through each
Tor, and the processor time of the threads named `veil-tor` and of the
others, the wallet's, with the busiest of each (`Cpu`, from
`/proc/self/task`); at the end, each Tor's first relay as Arti wrote it
down, where it did. Seen on the way: each Tor runs on two threads
(`worker_threads(2)` in `veil_tor`), on a phone too. Two offline tests
hold the parts: `the_splitter_hands_each_node_to_its_tor` and
`processor_time_is_told_by_the_thread_it_was_spent_on`. Not run: the
diagnosis, which needs Tor.
The owner ran it on `707ad1a` (11 min 32 s). The wallet stood 969 blocks
below the end of the chain, HashVault was the sync node, and 16 of the
other public nodes were helpers or their replacements. Blocks a second,
first run and second: the sync node alone 26.5 and 11.0; twelve helpers
through one Tor 25.5 and 7.0; through two Tors 8.7 and 25.8; through
three 17.9 and 13.9. So the same spread ran up to three and a half
times faster or slower from one run to the next, more than any spread
differed from another, and at its best none was faster than the sync
node alone. The processor was no limit on that machine of eight: the
wallet's busiest thread was busy at most 4% of a run and Tor's at most
24%, Tor taking some half a second of processor for each megabyte
received, in a build whose Tor is optimised and whose `veil_tor` is
not. Spread over two or three Tors, the second and third carried 4 to
5 MB each in every run and the first 32 to 36: so what one Tor's
connections share, its first relay among it, did not hold the download
back, and a second Tor for long synchronisations has nothing in these
numbers for it. With helpers the same blocks were 39 to 41 MB, where
the sync node alone brought 28: some 13 MB more, for no speed. The
reading, not shown: HashVault, the fastest node of the measurement of 1
December, fetched nearly every block itself, the helpers about one
chunk each, and what they fetched was mostly fetched twice, since the
scheduler has an answer that is twice as late as usual fetched again by
a source with nothing else to do. A phone's sync node is any of the
twenty, so what helpers do there may differ. Each Tor's first relay
could not be read: Arti keeps the set it uses under `default` in
`guards.json`, where the test did not look; it does now. And the proxy
now counts what came from each node, which a run prints, so that the
next run shows who fetched what.
The owner then said three things. Of "Veil preview" of `25af302` on the
phone: not fast, but faster, and good enough. The `speed` diagnosis is
not to be run again. And the fifty public nodes, from a run of
`./check.sh nodes` on `707ad1a` (39 min 45 s): 152 of 157 candidates
took a connection by the third round, 130 served the newest blocks to
the end of their minute and agreed with the others on where the chain
ends (one, `libertyt`, was 224 blocks behind), two others stopped in
the middle, and 19 took a connection and then served no block,
HashVault among them. By the
rule the twenty were chosen by, fastest first, one of each group of
names of one operator (plowsof, doggett, ravfxmr), only on the ports of
the main network, every `xmrnode` name left off by the owner's word of
1 December, the fifty served at 283 to 721 kB/s
(`veil_core/src/public_nodes.rs`, `docs/concept.md`, "The public nodes
of the main network are fifty"). Eleven of the twenty are among them,
`thxbqz67` now on its port 18081, its fastest; nine are not: HashVault,
`monerof5`, and seven slower than the fiftieth. Two fast nodes only on
port 80 (`4el55cip`, `gigachad`) were left out for their port. The
owner asked to see the app with them before anything is merged.
"Veil preview" was built from `691859e` for that
(`58fcda800c315fc7`): the core inside names the new fifty, the wallet
library for Android is the one of `25af302`, all three builds with a
test-only feature refused, the same identifier and the same cloud
session's key, so it installs over the package before. It has not been
on a phone.
The owner then kept the nine of the twenty as well, by an edit of the
owner's own to `public_nodes.rs`, and, asked why the two nodes on port
80 had been left out, was told that nothing but a check of Veil's own
(`no_node_is_on_both_networks`, which held the main network to 18081
and 18089 against a stagenet line pasted into the wrong list) had kept
them out, and let port 80 in. So the list is sixty-one: the fifty, the
two on port 80 (`4el55cip`, `gigachad`) in their places by speed, and
the nine. The check now takes 18081, 18089 and 80 for the main network.
"Veil preview" was built from `255db7a` (`487c1e36572b675d`): the core
inside names the sixty-one, the rest as in the package of `691859e`,
over which it installs. It has not been on a phone.
The owner then reported that a synchronisation's progress is lost when
the app is swiped off the list of recent apps, and asked for it to be
fixed. That was as built at step 4.4: with the screen goes the Dart
side, which holds the session, and the process was ended at once, so a
scan lost what it had done since its last save, up to ten minutes (the
comment there still said two). Now the Kotlin side first has the core
close every session that is still going, as locking would, which stops
the scan where it can, saves what it scanned, lets the wallet go and
stops Tor, and then ends the process; it waits half a minute at most,
on a thread of its own, with the phone kept awake and the service still
up. The core keeps a list of the sessions started through its C
interface (`STARTED` in `ffi.rs`) and closes them on
`veil_end_every_session`, which on Android has a JNI name for
`Core.endEverySession` (`app/android/.../Core.kt`); the library is the
one the Dart side has loaded, by the same name, so the sessions are the
Dart side's. An offline test closes a session from outside it that way
and opens the wallet again (`a_session_is_closed_in_order_from_outside_it`);
it closes only its own, since the tests share a process. The Kotlin side
has only been compiled: whether Android hands Kotlin the same library
Dart loaded, which the reading of how Android loads libraries says it
does, a phone has to show, and if it does not, the process ends as
before. `./check.sh --android offline` passed, and "Veil preview" was
built with it (`b13f5b62af8869df`): the core exports the JNI name and
the package keeps `Core` and its method under their names. The owner
installed it and reported from the phone that it works: a
synchronisation's progress is no longer lost when the app is swiped
away. So Android hands Kotlin the library Dart loaded, as read; what
was swiped away and when, and how far the scan had come, was not said.
All of this branch, from what a synchronisation says to the swipe, went
to `main` as pull request 35. Hosted CI passed on it, its Linux job in
twenty-five minutes, and it was merged on the owner's word, given
beforehand for the case that CI passed: `main` is `b132cb7`. The
owner's run at the `tor` level has not been made with the sixty-one
nodes.
Asked what next, the owner said on 2 December 2026: no release until the
owner has said so and the log of that run has been read; bridges stay
out of the interface and ready to be offered again at short notice,
which is the one switch they are behind (`docs/concept.md` now says how,
and that the text of a release has to tell users of 0.1.0 who set
bridges); and the password change that was reported as failed while the
new password was in force is to be put right. It is. The library writes
the keys file under the new password and then saves the data file, and
reports a failure of either the same way. `Wallet::change_password` now
reads the keys file before and after: another file means the new
password is in force and the change is done; the same file, that it was
not; a file that could not be read, that it is one of the two, a new
error (`PasswordUncertain`, `password_uncertain` across the C interface)
that Settings puts as "try the new one first", in both languages. A
test puts a folder where the library writes each file first and shows
both real outcomes with the wallet library; it fails without the change
at the second, where the data file could not be saved. No patch to the
library and nothing to rebuild.
The owner then ran `./accept.sh offline regtest tor` twice, on `18730c4`
(`main` with the notes of the merge) and on `758495d` (the password
fix), and both passed at all three levels, in 14 min 23 s and 15 min
22 s, the library found current. On `758495d` both new tests of the
password passed, the one with the wallet library among them, and the
app's 224 tests. It was the first run of the `tor` level with the
sixty-one nodes: 56 of them said where their chain ends on `18730c4`
and 54 on `758495d`, all within two blocks of each other, in 69 and 83
seconds five at a time. The two that answered neither time are of the
fifty chosen from the measurement (`4ryb45ta`, eighteenth, and
`ngh3rm7u`, thirty-ninth); `6ojekl3u`, of the nine kept, did not answer
the second time, as on `091999a`. Nothing is changed for it. A wallet
made that day begins 4,914 and 4,912 blocks before the chain's end. Its
start took 52.3 seconds the first time and 10.1 the second, for the same
2.5 MB: the hashes from the checkpoint and the 35 blocks fetched again
came at some 45 kB/s from a node the test does not name, and that start
comes from the sync node alone. The newest thousand blocks from
`plowsofe6` with twelve helpers took 25.9 seconds and 47.0 MB, then
41.3 seconds and 54.1 MB. All three sources named a price, about 388
dollars.
The owner then read that and said to open a pull request into `main`
with the version 0.2.0, which is the next release: `app/pubspec.yaml`
says `0.2.0+2`, so that Android takes it as an update of 0.1.0, number
1, and `veilVersion` says the same, which a test holds. The crates and
the Dart side of the core keep their own 0.1.0, which nothing in a
package shows. The release is made in the order of `docs/development.md`,
"Making a release", from the commit the pull request makes on `main`.
Hosted CI passed on that pull request, 36, and it was merged on the
owner's word, given beforehand for the case that CI passed: `main` is
`d335530`, the commit 0.2.0 is to be built from. A cloud session built
its unsigned release package (`VEIL_NETWORK=mainnet ./check.sh
--android release`): `io.github.xmstarter.veil`, version 0.2.0, number
2, 80 files, checksum
`5e9e261d813a453d53ee4db358c80f1e8d5aa32720ad648210ed09c6b287c865`;
its native parts the core `1554cdd898a4668b`, the wallet library
`3946cab6ed9d6f19`, the transport program `d86de391d03a7d16`, the app's
code `fe46ce0eb67bd17f` and Flutter's `86b660128f3a3b62`. Still to come,
in that order: the owner's run on `d335530` with the `tor` level, the
workflow `release` started by the owner on `main` and its checksum held
against that one, the signature on the owner's machine, the comparison,
the phone over 0.1.0, the page, and the entry in `docs/releases.md`.
The owner then said that nobody has installed 0.1.0 and that the
bridges were taken out safely, so the page says nothing to users of
0.1.0 about bridges, and the concept no longer asks it to. GitHub
counts two downloads of the file of 0.1.0.
The owner's run on `d335530` passed at the `offline` and `tor` levels
and failed at `regtest` in one test, in 14 min 24 s, the library found
current. `a_long_scan_is_saved_on_the_way_gives_way_and_misses_nothing`
panicked with "the daemon answers generateblocks", which was all the
helper said: no answer came to a request for blocks, for a reason it
did not keep. It failed last, and the test program ended after 353.7
seconds; on `18730c4` and `758495d`, whose code is the same as
`d335530`'s, the same test passed last and the program ended after
346.6 and 350.9. So it was most likely the request for one block at the
test's very end, after a payment made after the restore, and not one
that waited its five minutes; which request it was the log does not
say. If it was that one, every other check of the test had passed. The
six other tests on a private chain passed. The cause is not known. The helper now says
why no answer came, after how long, from which line of the test,
whether the daemon still runs, and the end of its log
(`veil_test_guard::regtest::ask`, and a test of it on loopback); that
changes no test's outcome and is not in `d335530`. At the `tor` level 56
of the 61 public nodes said where their chain ends, all at one height;
`qepp36ii`, `hrgzz4ca`, `hq4lqqhb`, `t2ylv6zg` and `ngh3rm7u` could not
be reached within twenty seconds. A wallet made that day begins 4,907
blocks before the chain's end, its start took 4.0 seconds and 2.5 MB
with 76 blocks fetched again, and the newest thousand blocks from
`plowsofe6` with twelve helpers took 33.0 seconds and 46.9 MB. All
three sources named a price, about 390 dollars.
A cloud session then started the workflow `release` on `main`, by the
owner's word, which it had asked for: run 47016101386, on `d335530`,
passed in 17 minutes, all three builds with a test-only feature
refused. Its unsigned package has the cloud session's checksum,
`5e9e261d813a453d53ee4db358c80f1e8d5aa32720ad648210ed09c6b287c865`, and
all 80 files are the same byte for byte; it is kept with the run as the
artifact `veil-android-unsigned` until 17 December 2026.
The owner ran the `regtest` level again on `d335530`, by itself, and it
passed in 8 min 2 s: the three tests of `veil_wallet` and the seven of
`veil_core` on a private chain, the long scan among them, which ended
after 358.2 seconds. So the failure of the run before has happened once
and did not come back; its cause is not known, and a run that passes
does not show that nothing is wrong. Meanwhile the owner signed the
unsigned package with the key for releases and sent the signed file.
Held against the unsigned package in a cloud session (`release.sh
compare`), it is the same but for the signature, and it is signed by
the recorded key: `io.github.xmstarter.veil`, version 0.2.0, number 2,
checksum
`3c51384e4301ae3742c3bcaf7b9ea0d77e508690f4ef96c889a6c3ad2c71da51`.
The owner also said not to make the scheduler count how long sources
stand idle for its window, which had been offered after the owner asked
whether a window of more than two chunks a source would make a
synchronisation faster; the answer given was that with thirteen sources
the limit in force is the sixteen chunks of the whole window, and that
the measurements of `707ad1a` showed slow helpers, not the window,
holding a download back. The owner installed the signed package on the
phone over 0.1.0 and reported that everything works; what was asked
for was that the wallet opens, synchronises and sends a payment. The
owner asked the cloud session to make the release page itself, and
GitHub refused it as for 0.1.0 ("Creating, editing, or deleting
releases is not permitted for this session type"), so the owner makes
it by hand from the text prepared here: tag `v0.2.0` on `d335530`, the
signed file attached. The owner published it on 3 December 2026: Veil
0.2.0 for Android,
<https://github.com/XMStarter/veil-wallet/releases/tag/v0.2.0>. Read
back from GitHub: the tag `v0.2.0` stands on `d335530`, the file on the
page, downloaded, has the checksum of the signed package and is signed
by the recorded key, and the page's text is the one prepared but for an
empty line at its end. It is the latest release there.
`docs/releases.md` has the entry, with how each step of the order was
met, and the README's status no longer says that the app has bridges.
Those documents, with the helper that says why the test daemon gave no
answer, went to `main` as pull request 37; hosted CI passed on it, its
Linux job in thirty-two minutes, and the owner asked for it to be
merged: `main` is `d310456`. That completes the release of 0.2.0 for
Android. What the release after it contains has not been said. Still
open, and nobody's task yet: an audit from outside, somebody who knows
licences, a release for Windows and a package for Linux that is
complete in itself, the damaged heap seen twice as Windows programs,
the one failure of the long scan on `d335530`, and the bridge in the
tests' list that the Tor Project no longer serves.
The owner decided about each of them on 3 December 2026. The audit from
outside is put off. Nobody who knows licences is asked; instead
`DISCLAIMER.md` has a section of its own, "Other people's software":
Veil is built with free and open-source software of others, each part
used under its own licence, the project is non-commercial, and all
rights to that code remain with its authors, which Veil claims none of,
does not dispute and does not infringe. There will be no release for
Windows and no package for Linux: there will be no app for the desktop,
only for Android, its code kept where it is. The damaged heap is not
looked into, since Windows is no longer developed. The one failure of
the long scan is put off. And the bridge the Tor Project no longer
serves stays in the tests' list: the app offers no bridges, which the
owner took out because the measurements of speed through them were not
good enough. `docs/concept.md` has all of it under "Decided after the
first release", and `docs/audit.md`, `docs/development.md` and the
README say it where they spoke of these. Nothing but documents changed.
That went to `main` as pull request 39, documents only and so without
hosted CI, merged on the owner's word: `main` is `1120ec6`. The owner
then asked how much it matters that the node a wallet synchronises with
is also asked for the decoys of a transaction, and decided, the same
day, that the concept's promise is to say what Veil does now, which it
does under "Network and anonymity" and "Known limitations", and that it
is put right in the release after 0.2.0: the transaction is to be built
through the node it is sent through. Nothing of that is written yet.
See the build plan in `docs/concept.md`.

## Environment notes

- Tests on a private chain and over Tor run on the owner's machine:
  Windows, inside WSL2 (Ubuntu 24.04), as Linux programs. The owner runs
  them and sends the log. While the app for the desktop was developed
  they also ran with `--windows` as Windows programs, and the rest of
  this note is about that; it matters again only if the desktop is taken
  up.
  A cloud session can build for Windows but cannot run the result: Wine
  does not start there. The machine's antivirus (ESET) flags the wallet DLL
  and `monerod.exe` as a coin miner; the owner has to allow each after it
  is rebuilt, and a run made while its question is open fails on loading.
  Once, loading the DLL failed there with Windows error 995 (operation
  aborted) in one test and worked in every other; if it comes back, the
  first thing to try is loading it from a Windows disk, not over the WSL
  file share. Twice, a test program of `veil_core` run as a Windows
  program ended with status 116 within its first second and passed when
  run again. Windows recorded a damaged heap both times (`0xC0000374`);
  the end of "Status" says what was tried for it. Its cause is open. `check.sh` asks Windows what it recorded about such an ending and
  runs the program's tests again one at a time, at the `offline` level
  too, and what that prints is the first thing to read if it comes
  back. Once, the tests of `veil_core` that open a wallet all
  stood for over a minute at the start of a freshly built test program
  and then went on; the one with a limit failed. The tests now load the
  wallet library before they time anything and say when that took long.
  Each run of `veil.exe` takes 15 to 20 seconds there before it does
  anything, from loading over the WSL file share and being scanned. Tor connects
  from that machine without bridges, so the `bridges` level shows there
  that a bridged connection works, not that it gets through a block.
- What a cloud session can reach depends on its environment's network
  settings, which the owner can change. The rule above about Tor and the
  daemon holds either way.
- The wallet library encrypted its connection to a node (TLS) when the
  node offered it, and `monerod` does; since patch `monero/0008` it does
  not, as Veil asks it. The stand-in's cuts count bytes, which was the
  only way while a request could not be read by its text.
- Flutter in a cloud session: the version pinned in `native/check.sh`,
  unpacked where `check.sh` looks for it (`~/veil-flutter`), with usage
  reporting switched off (`flutter --disable-analytics`,
  `dart --disable-analytics`) before anything else is run. The tools
  complain about running as root; that is harmless there.
- Android in a cloud session: `./check.sh --android ndk` and
  `--android offline` work there, and so does `wallet_lib/build.sh
  --android`. Nothing built for Android can be started there. The hosts
  an app's build needs (Google's and Maven's package servers, Gradle's)
  answered when asked. On the owner's machine the first of those
  downloads, the pinned NDK from `dl.google.com`, was answered with 404,
  once, cause unknown; the other hosts were not reached because the
  script stopped there.
- The wallet library can be built in a cloud session from source with
  `native/wallet_lib/build.sh` (about half an hour; install the packages
  listed at the top of the script first). Building it is fine; `monerod`
  from that build is not started there.
- CI results are readable from cloud sessions with `gh api`:
  `repos/XMStarter/veil-wallet/commits/<ref>/check-runs` for the outcome,
  `repos/XMStarter/veil-wallet/actions/jobs/<id>/logs` for a job's log.
- A GitHub account was suspended shortly after a CI job of this project
  connected to the Tor network. Treat the hosted-CI rule above as firm.
