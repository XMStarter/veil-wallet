# The Veil app

The interface, written with Flutter. It is built and released for Android;
it was written for Linux and Windows first, and the app for the desktop
is no longer developed, with its code left in place
([docs/concept.md](../docs/concept.md), "Decided after the first
release"). It follows
[docs/design.md](../docs/design.md): one column as wide as a phone, the
colours and typefaces named there, English and Russian.

So far it has the way to an open wallet: create one, write down and check
its recovery phrase, restore one from a phrase, and open the one on the
device with its password. An open wallet lands on Home: the balance, what
Tor and the synchronisation are doing, in words, and the latest five
payments; where there are more, a line under them leads to the journal,
a screen with every payment, newest first, by month.
From there Receive shows the address to be paid at, as a QR code and as
text, and the wallet can be locked: it is saved and closed, Tor is
stopped, and the app asks for the password. While the wallet is open it
synchronises by itself, a minute after the last time. If the device
loses its network, Home says that Tor has lost its connection and that
this, not the nodes, is why the synchronisation failed; the wallet goes
on trying by itself and says so when Tor is connected again. An address
that was copied is taken out of the clipboard a minute later. On a phone
an open wallet goes on when the app is not in front: Android keeps the
app running for a notice that says a wallet is open. Send takes an
address and an amount, shows the transaction with its fee and total for a
last look, and then how it went: sent, or, if the connection was lost,
not known, which the wallet then clears up by itself. Settings has a line
for each thing that can be set: the user's own node, Tor bridges (not
for now: no screen shows them, see `WalletBackend.bridgesOffered`), the
password, the auto-lock, the recovery phrase shown again, language, the
light or dark theme, and the wallet taken off the device; its last line
leads to About Veil, which says what version and commit this is a build
of and shows the licence texts of everything in the package
(`assets/licences`, written by `native/notices.sh`; `lib/core/notices.dart`
reads them). The network is said when the app is built
(`--dart-define=VEIL_NETWORK=mainnet`, which `native/check.sh` passes
for `VEIL_NETWORK=mainnet`) and is stagenet where nothing is said
(`lib/core/network.dart`). An app for stagenet says so on the screens
with a balance; one for the main network says under About Veil that the
money is real and that nobody outside has audited Veil, and nowhere
else: its first screen carries no warning, by the owner's decision.
The logo on the first screen is `lib/widgets/veil_logo.dart`: the part
of the picture with the drawing and the wordmark, never drawn larger
than its pixels allow, with the logo's small words set as text.

The app reaches the wallet only through the core
([`native/veil_core`](../native/veil_core)), which it loads as a shared
library and talks to through [`dart/veil_bridge`](../dart/veil_bridge).
Opening a wallet starts the core's Tor client; the app itself makes no
connection of any kind.

## Layout

| Path | What it holds |
|---|---|
| `lib/theme` | Colours, typefaces and sizes from the design document, and the theme built from them |
| `lib/widgets` | What screens are made of: the buttons, the single column, a notice, a field, an address in groups of four, a QR code, the row of one payment |
| `lib/screens` | The screens |
| `lib/core` | What the screens need from the wallet (`backend.dart`), the real thing over the core (`core_backend.dart`), where the app keeps its files (`paths.dart`), how it is set to behave (`settings.dart`), what only the device can do (`device.dart`), and the handling of a typed phrase and of pasted text; what an amount is worth in dollars (`fiat.dart`) and how a list of payments writes one (`amount.dart`) |
| `android` | The app's Android side: `MainActivity`, which answers `device.dart`, `WalletService`, which keeps the app running while a wallet is open, and `Biometrics`, which has Android keep the password for a fingerprint or a face |
| `lib/l10n` | The texts, in `app_en.arb` and `app_ru.arb`. `flutter pub get` writes the Dart files next to them |
| `fonts` | Cormorant Garamond, Jost and JetBrains Mono, each one variable font file with its licence (SIL Open Font License). Nothing is fetched at runtime |
| `assets/brand` | The logo |
| `linux`, `windows` | The window each system gives the app: 420 by 800, titled "Veil" |

## Rules

- A colour, a typeface or a size comes from `lib/theme`, never from a
  literal in a screen. A screen asks for colours with
  `VeilPalette.of(context)`, which is the light or the dark set; text
  styles carry no colour of their own. Only the QR code names its two
  colours, because it is dark on white whatever the theme.
- A text the user reads comes from the `.arb` files, in both languages.
- A screen shows amounts and addresses as the core hands them over. It
  does not calculate with amounts.
- The app adds no package that connects to anything. The one package
  beyond Flutter's own, `qr`, turns text into the squares of a QR code and
  does nothing else.
- A screen talks to `WalletBackend`, never to the core directly, so that
  it can be tested on a wallet that only pretends.
- A password or a phrase is typed into a field that suggests, corrects
  and remembers nothing.

## Checks

`native/check.sh offline` runs these when Flutter is installed, and builds
the app for the system it runs on:

```bash
flutter analyze
```

```bash
flutter test
```

The tests draw the screens without a display, with the app's own fonts,
and walk the whole way to an open wallet, and through Home, Receive, Send
and Settings, on a wallet that only pretends: no core, no files, no Tor. They also write
each screen as a picture to `build/screenshots/`, to look at without
running the app.

`test/core_backend_test.dart` uses the real core, as far as it can go
without opening a wallet. It needs `cargo build -p veil_core` in `native/`
and is skipped without it.

`test/made_up_test.dart` hands what the app itself reads from outside
thousands of made-up inputs: a code read with the camera or a paste, a
phrase, the lines of bridges and nodes, and the settings file; and, for
what a list of payments makes of an amount, made-up amounts. What they
are made of and how a failure is brought back is in
`docs/development.md`, "Made-up input". The settings file is written to a
file next to it first, which then takes its place, so that the app ended
in the middle leaves the old settings and not half a file.

The app offers no bridges for now (`WalletBackend.bridgesOffered`, off in
`CoreBackend`): `test/bridges_off_test.dart` holds that no screen shows
them, that a wallet is opened without the ones the settings hold, and
that settings that cannot be read stop nothing then. The screens for
bridges are kept and tested with a backend that offers them.
`test/bridges_before_test.dart` walks the two ways to the bridges that
need no open wallet: the line under the buttons of the first screens, and
the screen that comes before them when the settings file could not be
read (`AppSettings.lost`, `SettingsLostScreen`). Nothing that starts Tor
is within reach from that screen.

Two things the tests of step 3.7 missed, and what they do about it now.
The wallet that only pretends answered at once, so no screen was ever
drawn while it worked: it can be told to take its time
(`FakeBackend.takes`), and to fail in a way nobody foresaw
(`FakeBackend.breakNext`). And the real backend was tested with nobody
listening to it, while in the app the screens listen: a call it handed to
another isolate then took the screens along and failed. Its calls to
another isolate are functions of the library now (`_away` in
`core_backend.dart`), and a test lets a listener that cannot cross
listen.

## Where the app keeps things

| What | Linux | Windows |
|---|---|---|
| The wallet, in a folder for its network | `~/.local/share/veil/stagenet/` or `mainnet/` | `%APPDATA%\Veil\stagenet\` or `mainnet\` |
| Language, theme, auto-lock, bridges | `~/.local/share/veil/settings.json` | `%APPDATA%\Veil\settings.json` |
| Tor's files | `~/.local/share/veil/tor/` | `%APPDATA%\Veil\tor\` |

The core and the Monero wallet library are looked for next to the program
(`lib/` on Linux), or where `VEIL_CORE_LIB` and `VEIL_WALLET_LIB` say.

## Running it

After `native/check.sh offline`, on Linux or in WSL, on a machine where the
wallet library has been built (the script then puts both libraries next to
the app):

```bash
build/linux/x64/release/bundle/veil
```

This is a real wallet on stagenet: it connects to Tor and to public
stagenet nodes. With `VEIL_NETWORK=mainnet` in front of `./check.sh
offline` the app that level builds is for the main network, where the
coins are real money, with a wallet folder of its own.

The app for Windows is no longer developed, and hosted CI no longer
builds it. When it did: `native/windows-app.sh`,
run inside WSL, took the downloaded `veil-windows.zip`, put the wallet
library next to the app, and started it; see
[docs/development.md](../docs/development.md), "The app on Windows". The
app looks for the core and the wallet library in its own folder, next to
`veil.exe`.

## Not done yet

- A password or a phrase that has been typed or shown stays in the app's
  memory until that memory is reused: text in Dart cannot be wiped. The
  core wipes its own copies.
- Restoring from a 25-word phrase asks for a block number to scan from,
  not for a date as the concept says. The core cannot turn a date into a
  block yet.
- On Android the app has been tried on one phone, the owner's, where a
  wallet synchronised and sent a payment on stagenet: see "For Android"
  in `docs/development.md` for how it is built. Its wallet is in the app's private
  storage, which no other app can read and Android copies to no backup;
  the core and the wallet library are inside the package.
- Bridges on a phone have been tried on one phone, the owner's, where
  Tor connected through obfs4 and through Snowflake. The package
  carries the Tor Project's transport program for obfs4, Snowflake and
  WebTunnel (`native/transports`), which Tor starts from the folder
  Android unpacks the package into; Settings then takes bridges as on a
  desktop. For that the package's native parts are unpacked when the app
  is installed, which makes the file to download smaller (29 megabytes)
  and the installed app larger. Not tried: WebTunnel, and a network
  that blocks Tor. The program is under the GPL, version 3 or later; see
  the README next to its build script before handing the app on.
- What a phone asks for has been tried on one phone, the owner's, and
  worked there: no picture of the app while a recovery phrase is shown
  or typed, Share on Receive, a code read with the camera on Send, a
  copied address gone from the clipboard after a minute, and the app's
  own icon.
  The code is read by ZXing with the screen from
  `zxing-android-embedded`, both under the Apache licence 2.0, whose text
  a build that ships them has to carry. They are the app's only
  dependency on Android besides Flutter. The camera was the app's only
  permission besides the network until the next point.
- Background synchronisation on a phone has been tried on one phone, the
  owner's, and worked there, after Back on the first screen, which
  sometimes ended the app, was put right. While a wallet is open, `WalletService` holds the app's process
  up with a notice ("The wallet is open", "… and synchronising"), and
  the phone awake while the wallet connects, synchronises or sends; it
  ends when the wallet is locked. For that the app has four more
  permissions: two for such a service, one to show its notice (asked for
  once, the first time a wallet is open; refused, the app is kept
  running all the same), and one to keep the processor running. Back
  from the first screen puts the app behind the others; the app always
  takes Back itself for that, because Android, left to deal with it,
  ends the screen of an app that was not started from the home screen. The app taken
  off the list of recent apps, or its screen destroyed by Android while
  a wallet is open, ends the process, because the wallet cannot be kept
  without the Dart side; first the Kotlin side has the core close the
  wallet in order (`Core.endEverySession`, the core's
  `veil_end_every_session` through JNI), which saves what a
  synchronisation under way had scanned, for half a minute at most.
  Before 3 December 2026 the process ended at once and a scan lost what
  it had done since its last save, up to ten minutes. Not known until a phone shows it: whether a synchronisation
  goes on with the screen off for long (Android's documents promise the
  network in its deep sleep only to apps the user has exempted from
  battery saving, which Veil does not ask for), and what the phone's
  maker adds to Android's own restrictions. There is no way to lock the
  wallet from the notice; touching it opens the app.
- Opening the wallet with a fingerprint or a face has been tried on one
  phone, the owner's, and worked there. Settings has a line for it where the phone can do it
  (Android 11 or later, a fingerprint or a face Android counts as
  strong, and secure hardware for the key); switching it on asks for the
  password and then for the fingerprint, and the screen that opens the
  wallet then has a second button. The password is kept by Android,
  encrypted with a key in the phone's secure hardware that works only
  right after a fingerprint or a face was recognised; the app calls
  Android for all of it and has one more permission for the question.
  Not tried: a face, and a phone of another maker. There is no time after which the password is asked for again
  regardless.
- Home lists the latest five payments and, where the wallet has more,
  leads to the journal (`lib/screens/journal_screen.dart`), which lists
  all of them under the month each was made in and builds only the rows
  on show. Both draw a payment with `lib/widgets/activity_row.dart`.
  Hiding amounts is one switch for the two screens, owned by Home. The
  journal says when it may be behind (no synchronisation finished yet,
  or one under way) and when a payment in doubt may be missing from it.
  No filter, no search. Not seen on a phone yet. What the lists hold is
  the core's to say: for a wallet restored on the device, only what came
  after the restore (`docs/concept.md`, "A restored wallet's journal
  begins with the restore").
- A row, on Home or in the journal, leads to the payment
  (`lib/screens/payment_screen.dart`): its amount to the last place,
  when, the state, the fee of one that went out, the address one came
  to, the block, and the identifier of the transaction, shown like an
  address and copied like one, for a minute. It follows the wallet
  while it is open, finding its payment again by identifier, direction,
  amount and addresses, since one transaction that pays two of the
  wallet's addresses is two entries. It shows what the core reports and
  nothing else: no payee, and no total of amount and fee. Not seen on a
  phone yet.
- In those two lists an amount of XMR is written with eight decimal
  places at most (`lib/core/amount.dart`, `xmrShown`): to the nearest
  and up from a half, no zeros after the two places every amount has,
  and exactly where it would otherwise read as nothing. The balance and
  everything on Send are exact, as the core reports them, and the
  dollars of a row are those of the exact amount. The whole history
  crosses from the core with every change of the state, which is
  nothing for hundreds of payments and has not been measured for
  thousands; the journal's own test draws fifteen hundred.
- Home says what the balance and each payment are worth in US dollars,
  at one price, today's, for all of them, where the user has switched
  prices on in Settings; they are off as the app comes
  (`AppSettings.prices`). The arithmetic is `lib/core/fiat.dart`, in
  whole numbers, and the price comes through
  `WalletBackend.usdRate`, which the real backend fills from the core's
  state. The core asks for it through Tor, of Kraken, then CoinGecko,
  then Hyperliquid (`native/veil_core/src/prices.rs`), and only while
  prices are on. Not seen on a phone yet. Through Tor, on the owner's
  machine, all three sources answered once.
- New bridges take effect the next time the wallet is opened, and the
  programs they need have to be installed on the machine; none comes with
  the app yet. If bridges in the settings stop working, the screen that
  asks for the password offers to open the wallet without them.
- The auto-lock counts touches, clicks and keys. It does not lock a wallet
  in the middle of a synchronisation. When the app comes to the front it
  goes by the clock, so a phone that slept through the time locks then.
- Removing the wallet leaves Tor's own files and the app's settings.
- Closing the window or locking the wallet during a synchronisation waits
  for the blocks that are on their way, normally seconds. If the node has
  gone silent it waits until the wallet library gives up on it, which
  takes minutes.
