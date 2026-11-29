# veil_tor

The embedded Tor client for Veil. It runs [Arti](https://gitlab.torproject.org/tpo/core/arti)
inside the app process and exposes it as SOCKS listeners on the loopback
interface. The Monero wallet library is pointed at a listener and so never
opens a direct connection.

## Guarantees

- **Fail closed.** A connection is carried over Tor or refused. There is no
  direct fallback. Until Tor is ready, every request is refused at once.
- **Onion only.** Only `CONNECT` to a `.onion` hostname is served. IP
  addresses and ordinary hostnames are refused before anything reaches Tor,
  so nothing that goes through a listener leaves through an exit relay,
  and no name is resolved outside Tor.
- **Three hosts outside, by name, for one question.** The price of XMR
  is the one thing asked of ordinary hosts, through an exit relay and
  over TLS, and not through the listeners (`src/outside.rs`). A caller
  names a `PriceSource`, Kraken, CoinGecko or Hyperliquid, and cannot
  name a host, a path or a body; the request is the same bytes every
  time. The host's name is looked up by the exit relay. Its certificate
  is checked against Mozilla's list of authorities, compiled in. Nothing
  is asked unless `PriceAsker::ask` is called, and never before Tor is
  ready. The stand-in leads a source to a local port over plain HTTP.
- **Loopback only.** Listeners bind to `127.0.0.1` on a port chosen by the
  operating system.
- **Separate circuits per purpose.** There are two listeners. `Sync` is for
  wallet synchronisation. `Broadcast` is for sending transactions and uses a
  new circuit for every connection. The two never share a circuit.

Both SOCKS5 and SOCKS4a are accepted. The Monero wallet library uses SOCKS4a
by default.

## Use from Rust

```rust
use veil_tor::{Bridges, Purpose, State, TorConfig, TorService};

let tor = TorService::start(TorConfig {
    state_dir: "/path/private/to/app/tor-state".into(),
    cache_dir: "/path/private/to/app/tor-cache".into(),
    bridges: Bridges::none(),
})?;

let port = tor.socks_port(Purpose::Sync); // known immediately
while tor.status().state != State::Ready {
    // show tor.status().percent and tor.status().message
}
```

`start` returns immediately; Tor bootstraps on its own threads. While Tor is
bootstrapping, a `message` in the status usually means the network blocks
Tor and bridges are needed.

## When the network goes away

A Tor that has finished its bootstrap goes on calling itself ready when the
device loses its network: Arti's own status does not go back. So the
service reads the loss from the connections it is asked for. The state is
one of `Bootstrapping`, `Ready`, `Failed`, and `Lost`:

- A connection that fails on the way to the first relay (Arti's kinds
  `TorAccessFailed` and `LocalNetworkError`) makes a ready Tor `Lost`, with
  the kind in words as the status message. The listener answers such a
  request with the SOCKS reply "network unreachable".
- A connection that gets through, or a failure that can only come from
  inside the Tor network (the onion service is not in the directory, is not
  running, or refused the connection), makes it `Ready` again.
- Anything else, a timeout above all, changes nothing. A network that
  swallows everything and a service that is not there both end in a
  timeout, and the two cannot be told apart from here.

Two things follow. The state changes only when a connection is asked for:
a wallet that asks for nothing learns nothing, which is why `veil_core`
goes on asking while Tor is `Lost`. And a loss that shows as nothing but
timeouts is not reported as one; it looks like nodes that do not answer.
While `Lost`, the listeners take requests as before. There is still no
other way out than through Tor.

With bridges the first relay is a bridge, so a bridge that does not
answer reads as `Lost` although the device's own connection is in order
and another bridge may carry the next connection. From here the two look
alike. The app says "through the bridges that are set" when its wallet
was opened through bridges, and does not send the user to check a
connection that works.

## Bridges

On a network that blocks Tor, the way in is a bridge: a relay that is not
in the public list, usually reached through a pluggable transport that
disguises the connection.

```rust
let bridges = Bridges {
    // Lines as Tor hands them out, one bridge each.
    lines: Bridges::lines_from_text(&text_from_the_user),
    // The programs that speak the transports those lines name.
    transports: vec![TransportProgram {
        protocols: vec!["obfs4".into(), "webtunnel".into()],
        path: "/path/to/lyrebird".into(),
        arguments: vec![],
    }],
};
```

- **Bridges are the only way in.** With bridges set, Tor connects through
  them or not at all. It does not go around a bridge it cannot reach.
- **Checked before anything starts.** Every line must be a bridge, every
  transport a line names must have a program, and every program must exist.
  Tor itself would be content with one usable bridge and drop the rest
  quietly; here a half-wrong setting is an error.
- **Transports are separate programs.** Tor does not speak obfs4, Snowflake
  or WebTunnel itself. It starts a program that does when a bridge needs
  it. The Tor Project's `lyrebird` speaks all three; Debian and Ubuntu
  package the older `obfs4proxy` and `snowflake-client`.
- **Bridge lines stay out of logs.** They are handed out one person at a
  time; debug output and error messages do not repeat them.
- **What Tor remembers of bridges is good for those bridges only.** Arti
  keeps the bridges it has used in its state, and a bridge that worked,
  was taken out of the configuration and is put back is not taken up
  again: Arti marks it as no longer listed, wants its description before
  it takes the mark off, and asks for the description only of bridges
  without the mark. That lasts the twenty days it keeps such an entry.
  So with bridges the state is kept in a folder of its own,
  `<state_dir>/bridged`, beside a note of the lines it belongs to
  (`bridged.lines`), and the folder starts empty whenever the lines are
  others than the last time, in whatever order they are written. What
  Tor remembers without bridges stays where it was and is not touched.
  `src/state.rs` has it. The cost: after a change of bridges Tor no
  longer knows which of them worked before, and tries them anew.

Tried on Linux with the bridges built into Tor Browser: Tor was ready in
about a quarter of a minute through obfs4 and through Snowflake, and with a
bridge that does not exist it stayed unconnected. A wallet's first sync
through obfs4 took about three and a half times as long as a direct one.

What Arti does with a bridge that is put back was found on a phone, where
obfs4, then Snowflake, then obfs4 again left Tor with one bridge, one that
had never answered. It is shown on Arti's own code:
`upstream/tor-guardmgr-bridge-put-back.patch` adds a test to
`tor-guardmgr` 0.48 that takes a bridge out of the configuration and puts
it back, and the bridge is usable again when only its line was known and
not when its description had been read. In a copy of that crate's source,
`patch -p1` and `cargo test --features bridge-client,pt-client --lib
veil_bridge`: the test fails on its last line while Arti is as it is, and
a release in which it passes is one where the folder of its own is no
longer needed. Nothing in a build or a check applies the patch.
`bridges_that_are_set_again_carry_tor_again` walks the phone's way on the
real network, at the `bridges` level.

That test also showed a Tor that is ready before it is of use. With
bridges it has not used before and a directory it has kept from an
earlier start, Arti calls itself ready within seconds and then refuses
what it is asked for, with the failure that reads as `Lost`, until it
has a bridge to build with. Seen with Snowflake after obfs4: ready after
4 seconds, two connections refused at once, the next one, some seconds
later, carried; all of it within 18 seconds. With obfs4 after Snowflake
the first connection was carried. Nothing is done about it here: whoever
asks goes on asking, as `veil_core` does.

## For the rest of Veil

`Transport` is what other crates hold: the two ports and the status. It
cannot be implemented outside this crate, and in an app build `TorService`
is its only implementation.

Two things besides the listeners are there for the core, both on the
sync listener's side. `Flow` (`sync_flow`) says how many bytes have come
back through that listener and can close the connections it carries:
the wallet library waits minutes for a node that has stopped talking,
only the listener sees that nothing comes, and a connection closed here
fails in the library at once. And `ask_whether_there` opens a connection
to each of several onion services at the same time, on the circuits the
sync listener uses, and closes it without a byte sent; the answers come
in the order the services took the connection. It takes onion names
only, like the listeners, and what each connection says about Tor's own
network is read like any other.

The `stand-in` feature adds `StandIn`: the same listeners with the same
rules, leading to ports on this machine instead of into Tor. Tests use it to
run code that needs Tor without a network, and to read which onion names
were asked for and through which listener. No app build enables it.

The stand-in can let what nodes send back pass slowly (`limit_replies`),
for tests of what happens in the middle of a long download.

The stand-in can also lose a connection on purpose (`cut_once`): part way
through what the node sends, or after a request has reached the node and
before the answer comes back. Afterwards the node is reachable again, gone,
or the network under Tor is gone. That last state can also be set and
lifted directly (`set_network`), and the stand-in then behaves as the
service does: `Lost` from the first connection that fails, `Ready` from
the first that reaches a node, and no change for a target that leads
nowhere. This is how the rest of Veil is tested
against a connection that drops in the middle of a synchronisation or of a
send. A cut is placed by counting bytes, not by recognising a request: the
wallet library encrypts what it says to a real node.

## Use through the C interface

The crate also builds as a shared and a static library. See
[`src/ffi.rs`](src/ffi.rs) for the functions: `veil_tor_start`,
`veil_tor_state`, `veil_tor_bootstrap_percent`, `veil_tor_socks_port`,
`veil_tor_message`, `veil_tor_string_free`, `veil_tor_stop`.

## Build and test

```bash
cargo test -p veil_tor
```

An ordinary test run opens no connection to the Tor network. It covers the
SOCKS handshake, the onion-only rule, and the C interface against a
stand-in for Tor.

Tests that start the real Tor client are ignored by default, because a
started client tries to reach the Tor network. Run them on a machine you
control, never in hosted CI; on a CI runner they fail before starting
anything. `../check.sh tor` runs both commands below and keeps a log.

```bash
# Lifecycle and fail-closed behaviour; pass with or without a network.
cargo test -p veil_tor --lib -- --include-ignored

# Bootstraps Tor and reaches an onion service; needs the Tor network.
cargo test -p veil_tor --test network -- --ignored --nocapture

# The same through obfs4 and Snowflake bridges, and a bridge that does not
# exist; needs the Tor network and the transport programs.
cargo test -p veil_tor --test bridges -- --ignored --nocapture --test-threads=1
```

`../check.sh bridges` runs the last one and keeps a log.

## Not done yet

- WebTunnel is configured like the other two and its bridge lines are
  understood, but it has not carried a connection: there is no public
  WebTunnel bridge to test with and no packaged program.
- Shipping a transport program with the app on a desktop. The app for
  Android carries one (`../transports`), and Arti starts it there: on
  one phone Tor connected through obfs4 and through Snowflake.
- Bridges through the C interface.
- On Android the component is built (`../check.sh --android offline`
  lints it and compiles its tests) and its tests are not run there. It
  has run inside the app on one phone, where it connected and a wallet
  synchronised and sent through it. On Linux and Windows the tests that
  start Tor and reach an onion service pass.
