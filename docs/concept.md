# Veil concept

Veil is a hot Monero wallet for Android. This document describes what it
does, how it protects the user, and how it is built. It was planned for the
desktop as well, and an app for Windows and Linux is in the code; that
app is no longer developed, and neither is anything for the Monero test
network, stagenet. Their code stays where it is ("Decided after the
first release").

## Idea

A wallet with four operations: create, restore, receive, send. All traffic
goes through a built-in Tor client. Every incoming payment arrives at a new
address. There are very few settings, because the safe behaviour is the
default and cannot be turned off.

Veil is a hot wallet: the keys live on a device that is connected to the
internet. It is meant for everyday amounts, not for savings.

## Priorities

In this order when they conflict:

1. **Reliability.** The user must not lose funds because of Veil.
2. **Simplicity.** A person who has never used Monero can receive and send.
3. **Anonymity.** Nobody on the network learns who the user is or what they
   own.

## Stack

| Layer | Choice | Why |
|---|---|---|
| Cryptography and transactions | The official Monero `wallet2` library, called through the `monero_c` FFI wrapper | Veil writes no cryptography of its own. Its transactions look the same as those of the official wallet. |
| Core | A Rust library that owns the Tor client and the wallet | The rules that protect the user (Tor only, fresh addresses, exact amounts) live in one memory-safe place that the interface cannot bypass. |
| Tor | Arti, the Rust implementation of Tor, embedded in the app process | No separate Tor app is needed. The code is memory-safe. |
| Bridges | obfs4, Snowflake, WebTunnel | Tor is blocked in a number of countries. Without bridges the wallet cannot connect there. |
| User interface | Flutter: one codebase, built for Android; its code for Windows and Linux is no longer developed | The Flutter and `monero_c` combination is already used by other Monero wallets. |

The fallback for Tor is the reference C implementation. It will replace Arti
if, at build time, Arti cannot run bridges on Android.

## Network and anonymity

- **Fail closed.** The app has no direct internet connection. If Tor is not
  running, the wallet does not work. It never falls back to a direct
  connection.
- **Onion nodes only.** The app ships with a list of public `.onion`
  Monero nodes, each run by somebody else. Nobody of this project has
  looked at how they are run; the owner chose sixty-one for the main
  network (see "Decided after the first release"), and the owner's run asks every
  node on the list whether it is there and whether it agrees with the
  others about where the chain ends. The app puts the list in an order
  made anew, at random, each time a wallet is opened, so that no node is
  everybody's first and a wallet goes to another operator most days.
  Which node a wallet synchronised with is not kept from one opening to
  the next: for one day, on 29 November 2026, a build for trying kept
  it, and the owner took that out again, because one operator would
  then have seen a wallet session after session. Before its first
  synchronisation after
  being opened, and after one that failed, it asks the first six of the
  list at once whether they are there, by a connection through Tor that
  is closed again with nothing sent, and begins with the first of them
  that is: a node that is down costs it no waiting. Only when none of the
  six is there are the next six asked, and so on. Those asked therefore
  see, each on a circuit of its own, that somebody looked, and the rest
  of the list sees nothing; only the one chosen is asked anything. If that node stops answering in the middle
  of a synchronisation, or says nothing for forty seconds, another one
  from the list continues it, and is the one asked first from then on.
  The user can set their own node, which is the most private option.
- **Local scanning.** Blocks are downloaded and scanned on the device. The
  view key never leaves it. Veil does not use light-wallet servers, because
  they require the view key.
- **A long scan does not hold the wallet.** The first synchronisation of a
  restored wallet can take an hour. Every ten minutes of it the wallet
  saves what it has scanned, so that a crash or a killed app costs
  minutes and not the hour. It was every two minutes at first; each save
  stops the scan, and a stop costs the batch of blocks that was on its
  way, which over Tor is the better part of a minute. Locking the wallet, showing an
  address or the recovery phrase do not wait for it either: the scan stops
  after the blocks it is working on, normally within seconds, and goes on
  afterwards or the next time the wallet is opened. A send asked for
  during a scan is built when the scan has finished, never from a wallet
  that has seen only part of the chain. If the last synchronisation
  failed, or there was none since the wallet was opened, the wallet
  synchronises first, and if it cannot, the send fails for that reason.
- **On a phone, an open wallet goes on outside the screen.** Android
  stops an app it cannot see within minutes, and a first synchronisation
  takes longer than anybody holds a phone. While a wallet is open the app
  therefore asks Android to keep it running, which Android does for an
  app that shows a notice. The notice says that a wallet is open, and
  whether it is synchronising, and nothing else: no amount and no
  address, and nothing at all on a locked screen. The phone is kept from
  sleeping only while the wallet connects, synchronises or sends. It all
  ends when the wallet is locked, which it does by itself as on a
  desktop. Going back from the first screen puts the app behind the
  others. Taking it off the list of recent apps closes the wallet in
  order, which saves what a synchronisation under way had scanned, and
  then ends the app the way Android ends any app; should closing take
  more than half a minute, the app ends all the same and the wallet is
  as it was last saved. From
  Android 15 on, Android gives such an app six hours a day outside the
  screen; after them the wallet waits until the app is opened. A phone
  that is set to stop the app outside the screen is not argued with: Home
  says so, and where in Android's settings that is changed. The app does
  not ask to be left out of the phone's battery saving.
- **Separate Tor circuits, and another node for sending.** Synchronisation
  uses one node. A transaction is handed to a different node, where one
  answers, on a circuit of its own, so that the node that is given the
  payment is not the one that serves the wallet's synchronisation. What
  this does not keep, as Veil is now: the transaction is built through
  the node synchronised with, which is asked for the outputs its rings
  are made of, the decoys with the coin that is spent among them. When
  the transaction then appears in the network, that node can match its
  rings with what it served and know that it was made by the session it
  serves. It does not learn who the user is, which Tor hides, nor an
  address or an amount; by the project's reading of the wallet library,
  one such request does not show it which of a ring's coins is spent
  either, while two do ("Known limitations"). What it learns is that
  this session spent, and which transaction it made. Most wallets that
  use a remote node give their one node all of that and the transaction
  as well. To be put right in the release after 0.2.0: the transaction
  is to be built through the node it is sent through, which is given it
  anyway ("Decided after the first release").
- **No third-party requests.** No analytics, no crash reports, no Google
  services, no push notifications. The one notice the app shows on a
  phone, that a wallet is open, is made on the phone and comes from
  nowhere. The one request that goes to somebody else's service is the
  price of XMR in US dollars. It is off by default. Switched on, it is
  asked through Tor, through an exit relay, of Kraken's public ticker,
  of CoinGecko if Kraken gives nothing, and of the exchange Hyperliquid
  if neither does. The question is the same for everybody and carries no
  address, no amount and no date; what a source learns is that somebody
  behind Tor asked what XMR costs. A price is for showing beside an
  amount and decides nothing.
- **Standard transactions.** Fee, ring size, and extra fields come from
  `wallet2` unchanged, so the wallet cannot be recognised by how its
  transactions look.

## Receiving: a new address for every payment

- Veil uses Monero subaddresses (they start with `8`). The primary address
  (starts with `4`) is never shown.
- The Receive screen shows one fresh subaddress as text and as a QR code.
  Once a payment arrives at it, the address is marked as used and the next
  one is shown. The code holds a payment link, `monero:` followed by the
  address, which other Monero wallets read.
- A new address is issued only after the previous one was used, or when the
  user explicitly asks for one, and the number of unused addresses in a row
  is capped. Otherwise a wallet restored from the phrase could miss payments:
  `wallet2` checks a limited number of addresses ahead (200 by default).
- Old addresses keep working. Funds sent to them still arrive.

## Sending

- The user pastes or scans an address, enters an amount, and sees a review
  screen with the fee and the total before anything is sent. A payment
  link, `monero:` followed by an address, is read like an address, with
  its amount if it names one. On a phone a code is read with the camera,
  on the device itself: the picture goes nowhere, and the camera is asked
  for the first time a code is to be read.
- The address is shown in groups of four characters with the beginning and
  the end highlighted, so it is easy to compare with the original.
- Before a transaction is handed to a node, the node is asked whether it
  is there. Public nodes are often down; one that does not answer is
  passed over, having been given nothing, and the next one is asked. If
  the only node that answers is the one the wallet synchronises with,
  the transaction goes through that one, on a Tor circuit of its own:
  a payment that cannot be sent is worse than a node that can guess that
  somebody spends. If no node answers at all, nothing was sent, and the
  wallet says so plainly; that can be tried again without any risk.
- If the connection is lost while a transaction is being handed to the
  node, the wallet does not know whether it went out. It says so, and
  looks for the transaction after every synchronisation, in blocks and
  among the transactions nodes are still holding. If it finds it, the
  payment is shown as sent. Until then it sends nothing else, because a
  second send could pay twice. If a synchronisation five minutes or more
  after the attempt still does not show it, the wallet says that it most
  likely never went out and lets the user send again, with the warning
  that the recipient is paid twice if the first one arrives after all. It
  never reports such a send as failed by itself. The wallet writes such
  a payment to disk the moment it happens, so that it is remembered when
  the app is closed or killed, and takes it up again the next time it is
  opened.
- A payment goes out as one transaction or not at all. A wallet with
  very many small coins may need several transactions for a large
  amount; these would be sent one after another and could go out in
  part. Such a payment is refused, with the advice to send less.
- Pressing Cancel never takes back a payment that has been sent. If the
  two meet, the payment stays shown as sent.
- An amount is written with a point or a comma for the decimals. A comma
  followed by exactly three digits, as in `1,250`, could also mean a
  thousand and more, and is refused.
- The wallet library chooses which coins to spend and takes them from a
  single subaddress as long as that one holds enough. If coins from
  different addresses have to be combined, the review says so, because
  combining them can link those addresses.

## Recovery phrase and storage

- **Creation.** A new wallet gets a 16-word Polyseed phrase with the creation
  date encoded in it. Its files are written only once Tor has started,
  so a failed start leaves nothing behind. Restoring therefore does not require the user to
  remember a block height, which is the main cause of "restored but the
  balance is zero" complaints.
- **Showing the phrase.** It is shown once and then verified by asking for a
  few of the words. On a phone, no picture can be taken of the app while
  a phrase is shown or typed: no screenshot, no recording, and no preview
  among the recent apps. Every other screen can be photographed, which is
  how a problem gets reported.
- **Restoring.** Both Polyseed (16 words) and the classic Monero phrase
  (25 words) are accepted. For the classic phrase the app asks for an
  approximate creation date. (For now it asks for a block number instead:
  the core cannot turn a date into a block yet.)
- **Damaged files.** The keys are in a file of their own that is written
  when the wallet is made and again only when its password is changed. If
  the file that holds the wallet's view of the chain is damaged, the
  wallet opens from the keys and scans the chain again. The user's own
  nodes were in that file and are gone with it: the wallet says so and
  does not go to the public nodes by itself, but waits to be told to
  synchronise or to be given nodes again. A record of a payment whose
  outcome was unknown is lost the same way.
- **One wallet, one window.** While a wallet is open, a second window of
  the app, or the command-line tool, does not open it: two programs on
  the same files would overwrite each other's view of the chain. The
  second is told that the wallet is open elsewhere.
- **A wallet that cannot be saved.** If the wallet cannot be written to
  disk, it says so for as long as that lasts, and again when it is
  closed, instead of looking like any other wallet until what it learned
  is gone.
- **Changing the password.** Whoever knows the current password can set a
  new one. The keys file is written again under it, as a new file that
  takes the old one's place, so that an interruption leaves a wallet that
  opens with one password or the other.
- **Removing the wallet.** The wallet can be taken off the device: its
  keys, its data, and what the app remembered about it. It asks for the
  password and says first that only the recovery phrase brings the wallet
  back. The funds are not touched; they belong to whoever has the phrase.
  Nothing of the wallet lies anywhere but in its own folder: the wallet
  library would keep a database of its own outside it, shared by every
  Monero wallet on the machine, and Veil's build of the library does not
  make it.
- **Encryption.** The wallet file is encrypted with the user's password.
- **A fingerprint or a face instead of the password,** on a phone, for
  whoever switches it on; it is off until then. The wallet itself knows
  only its password, so the phone keeps the password: encrypted with a
  key that Android makes and holds in the phone's secure hardware, that
  never leaves it, and that works for a single use right after the phone
  has recognised a fingerprint or a face it counts as strong. Veil writes
  no cryptography for this either; the key, the cipher and the
  recognition are Android's. A phone without such hardware, or with an
  Android before 11, does not offer it. What it costs is said before it
  is switched on: whoever the phone recognises can open the wallet and
  send from it. It opens the wallet and nothing more: the recovery
  phrase, a new password and removing the wallet ask for the password,
  as does switching this on. A new password switches it off, because the
  phone would keep the old one. When the fingerprints or faces on the
  phone change, Android destroys the key, and the wallet opens with the
  password until it is switched on again. Removing the wallet removes
  what the phone kept.
- **On-device protection.** A way to lock the wallet at any time and
  auto-lock. An address that was copied is taken out of the clipboard a
  minute later, if it is still what the clipboard holds; a phone lets an
  app look into the clipboard only while it is in front, so there it can
  take until the app is opened again. On Android the wallet's files are
  copied to no backup and to no other device. A locked wallet
  is closed: Tor is stopped, and only the password opens it again. The
  wallet locks itself after five minutes without use; that can be set to
  one, fifteen or sixty minutes, and not switched off. It does not lock in
  the middle of a synchronisation, which a long first scan would otherwise
  never finish, and locks as soon as that is over. A phone that slept
  through that time locks the wallet the moment the app is in front
  again: the time is the clock's, and a sleeping phone's timers stand
  still. The recovery phrase is shown again only for the password.
- **What the wallet remembers besides funds.** The user's own nodes and a
  payment whose outcome is unknown are kept inside the wallet's data
  file, encrypted with it: which node somebody uses and which
  transaction is theirs is nobody else's business. Language, theme,
  auto-lock and bridges are kept in a plain file: they are no secret, and
  bridges have to be known before a wallet is open. The file is replaced
  whole when it is saved, so the app being ended in the middle leaves the
  old one.
- **A lost connection is put down to the bridges where there are
  bridges.** Tor finds out that it cannot reach its network when it
  cannot reach the first relay, and with bridges that is a bridge. One
  that does not answer looks the same as a device without a network. So
  a wallet opened through bridges says that Tor cannot get through the
  bridges that are set, and that one may not be answering, before it
  names the device's own connection.
- **Other bridges, and Tor starts from nothing with them.** Tor
  remembers which of its bridges worked, and the Tor library does not
  take a bridge back that was out of the settings in between: it went on
  avoiding the bridges that had worked. So what Tor remembers of bridges
  is kept for one set of bridges and dropped when the set changes. What
  it remembers without bridges is kept apart and stays.
- **Bridges are within reach before Tor starts.** Making a wallet,
  restoring one and opening one all start Tor, so the screens they begin
  on lead to the bridges: on a network that blocks Tor there would
  otherwise be no way to a wallet at all.
- **Settings that cannot be read are not taken for no bridges.** If the
  settings file is there and cannot be read, or its bridges cannot, the
  app does not know whether there were bridges, and without them Tor is
  connected to directly. It says so on a screen of its own, before any
  screen that starts Tor, and goes on only when the user has set bridges
  again or said that there are to be none. No file at all is how every
  installation begins, and nothing is said then.

## Screens

1. **Start:** Create wallet, or Restore from recovery phrase, and a
   quiet way to the Tor bridges.
2. **Home:** balance, sync status, Tor status, Receive and Send buttons,
   the latest five payments and the way to the journal.
3. **Journal:** every payment, newest first, by month.
4. **Payment:** one payment, with its exact amount, its fee and the
   identifier of its transaction.
5. **Receive:** QR code and address.
6. **Send:** address, amount, then a review screen with the fee.
7. **Settings:** node, Tor bridges, password, on a phone a fingerprint
   or a face in its place, auto-lock, show recovery phrase, theme,
   language.

See [design.md](design.md) for the visual language.

## Build plan

Each step is written with tests that need no network, and ends with an
acceptance run on the owner's machine before the next step starts. What may
run where is set out in [development.md](development.md). Steps 1 to 6 are
written as they were planned and done, with the desktop and with stagenet
in them; step 7 is what holds since.

1. **Core without a user interface.** `wallet2` plus Tor as a command-line
   tool on the Monero stagenet: create, restore, sync over `.onion`, send.
   1. *Checks in one command.* A script with the levels `offline`,
      `regtest`, `tor`, and `stagenet` that writes a log. The levels that
      touch a network refuse to start inside hosted CI. First hosted CI run,
      on Linux and Windows.
   2. *Wallet through Tor.* The piece that points the wallet library at the
      Tor component's SOCKS listeners and fails closed without them. Tested
      against a stand-in proxy first, then on a private chain and over Tor.
   3. *Command-line tool* on stagenet.
   4. *Bridges:* obfs4, Snowflake, WebTunnel. This moves ahead of step 1.2 if
      the owner's machine cannot reach Tor without them.
   5. *Wallet library for Windows.* Until it exists, wallet tests on Windows
      run inside WSL2. It has to be done before step 3.
2. **Reliability tests.** Automated tests for restoring, and for behaviour
   when Tor drops, the node changes, or the process is killed in the middle
   of a write. The wallet file is saved atomically. The scenarios run
   against stand-ins without a network, and are repeated on the real network
   on the owner's machine.
3. **User interface** on top of the finished core, desktop first. Until
   the release steps the app works on stagenet only, like the command-line
   tool.
   1. *The core for an app.* The core is one thread that waits for a node.
      A layer on top runs it on a thread of its own, takes commands, and
      keeps a picture of the state an interface shows: Tor, synchronisation,
      balance, addresses, history, a send under review. Tested against the
      stand-ins and on a private chain.
   2. *Bridge to the interface.* A small C interface to that layer, like the
      Tor component's, and the Dart side of it. Commands and state cross it
      as text, so nothing is generated and no bridging package is needed.
   3. *App shell.* The Flutter project, the visual language of
      [design.md](design.md), English and Russian, tests of the screens,
      and hosted CI compiling it for Linux and Windows.
   4. *Start:* create a wallet, show and check the recovery phrase, restore,
      set a password.
   5. *Home and Receive.* The balance, Tor and synchronisation in words,
      recent activity; the address as a QR code and as text, copied or
      replaced by a new one. The app synchronises by itself while the
      wallet is open. With it, in the core: a synchronisation that can be
      stopped and that saves along the way.
   6. *Send:* form, review, confirmation, and the case where the outcome is
      not known. With it, in the core: the total and the addresses whose
      coins are spent, for the review; a lack of funds as a problem of its
      own kind; and the search for a transaction whose outcome is unknown.
   7. *Settings:* node, bridges, password, auto-lock, recovery phrase,
      theme, language, and removing the wallet. With it, in the core: the
      password checked and changed, the user's own nodes and a payment
      whose outcome is unknown kept in the wallet, and bridges through the
      C interface.
   8. *The app on Windows:* the build from hosted CI with the wallet library
      next to it, run on the owner's machine.
4. **Android.** The same core and the same app on a phone, on 64-bit ARM.
   1. *The core for Android.* The core and the wallet library built for
      Android from a desktop, with `check.sh --android`, and hosted CI
      building the core for Android. Nothing built this way is run yet.
   2. *The app on a phone.* The Android side of the app with the core and
      the wallet library inside the package, the wallet in the app's own
      storage, a build without Google services, installed on the owner's
      phone: from a new wallet to a payment on stagenet.
   3. *What a phone asks for.* No screenshots of the recovery phrase, no
      cloud backup of the wallet, the clipboard cleared after an address
      was copied, Share on Receive, scanning a code on Send.
   4. *Background synchronisation.* While a wallet is open the app is
      kept running outside the screen by a service with a notice, and the
      phone awake while the wallet is busy; the auto-lock by the clock;
      and what Android's battery restrictions do to all of it.
   5. *Biometric unlock* through the hardware-backed key store: the
      wallet opened for a fingerprint or a face, where the user switches
      that on.
   6. *Bridges on Android:* the app carries a transport program, built
      from source, and Tor starts it from the app's package.
5. **Hardening.**
   1. *Leak check.* The tests that need no network, and those on a
      private chain, run once more with every network call recorded. In
      them Tor is a stand-in on the machine, so no call may name an
      address anywhere else, and no name may be looked up.
   2. *Fuzzing* of everything that reads text from outside: addresses and
      payment links, amounts, nodes, bridge lines, recovery phrases, the
      requests of the C interface, the first bytes of a connection to
      Tor's listeners, the app's settings file, and what a node answers.
      Thousands of made-up inputs each, from a seed, with something that
      has to hold for every one of them. It is not guided by which code an
      input reaches.
   3. *External audit.* What an auditor needs to begin: what is in scope,
      what the wallet defends against and what it does not, and how to
      build it and run its checks. It is [audit.md](audit.md). The audit
      itself is the owner's to commission, and the owner put it off on
      3 December 2026.
6. **Release.** Open source, reproducible builds, signed APKs. The code
   has been public from the start. What is left, in six parts; what the
   owner decided for them is under "Decided for the release":
   1. *What a package owes others.* A package with the wallet library,
      the transport program and the core inside hands on other people's
      work under their terms: the licence texts travel with it and are
      shown in the app, with the version and the place where the source
      of exactly that build is.
   2. *The same build twice.* Each part of a package built twice from
      the same commit, in different folders, and compared byte for byte;
      what does not come out the same is put right or said.
   3. *Signed packages.* A key for releases, which no machine but the
      owner's ever holds, a script that signs with it there, and what a
      user compares a download with.
   4. *The main network.* Until here the app and the tool knew stagenet
      only. Which network an app is for is said when it is built and
      nowhere else: a build that is told nothing is for stagenet, so no
      app holds real money by an oversight, and the tests are built that
      way. A wallet of each network has a folder of its own. The core is
      told the network with every wallet it opens and has a list of
      public nodes for each. An app for the main network says, where a
      wallet is made or brought back, that the money is real and that
      nobody outside has audited Veil. On Android a build made for
      trying is an app of its own beside the released one, so that it
      can never be installed in its place. The command-line tool stays
      on stagenet. The first release is for the main network.
   5. *F-Droid.* Its description of the app and its recipe, which builds
      everything from source on F-Droid's machines. Left out for now, by
      the owner's decision: a release is a file to download.
   6. *The release.* A version, what it says about itself, where it is
      downloaded from, and where a finding about its security is sent.
      For Android first, then for Windows, as first planned. Version
      0.1.0 for Android was released on 27 November 2026 and 0.2.0 on
      3 December 2026 ([releases.md](releases.md)); by the owner's
      decision of that day there will be no release for Windows.
7. **Android, the main network.** Since the first release the work goes
   into the app that is released: Veil for Android on the main network.
   The app for the desktop and everything for stagenet are no longer
   developed, with their code left in place ("Decided after the first
   release"). A change is accepted by the checks as Linux programs
   on the owner's machine and by the app on the owner's phone, and a
   release is made in the order of [development.md](development.md),
   "Making a release". The release after 0.1.0 is 0.2.0, by the
   owner's word of 3 December 2026: what is under "Decided after the
   first release", the bridges out of the interface among it. Its text
   says nothing about bridges to users of 0.1.0: the owner said the same
   day that nobody has installed 0.1.0 and that the bridges were taken
   out safely.

## Known limitations

- **Sync over Tor is slow.** A new wallet's first sync covers about a week
  of blocks, as a safety margin around its creation date. Restoring an old
  wallet can take hours.
- **A remote node cannot steal funds,** but it can delay transactions and try
  to feed the wallet distorted data. Choosing randomly among several nodes
  reduces this. Running your own node removes it. Helpers, the nodes that
  serve blocks besides the one synchronised with, are held to its blocks
  but not to the bodies of its transactions ("Blocks from several nodes
  at once").
- **The node a wallet synchronises with can tell which transaction is
  the wallet's,** because the transaction is built through it; to be put
  right in the release after 0.2.0 ("Network and anonymity", "Separate
  Tor circuits, and another node for sending").
- **A hot wallet is not protected against a compromised device.**
- **A payment that is built twice can show a node which coin it spends.**
  A transaction hides the coin it spends among decoys, which the wallet
  asks its node for. The official wallet writes down which decoys it
  chose, in a database outside the wallet's folder, and takes the same
  ones again. Veil keeps no such database: it would stay behind when the
  wallet is removed and show that a Monero wallet was used on the device,
  and a damaged one would keep every wallet from opening. So when a
  payment is reviewed, cancelled and made again, or sent again after a
  failure, the node is asked twice, and the coin is what the two requests
  have in common. The node learns which earlier transaction the money
  came from. It learns no address and no amount.
- **Polyseed is not supported by the official Monero GUI wallet.** Feather,
  Cake, and several other wallets do support it.

## Decided for the release

The owner decided these when the release step began.

- **The transport program stays in the package for Android, on its own
  terms.** lyrebird is under the GNU General Public License, version 3 or
  later; Veil is under the MIT licence. They are separate programs, and
  Tor starts the one as a process of its own, so Veil's code stays as it
  is licensed. A package with lyrebird inside hands that part on under
  lyrebird's terms: its licence texts go with the package, and the
  source of exactly that build is named, which is the commit of this
  repository with the script that builds lyrebird from the commit it
  pins. The same holds for the wallet library, part of which is under
  the GNU Lesser General Public License. Nobody who knows licences has
  looked at how this is done.
- **The first release is for the main network.** Veil holds real money
  from its first release on, without an audit by anybody outside before
  it. What that means for whoever uses it is in the
  [disclaimer](../DISCLAIMER.md) and has to be said where the app is
  downloaded and in the app. Until the part of the release step that
  brings the main network, the app and the tool still know stagenet
  only.
- **The name stays, and so does what Android knows the app by.** Veil,
  and `io.github.xmstarter.veil`. The identifier can never change once
  people have the app. That "Veil" is also the name of an existing
  cryptocurrency stays a risk the owner has taken.
- **The public nodes of the main network are five.** (Twenty and then
  sixty-one since 2 December 2026: see "Decided after the first release".) A wallet without a
  node of the user's own goes to public ones that are onion services,
  each run by somebody else: plowsof, Rucknium, HashVault, SupportXMR,
  and one whose operator we do not know. They are from the public list
  at monero.fail, and the owner chose them after a run in which every
  one of them had answered through Tor and named the same height; a
  sixth that was not there was taken off. A node cannot take funds. It
  can hold a transaction back, show a wallet a chain that is not the
  real one, and see when a wallet behind Tor is in use; the node a
  payment is handed to sees that payment. Nobody of this project knows
  the people who run these or has looked at how they do.
  `./check.sh tor` asks each whether it is there and whether it agrees
  with the rest; a node of the user's own replaces them all.
- **The first release is for Android only; Windows is put off; F-Droid
  is left out.** (There will be no release for Windows: see "Decided
  after the first release".) A release is a file on the repository's
  releases page.
  There is no release for Windows yet and no date for one: the app for
  Windows is built from source, and what a release of it would take is
  under "Open decisions", "Packages for the desktop". A listing in
  F-Droid means a recipe of our own kept up on F-Droid's terms and a
  review that takes weeks, and the owner does not want that now. Nothing
  in how a release is built stands in the way of one later: the package
  is the same for everybody who builds the commit.
- **A release is built a second time by hosted CI**, started by hand, and
  the two checksums are compared before anything is signed. That puts
  the compiling of the wallet library for Android into hosted CI, where
  it had been kept out since an account was suspended; the owner took
  that risk for a second build by a machine that is nobody's.
  `docs/development.md`, "Hosted CI and the hosting account".
- **The first release goes out without anybody who knows licences having
  looked at it.** The owner had meant to ask first and decided to release
  as it is; a release says so. (Nobody is to be asked: see "Decided after
  the first release".)
- **A finding about security goes through GitHub's private report** for
  the repository ([SECURITY.md](../SECURITY.md)), so that the owner
  publishes no address.
- **The key for releases never leaves the owner's machine.** Android
  takes an update only from the key the app was first signed with, so
  that key is the app for as long as it exists, and whoever has it can
  hand out a Veil of their own. Releases are signed on the owner's
  machine by a script; hosted CI is never given the key.

## Decided after the first release

The owner decided these on 29 November 2026, when the work on the release
after 0.1.0 began.

- **The work goes into Veil for Android on the main network.** That is
  the app that is released and that holds people's money, and it is the
  only one that is developed.
- **The app for the desktop, for Linux and for Windows, is no longer
  developed.** The owner's reason is that it takes too much. No app for
  the desktop is released, tried or promised. What it took, by the
  project's own notes: every step was accepted a second time as Windows
  programs, on a machine where each rebuilt wallet library has to be
  allowed in the antivirus by hand, and several of those runs stopped
  for faults of that arrangement and not of the wallet.
- **Nothing is developed for stagenet any more.** The owner's reason is
  that stagenet works unreliably. By the notes: of the four public
  stagenet nodes two once did not answer, and the two public faucets
  stopped serving, so an app on stagenet showed faults that were the
  test network's. Nothing is built or tried on stagenet, and there is
  one package: the app for Android for the main network. A build of it
  for trying is "Veil preview", which stands beside the released app on
  a phone; `check.sh` builds no app for Android unless it is told the
  main network. What that costs: a payment tried by hand on a phone is
  made with real coins, in small amounts, by the owner.
- **Nothing is taken out of the code.** What was written for the desktop
  and for stagenet stays in the repository as it is: the app's code for
  Linux and Windows and the scripts that build and try it (`check.sh
  --windows`, `windows-app.sh`); the name of stagenet in the core and
  the app, with its list of nodes, its folder for a wallet, its
  identifier on Android and its words on the screens; the command-line
  tool, which knows stagenet only, with its tests; and the `stagenet`
  level of `check.sh`. No run asks for any of it and nobody keeps it
  working, so it can stop working without anybody seeing it; the code
  for Windows is no longer compiled by anything.
- **The tests are left as they are, except those that are about the
  desktop directly.** The tests of the core run as Linux programs, as
  before: nothing built for Android can be run on a desktop, so Linux is
  where the core is tested at all, and that is no part of the desktop
  app. What is no longer made is what was about the desktop itself: the
  run of the checks as Windows programs, and the job of hosted CI that
  built and tested on Windows and kept the app for Windows. One test
  changed for stagenet's sake: the `bridges` level ended with the
  command-line tool synchronising on stagenet through bridges, and ends
  with a new, empty wallet on the main network doing so instead; the
  tool's own test is kept, under the `stagenet` level.
- **The first screen of the app carries no warning.** Until the release
  after 0.1.0 an app for the main network said on its first screen that
  the wallet holds real money, that nobody outside the project has
  audited Veil, and not to keep more in it than one can afford to lose.
  The owner took that off the first screen. The same words stay under
  About Veil, which is reached from Settings with a wallet open, and
  what they say stays in the [disclaimer](../DISCLAIMER.md), in the
  README and on a release's page. So somebody who installs the app and
  makes a wallet is not told any of it by the app before the wallet
  exists.
- **The price of XMR in dollars, from three sources, through Tor.** The
  wallet's page says under the balance and under each payment what it is
  worth in US dollars, at today's price, where the user has switched
  that on in Settings; it is off as the app comes. The owner named the
  sources and their order: Kraken's ticker, CoinGecko as the second, and
  the middle price of XMR's perpetual contract on Hyperliquid as the
  last resort, which is a contract's price and follows the coin's
  without being it. The first that answers is believed and the others
  are not asked. This is the first thing in Veil that leaves the Tor
  network: none of the three is an onion service, so the question goes
  out through an exit relay, with TLS from the app to the host. The
  hosts and the requests are written into the Tor component and cannot
  be named by anything else, and the listeners the wallet library uses
  still serve onion services only. What it costs: three companies can
  see that somebody behind Tor asks for the price of XMR, and when; and
  a source can name a wrong price, which the app would show. Nothing is
  paid, refused or rounded by a price. Two of the three stand behind a
  service that is known to turn Tor away at times. In the first run of
  the `tor` level with them, on the owner's machine, all three answered
  through Tor at the first try.
- **A journal of every payment, and amounts in lists with eight places
  at most.** Until then the wallet's page listed the latest twenty
  payments and nothing led to the ones before them. By the owner's
  decisions of the same day: the wallet's page shows the latest five,
  and a screen of its own, the journal, shows all of them, newest
  first, by month. In those two lists an amount of XMR is written with
  eight decimal places at most, rounded to the nearest, with no zeros
  added for the look of it; `1.00` and `0.10` keep their two places, as
  everywhere in the app. An amount that would round to nothing is
  written exactly, so that no payment reads as zero. The balance stays
  exact, and so does everything on Send, where a payment is confirmed:
  the rounding is a way of writing in two lists, done in the app in
  whole numbers, and the core reports every amount exactly as before.
  What it costs: an amount in a list can differ from the payment by up
  to half of a hundred-millionth of an XMR, and the amounts in a list
  need not add up to the balance to the last digit. The exact amount of
  a payment is on a screen of its own, which the owner decided as a
  second step and which a row leads to when it is pressed: the amount
  to its last place, when, the state, the network fee of a payment that
  went out, the address a payment came to, the block, and the
  identifier of the transaction, which can be copied and is taken out
  of the clipboard a minute later. Whom a payment went to is not shown:
  the core does not report it, and a wallet restored from its phrase
  does not know it. What the identifier costs: whoever is given it, a
  website that looks transactions up included, learns which transaction
  the user is interested in only when the user takes it there, and the
  screen says both: that looking at a payment in the wallet tells
  nobody anything, and what copying its identifier to a block explorer
  tells that website. A filter and a search are not made.
  One kind of entry is left out of the lists, by the owner's word of
  the same day that fees are not to stand there as entries of their
  own: a transaction that paid nobody but the wallet itself, which the
  wallet library reports as having gone out with an amount of nothing
  wherever the wallet looking at it did not make it, after a restore or
  with the same wallet open in another app. Its fee is taken off the
  balance all the same, and no entry of a list then accounts for it.
  That reading of the owner's word was the session's, made from the
  code and not from what the owner saw on the phone; the owner
  confirmed it on 1 December 2026.
  What a restored wallet lists is in the next point.
- **A restored wallet's journal begins with the restore.** Decided on
  2 December 2026. A wallet restored from its phrase scans the chain
  from its creation date, and the same scan that finds its balance would
  find its payments too, received and sent; the journal on the device
  it is restored to starts clean all the same, and lists only what came
  after the restore. The balance is whole, as before. Where the journal
  begins: with the block after the last one the first node asked after
  the restore named as the end of its chain, which the wallet keeps in
  its data file as a note (`veil.journal_from`); until a node has
  answered, nothing in a block is listed. A payment in no block yet,
  waiting or failed, is listed. A wallet made on the device lists
  everything, and so does one restored before this was decided. What
  this gives: the device a wallet is restored to shows nothing of what
  the wallet did before, and nothing that came back half, a payment
  without its payee or one to the wallet itself. What it costs: the
  journal says nothing of where the balance came from, and the screen
  of one payment cannot be had for a payment before the restore. A first
  node that names a height above the real end of the chain keeps the
  payments of the blocks between out of the journal, though not out of
  the balance. A data file that has to be rebuilt from the keys loses
  the note, and the journal then lists everything again. What never
  came back anyway, being only in the old device's data file: sends that
  failed, the note of a send whose outcome is unknown, and the user's
  own nodes; and for a phrase of 25 words restored from a height later
  than its first payment, the payments before that height are missing
  from the balance as well. That the balance and the next address of a
  restored wallet are those of the original is tested on a private
  chain, and so is that its journal lists a payment after the restore
  and none before it.
- **A new wallet begins a week back.** Decided on 1 December 2026. The
  wallet library starts a new wallet a month before where it reckons,
  from the date, that the chain ends, as a margin for a clock that is
  wrong and blocks that came slower or faster than meant; over Tor that
  month is the most of a first synchronisation. A wallet that did not
  exist cannot have been paid, so on the main network Veil starts it a
  week back and writes that into the wallet's keys file
  (`Wallet::create`). What is given up: a device clock more than about a
  week ahead starts the wallet after the chain's end, and the first
  payments to it are not seen until its phrase is restored, which
  begins a month before the date inside the phrase. Nothing is lost
  with it. Proposed with it and not taken: two days, which leaves a
  clock less room; starting from the lower of the date's reckoning and
  a node's word, which would have needed a node before the wallet is
  made. Restoring is not changed, nor is stagenet, whose reckoning the
  library itself says is far off. Also decided that day, and not taken
  up: choosing a node or a Tor circuit by measured speed, smaller
  batches of blocks, and synchronising a locked wallet.
- **The public nodes of the main network are twenty, and a wallet asks
  six of them at a time.** (Sixty-one since the evening of that day: see
  the next point.) Decided on 2 December 2026, after the owner's
  run of `./check.sh nodes`, which asked every onion node of the main
  network in monero.fail's list through Tor whether it is there, where
  its chain ends and how fast it serves blocks. The twenty are the
  fastest of that one measurement among those that took a connection,
  agreed with the others and served blocks, one of each group of names
  that plainly belong to one operator. HashVault stays; plowsof stays
  under another of its names, which answered at once where the old one
  often did not; Rucknium and SupportXMR took no connection in that run
  and had come and gone before, and are taken off, as is the node
  beginning `xmrnodei`, by the owner's word. Who runs the other
  seventeen is not known: an onion name that is no word tells nothing,
  and one operator can have several. What is gained: each session asks
  the first six of a list in an order new each time, so a given operator
  sees about three openings in ten where each of the five saw every
  one, and a group in which no node answers is rare. The next six are
  asked only then.
- **The public nodes of the main network are fifty, and then sixty-one.**
  Decided on the
  evening of 2 December 2026, by the same rule as the twenty, from the
  owner's next run of `./check.sh nodes`, in which 152 of 157 candidates
  took a connection: the fifty fastest that agreed with the others on
  where the chain ends and served blocks to the end of their minute, one
  of each group of names that plainly belong to one operator, and only on
  the ports of the main network (18081, 18089). They served the newest
  blocks at 283 to 721 kB/s in that one measurement. Eleven of the
  twenty are among them; nine are not: HashVault, which took a
  connection and served no block in that run, the node beginning
  `monerof5`, which took none, and seven that were slower than the
  fiftieth. Every name beginning `xmrnode` stays off, by the owner's word
  of 1 December. What it changes: a session still asks six at a time,
  in an order new each time, and twelve of the list serve blocks besides
  the sync node, so a given operator sees fewer openings than with
  twenty; who runs most of the fifty is not known. The owner then kept
  the nine as well, and let in nodes on port 80, which the list had been
  held from by a check of Veil's own and nothing else: the port of an
  onion service is whatever its operator chose, and whether a node is of
  the main network is shown by its chain. That added the two of the
  measurement that were only on port 80 and fast enough, `4el55cip` and
  `gigachad`, at 405 and 301 kB/s, and the list is sixty-one.
- **Blocks a hundred at a time.** Decided on 2 December 2026, where on
  1 December smaller batches had been put off. A node sends up to a
  thousand blocks in one answer unless asked for fewer, and a
  synchronisation can be stopped only between two answers: after a
  password, to lock, to send or to save, the app waited for the answer on
  its way, minutes over Tor, and the library then threw it away. A
  wallet now asks for a hundred (`veil_wallet`'s README, "Blocks a
  hundred at a time"). That takes a patch to the wallet library, and so a
  library built again. It costs a round trip through Tor for every
  hundred blocks, reckoned at a few per cent of a synchronisation and not
  measured; if the phone shows more, two hundred is the next to try.
- **Blocks from several nodes at once.** Decided on 2 December 2026, where
  on 1 December it had been put off, and without the measurement that was
  offered first. While a synchronisation has a way to go, twelve other
  nodes of the list ("helpers", three as first decided, seven by the
  owner's word of the same day and twelve by a later one) serve blocks
  at the same time as the node synchronised with, each on a connection
  and a Tor circuit of its own; with bridges one, since everything then
  goes through the one bridge. Each takes the next chunk of blocks
  nobody is fetching as soon as it is done, so the faster fetch more, and
  none runs further ahead of the wallet than two chunks for each node at
  work, sixteen in all at most. A chunk is a hundred blocks where the
  way is long, and fewer, twenty at the least, where it is short, so
  that every node at work has two; and the first answer of the node
  synchronised with is no larger than a chunk where helpers will come.
  So a way of some hundred blocks or more, a wallet opened again after
  three or four hours, is shared too, where at first only one of three
  hundred or more was, and the node synchronised with alone fetched
  whatever was shorter. As soon as that node has said that the way is
  that long, the helpers that will be asked are asked whether they are
  there, so that Tor has found its way to each when the wallet library
  connects a moment later; they learn nothing by it that they would not
  learn seconds later from serving. An answer the
  wallet waits for that is twice as late as usual is fetched once more
  by a node with nothing else to do. A helper that fetches at under a
  third of the others' median speed after two answers, says nothing for
  forty seconds, or sends anything wrong is left, and the next of the
  list takes its place, six at most for one node synchronised with. The
  list is the session's, in its random order; nothing of a node's speed
  is kept. The node synchronised with is never left for being slow.
  What is checked: every block a helper sends has to be the block of the
  list of hashes the node synchronised with gives, and a block's hash
  covers its header, its coinbase and the list of its transactions; the
  numbers of the outputs, by which the wallet spends its own, have to go
  on without a gap from those before them. What is not: the bodies of
  the other transactions, which come pruned and without what would bind
  them to their block, from every node, the one synchronised with
  included. A helper could therefore hide a payment in the blocks it
  serves, as that node can; it cannot take one or make one up, and a
  restore or a synchronisation through other nodes finds what was
  hidden. A check of samples of the helpers' answers against the node
  synchronised with was offered and put off. Two helpers that find
  another chain than the node synchronised with make that node the one
  that is left, and the next candidate takes over; until a helper has
  found that node's chain to be its own, the wallet takes nothing from
  it beyond its first answer, for a minute at most, because the wallet
  library undoes no more than a hundred blocks of another chain. The
  last twenty blocks before the top of the chain come from the node
  synchronised with alone. What it costs: up to thirteen operators of
  the list, not one, see that somebody synchronises and from about where,
  and with the short ways shared that is nearly every opening of a
  wallet after a few hours, not only the long ones. A
  payment goes through a node that served none of the blocks wherever
  one answers. How much faster it is was not measured before it was
  written; by the speeds measured on 1 December, half the nodes at
  323 kB/s or more, a week of blocks takes a few minutes with four nodes
  where it took six to fifteen with one, if Tor's first relay, which all
  the circuits share, carries that much; with eight nodes at a time that
  first relay is the more likely limit. How many helpers is a constant of
  `veil_core` (`HELPERS_AT_ONCE`). The wallet holds up to sixteen chunks
  that it has not scanned yet, with chunks of a hundred blocks some forty
  megabytes at the 26 kB a block the `tor` level measured on 2 December
  2026, and more on days of larger blocks (the eighty first written here
  were reckoned from 54 kB a block, which turned out to be mostly what
  comes before a wallet's start), however many helpers there are; with
  twelve that is one or two for each node at work. On the phone the
  owner found the first synchronisation several times faster with the
  package that has
  seven helpers, answers of a hundred blocks and no TLS together: about
  two minutes for a new wallet, so for a week of blocks, some 210 to
  270 MB by the sizes the `tor` level measured, which is about two
  megabytes a second, reckoned and not measured. Which of the three did
  how much is not known.
- **No bridges in the app, for now.** Decided on 2 December 2026. No
  screen of the app shows Tor bridges or leads to where they are set, and
  a wallet is opened without the bridges the settings file may hold,
  which stay in it as they are; settings that cannot be read are then no
  reason to stop before a wallet is opened. Everything else about
  bridges stays as it is: the core and the Tor component take them, the
  package carries the transport program, and the app's screens for them
  are kept behind one switch (`WalletBackend.bridgesOffered`) and tested
  with it on. What is given up meanwhile: a user on a network that blocks
  Tor cannot reach it from the app. On the owner's word of the same day
  bridges are to stay ready to be offered again at short notice: that is
  `bridgesOffered: true` where `app/lib/main.dart` makes the backend, and
  the tests of the screens for bridges run all the while so that the way
  back is known to work. The owner's reason for taking them out, said on
  3 December 2026, is that the measurements of speed through bridges
  were not good enough; the project's own runs had found a
  synchronisation through obfs4 bridges some three and a half times
  slower than one without them. So the bridge lines the tests go through
  are not kept up either: one of the four obfs4 lines,
  `212.83.43.95:443`, is no longer among those the Tor Project serves,
  and it stays in the list until bridges come back and the `bridges`
  level fails for it. Someone who set bridges in 0.1.0 would open
  the wallet without them after an update; by the owner's word of 3
  December 2026 nobody has installed 0.1.0, so the text of 0.2.0 does
  not say it.
- **No TLS on a node's connection.** Decided on 2 December 2026. The
  wallet library tried TLS on every connection to a node, although Veil
  asked it for none, and for that made a key of its own each time the
  wallet was pointed at a node, RSA of 4096 bits, which takes up to
  seconds and on a phone more; a patch makes it do as it is asked
  (`monero/0008`), and the helpers' connections carry none either. Veil
  reaches nodes only as onion services, which encrypt the connection end
  to end and are authenticated by their name. A node that would take
  nothing but TLS can no longer be used.
- **A wallet opened again asks for few blocks it has.** Decided on 2
  December 2026. The first refresh of a wallet opened in a process,
  through a node that is not trusted, which for Veil is every node,
  asked for blocks from the last multiple of 1024 at or below where the
  wallet stood, so that the node is not told exactly where that is; the
  blocks from there to where it stood came again and were thrown away.
  That was some five hundred blocks at every opening, 13 MB on average
  and up to 27 at the size of the blocks measured that day, and up to
  1023 more for a new wallet, which at the `tor` level was most of what
  came before a new wallet's first blocks. A patch makes it 128
  (`monero/0009`), some four hours of the main network: some sixty
  blocks, under two megabytes. What is given up: the node a wallet
  synchronises with learns at the start of a session where the wallet
  stood, and so roughly when it last synchronised, to within some four
  hours where it was some thirty-four, which makes it easier for a node
  that served the session before to tie the two together. Also
  considered: leaving it, taking the rounding out altogether, and
  leaving it with the helpers sharing those blocks, which costs the same
  bytes in less time.
- **No audit from outside, for now.** Decided on 3 December 2026. It is
  put off, without a date; 0.2.0 went out without one, as 0.1.0 did, and
  [audit.md](audit.md) stays what an auditor would begin with.
- **Nobody who knows licences is asked; the disclaimer says where Veil
  stands.** Decided on 3 December 2026, where for the first release the
  owner had meant to ask and then released without asking. The
  [disclaimer](../DISCLAIMER.md) has a section of its own, "Other
  people's software": Veil is built with free and open-source software
  of others, each part freely distributed under its own licence and used
  under it; the project is non-commercial; and all rights to that code
  remain with its authors, which Veil claims none of, does not dispute
  and does not infringe, with the licence texts in every package and the
  commit of the source named. What it costs: how a package hands on the
  wallet library, in part under the GNU Lesser General Public License,
  and the transport program, under the GNU General Public License, is
  the project's own reading of those licences, and nobody who knows them
  has checked it.
- **No app for the desktop, only for Android.** Decided on 3 December
  2026. There will be no release for Windows and no package for Linux,
  complete in itself or not; what "Open decisions" asked about packages
  for the desktop is closed with it. Their code stays where it is, as
  decided on 29 November ("Nothing is taken out of the code").
- **Two faults seen in the tests are left as they are.** Decided on 3
  December 2026. The damaged heap that a test program of `veil_core`
  ended with twice as a Windows program is not looked into, since nothing
  is developed for Windows ([audit.md](audit.md), "Known to be weak").
  The one failure of `a_long_scan_is_saved_on_the_way_gives_way_and_misses_nothing`
  on the commit of 0.2.0, where the test daemon gave no answer to a
  request for blocks, is put off; its cause is not known, and if it comes
  back the test's helper says why no answer came.
- **The promise of another node for sending says what it keeps, and is
  to be kept whole in the next release.** Decided on 3 December 2026.
  The concept said that no node can link the synchronisation to the
  spend, and the node synchronised with can, since the transaction is
  built through it ([audit.md](audit.md), "Known to be weak"). The owner
  chose to have the promise say what Veil does now, and to have it put
  right in the release after 0.2.0: the transaction built through the
  node it is sent through, so that the node synchronised with learns
  nothing of a spend. The wallet library is already pointed at that node
  to be handed the transaction (`veil_wallet`, `set_broadcast_node`);
  building it there as well is the change, and whether that needs a
  patch to the library has not been looked into. Where only the node
  synchronised with answers, a payment goes through it as before, and
  that node then knows of the spend, as it does now.
- **What does not change with any of this.** Which network an app is for
  has to be said when it is built: nothing makes an app for the main
  network by default, and the app's tests are built as they always were,
  for no real network. No test uses real funds: payments in tests are
  made on a private chain, and the tests that go to the main network
  make an empty wallet there and send nothing.

## Open decisions

- **Recovery phrase format.** Polyseed (16 words) is planned for new wallets.
  The alternative is the classic 25-word phrase, which every Monero wallet
  understands but which requires a creation date when restoring.
- **Tor implementation.** Arti is used and works on Linux and Windows.
  Bridges work through it on Linux for obfs4 and Snowflake; WebTunnel is
  set up the same way but has not been tried. A transport is a separate
  program that Tor starts. The app for Android carries one, the Tor
  Project's lyrebird, built from source, and Arti starts it there: on a
  phone Tor connected through obfs4 and through Snowflake. Arti itself
  runs on a phone: inside the app it connected and carried a
  synchronisation and a payment. So the fallback to the reference
  implementation has not been needed.
- **The compiler of the wallet library for Android.** Monero's dependency
  build brings its own Android compiler, a release of 2018, and the
  library is built with it; the core and the app are built with the
  current one. Each of the two libraries is complete in itself, so they
  work side by side. Building Monero's dependencies with the current
  compiler would mean maintaining that build ourselves, which has not
  been tried.
- **A package for Linux.** Not open any more: there is to be no app for the desktop ("Decided after the first release"). The wallet library for Linux is linked against
  the distribution's own Boost, OpenSSL and the rest, so the app for
  Linux runs where those are installed in the versions of the machine
  that built it, and is the same build only there. Monero's dependency
  build, which makes the libraries for Windows and for Android complete
  in themselves, does not compile for a current Linux. A release for
  Linux needs an answer: a package for one distribution, built on it; a
  build of Monero's dependencies kept up by ourselves; or no package for
  Linux at first. See `docs/development.md`, "The same build twice".
- **Packages for the desktop.** Not open any more: there is to be no app for the desktop ("Decided after the first release"). A release for Android can be built by
  anybody and is signed by the owner (`docs/development.md`, "Signed
  packages"). For the desktop there is nothing of the kind. The app for
  Windows is built by hosted CI only, which builds for trying; nothing
  on the owner's machine can build it, and a package in an archive
  carries no signature, so its checksum would have to be signed with a
  key of its own. The app for Linux is not complete in itself, as said
  above. A first release for Android alone needs none of this decided.
- **Antivirus on Windows.** Not open any more: there is to be no app for the desktop ("Decided after the first release"). An antivirus on the test machine reported the
  wallet library as a potentially unwanted application, a "coin miner", the
  first time a program opened it, and it has to be allowed by hand. The
  library does not mine; the detection is of Monero code as such, and the
  official Monero wallet meets the same. A Windows release needs an answer:
  signed files, reporting the false positive to the vendors, and a page
  that tells the user what they are looking at.
- **Monero protocol upgrade.** Veil builds on Monero 0.18.5, the current
  release line. The FCMP++ and Carrot upgrade, which changes key derivation
  and transaction structure, has not been released; the wallet library will
  have to be updated when it is.
