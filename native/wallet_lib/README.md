# The Monero wallet library

Veil does not implement Monero's cryptography. It loads the official wallet
code (`wallet2`) as a shared library, `libmonero_wallet2_api_c`, and calls it
through a C interface.

## Where it comes from

| Layer | Source | Pinned at | Licence |
|---|---|---|---|
| C interface and Polyseed support | [monero_c](https://github.com/MrCyjaneK/monero_c) | commit `a59deb8` (tag `v0.18.5.3-RC1`) | LGPL-3.0 |
| Wallet code | [Monero](https://github.com/monero-project/monero), `release-v0.18`, as pinned by monero_c | monero_c's `monero` submodule | BSD-3-Clause |
| Veil's patches | [`patches/`](patches) | this repository | same as the file each patch changes |

`build.sh` fetches exactly these revisions, applies monero_c's patches and
then Veil's, and builds the library. It takes about half an hour.

```bash
native/wallet_lib/build.sh ~/veil-wallet-lib --with-daemon
```

For Linux the library links against the system's own Boost, OpenSSL,
ZeroMQ, Unbound, libsodium and the rest, as shared libraries that are no
part of what is built. So it runs where those are installed, in the
versions of the machine that built it, and it is the same library only on
a machine with the same ones: a package for Linux is not complete in
itself. Monero's dependency build, which the builds for Windows and for
Android use, was tried for Linux as well, on Ubuntu 24.04: its Boost is
from 2018 and does not compile against a C library of today. One library
is built here and not the system's, Polyseed; it comes out as
`libpolyseed.so.2` beside the wallet library, which looks for it where it
itself is, and it goes wherever the wallet library goes.

The build for Linux is told to compile for no processor in particular
(`ARCH=default`). Left to itself Monero's build compiles for the
processor of the machine it runs on, and RandomX inside it does the
same: the library then differs from one build machine to the next, and
on a processor older than the builder's it can end with an illegal
instruction. That is how it was built here until a second machine's
library was held against the first's. The builds for Windows and for
Android never were: Monero's dependency build names no processor.

### Where it is built

Whatever folder is named as the work folder, the build happens at one
path, the same on every machine: `/srv`. The compilers write the paths of
source files into what they build, some hundreds of them, and the
dependency build writes the folder it installs into; under the work
folder's own name the same sources gave another library in every folder.
The compiler Monero brings for Android, of 2018, has no option to write
another path in their place, so the path itself is made the same. The
script starts itself again in a view of the machine's folders that is its
own (a mount namespace), in which the work folder is what lies at `/srv`,
and builds there. Outside that view nothing changes: `/srv` stays what it
was for every other program, and the files are written into the work
folder by the user who runs the script. It takes a Linux that lets an
ordinary user have such a view (user namespaces, as Ubuntu under WSL2
does), or root.

Two more things are the same for every build. monero_c commits the
patches it applies to Monero, and Monero writes the first nine characters
of its commit's name into the library; a commit's name comes from its
date among other things, so the script gives those commits one fixed
date. And a work folder that was built in another way than the script
builds now is emptied and built again from nothing, for every system,
with only the dependency build's downloads kept: `built-how.txt` names
the way, and goes into the sum by which `check.sh` tells a library of
this checkout from any other.

The script also sets the language and the time zone it builds in (`C`,
UTC) and switches off the store of earlier compilations that Monero's
dependency build brings (ccache). None of these has been seen to change
what is built. One more thing has: the machine's settings for git. A
machine set to sign its commits signed the ones monero_c makes of its
patches, which gave them another name, and so the library another nine
characters. The script hands git a file of settings of its own, with
nothing in it but what the machine's settings say about reaching the
network. And another: whether the machine has `flex`. unbound, which
Monero's dependency build compiles for Windows and for Android, comes
with the reader of its settings file written out and makes it anew
where it finds flex, with other tables in it; hosted CI's machines have
flex, and their library for Android differed from a cloud session's for
that. The script says that there is none (`LEX=:`), which is what a
machine without flex finds for itself, so a library built before on such
a machine is the one built now and `built-how.txt` does not change for
it.

`native/twice.sh` builds the library twice in two folders and compares
the two; `docs/development.md`, "The same build twice", says what came
out the same.

### For Windows

```bash
native/wallet_lib/build.sh ~/veil-wallet-lib --windows --with-daemon
```

builds `libmonero_wallet2_api_c.dll` and `monerod.exe` on Linux, into
`out/windows`. The cross compiler is the distribution's
(`g++-mingw-w64-x86-64`). There are no system libraries to link against for
Windows, so Monero's own dependency build compiles Boost, OpenSSL, ZeroMQ,
Unbound, libsodium and the others from source, about ten minutes, and they
are linked into the DLL. The result needs nothing but Windows itself: no
other DLL has to be shipped beside it.

monero_c's own Windows build was not used. It downloads a prebuilt compiler
from its author's file server and builds some seventy tools before it gets
to the library; the route above uses a compiler from the distribution and
sources fetched over HTTPS and checked by hash.

Because the Windows DLL contains those libraries, a build that ships it has
to carry their licence texts as well as monero_c's and Monero's.

### For Android

```bash
native/wallet_lib/build.sh ~/veil-wallet-lib --android
```

builds the library for Android on 64-bit ARM, on Linux, into
`out/android/arm64-v8a`. As for Windows, Monero's own dependency build
compiles Boost, OpenSSL, ZeroMQ, Unbound, libsodium and the others from
source, and they are linked into the one file, which then needs nothing
but what every Android has (`libc`, `libm`, `libdl`, `liblog`). The same
note about licence texts applies. There is no daemon for Android: tests
that need one run on a desktop. About ten minutes on top of the download.

The compiler is the one Monero's dependency build pins and downloads from
Google, checked by hash: the Android NDK, release 17b, of 2018. It is not
the NDK the core and the app are built with (`../check.sh` pins that one);
the library carries its own copy of the C++ runtime and talks to the rest
through a C interface, so the two do not have to match. Its age shows in
three places, each handled in `build.sh` and explained there:

- The compiler is itself a program of 2018 and asks for a system library
  under its old name, `libtinfo.so.5`. Where the system only has the
  current one, the build offers that under the old name, in a folder of
  its own and to its own programs only.
- One file monero_c adds to Monero uses a C++ feature the compiler does
  not have. A patch that only this build applies writes the same thing
  the long way (see the table below).
- monero_c's build files ask the linker for the C++ runtime by the name
  newer NDKs use; the build tells the linker which files that is.

The Android build has a source tree of its own under the work directory
(`android/`), so that its extra patch touches nothing the Linux and
Windows libraries are built from.

monero_c's own Android build was not used, for the reason given for
Windows: it is a build system of its author's that fetches and builds many
tools before it gets to the library. Moving Monero's dependency build to
the current NDK instead would mean maintaining that build; it has not been
tried.

The library as its authors build it keeps a small database of its own,
the "shared ring database", in the user's home folder
(`~/.shared-ringdb`), outside the wallet's files. No build of Veil's
makes it, on Android or anywhere else: see `monero/0005` in the table
below.

Only 64-bit ARM is built. That is what phones are; an emulator on a desktop
is a different processor and cannot load this library.

## Veil's patches

Each one is a few lines but `monero/0007`, which has a file of Veil's own
with it. None changes how keys, addresses, or transactions are computed;
`monero/0005` changes which decoys a transaction gets when it is built a
second time.

| Patch | What it does | Why |
|---|---|---|
| `monero/0001` and `monero_c/0001` | Expose the wallet's existing "allow mismatched daemon version" switch through the API | A private test chain activates every protocol version from its first block, which a wallet otherwise rejects. Tests need this to send and receive without real funds. The app never turns it on: the call exists only behind the `regtest` feature of `veil_wallet`. |
| `monero/0002` | A direct call to refresh downloads blocks even when the library's background refresh thread was never started | Without it a direct refresh reports success and downloads nothing. Veil drives the wallet from one thread and does not use the background thread. |
| `monero/0003` and `monero_c/0002` | A switch that keeps the library's background refresh thread idle | Building or sending a transaction switches that thread on, and it then synchronises on a timer through whichever node the wallet points at. While Veil sends through its broadcast node, that would be the broadcast node. `veil_wallet` turns the thread off for every wallet it opens. |
| `monero/0004` | On Windows, the library reads the paths it is given as UTF-8 | Without it, Boost.Filesystem reads them in the system's legacy code page. A wallet in a folder whose name is not ASCII was then not recognised as existing, so a second one could have been created over it. Programs that call the library's `Wallet::init` get the same setting from there, together with a log file, which Veil does not want. The patch also makes the library set itself up once, on its first call, however many threads make that call together. Its own check let every thread that came before the first had finished do it again, and this setting must not be made twice: Boost's place for the locale that paths are read with has no lock, and a locale put there is destroyed by the next while other threads read paths with it. That was in this patch as first written. A test program that used the library from many threads ended with a damaged heap on Windows, twice; whether this was why is not shown. |
| `monero/0005` | Opening a wallet no longer sets up the library's "shared ring database" | The library made it outside the wallet's folder: under the user's home on Linux, and on Windows in a folder all users of the machine share. It stayed when the wallet was removed, and a damaged one ended the process when any wallet was opened. The wallet API has no call to put it elsewhere or to leave it out. [`veil_wallet`'s README](../veil_wallet/README.md) says what the database is for and what is given up without it. |
| `monero/0006` and `monero_c/0003` | A setting for the most blocks one request of a refresh asks the node for (`max_block_count`, which the node's request already has and the library left at nothing) | Left to itself a node sends up to a thousand blocks in one answer, tens of megabytes on the main network and minutes over Tor. A refresh is stopped only between two answers, and the answer on its way when it is stopped is thrown away: a command that stops a synchronisation waited for that answer, and the wallet's own saving lost one each time. `veil_wallet` asks for a hundred. A node too old to know the field sends what it always sent. |
| `monero/0007` and `monero_c/0004`, with `src/veil_parallel_fetch.h` | Other nodes ("helpers"), named by the caller, serve blocks at the same time as the node the wallet synchronises with while a refresh has a long way to go. The node is asked once for the hashes of its chain (`gethashes.bin`, which the library already uses before a wallet's restore height); every block a helper sends has to be the block of that list at its height, and the global numbers of its outputs have to go on without a gap from those before them. The node's own first answer is the start, and the last twenty blocks before the top are the node's alone. The helpers' connections carry no TLS, which inside an onion connection adds nothing and costs every new connection a key of 4096 bits to be made first. A chunk is as many blocks as the node's answers where the way is long and fewer, twenty at the least, where it is short, so that every source has two, and the node's first answer is no larger than a chunk where helpers will come, so that a way of some hundred blocks is shared too (`helper_chunk_blocks`, `m_first_answer_blocks`). `veil_parallel_fetch.h`, which `build.sh` copies in beside `wallet2.cpp`, decides who fetches which chunk, holds no more than sixteen chunks ahead of the wallet however many sources there are (`window_at_most`), drops a helper that is slow, silent or wrong for the next, and holds the node's own blocks back until a helper has found its chain to be theirs; it knows nothing of Monero and is tested on its own (`tests/parallel_fetch_test.cpp`, in the `offline` level). | Over Tor one connection carries a few hundred kilobytes a second, and a week of the main network is some 270 megabytes. Helpers are held to the node's blocks and output numbers. The bodies of the transactions in those blocks come pruned without what would bind them to the block, from any node, so a helper is trusted with them as the node is ([`docs/concept.md`](../../docs/concept.md), "Blocks from several nodes at once"). Two helpers that find another chain than the node's make the refresh fail with a message of its own, so that the node is left; the blocks of another chain the wallet has by then are its first answer, a hundred at most, which is as many as the library undoes. |
| `monero/0008` | `WalletImpl::init` with TLS not asked for sets up the connection to the node without TLS; asked for, it does what it did | The library left that wish unread and tried TLS on every connection. Set up for it, a client first makes a key of its own, RSA of 4096 bits, which takes up to seconds and on a phone more, and Veil points the wallet at a node whenever a session begins, a node is changed, and twice for every payment. Veil reaches nodes only as onion services, which encrypt the connection end to end already ([`docs/concept.md`](../../docs/concept.md), "No TLS on a node's connection"). |
| `monero/0009` | The first refresh of a wallet opened in a process, through a node that is not trusted, asks for blocks from the last multiple of 128 at or below where the wallet stands, where the library asked from the last multiple of 1024 (`FIRST_REFRESH_GRANULARITY`) | The blocks from there to where the wallet stands, which it has or, for a new wallet, does not scan, come again and are thrown away: with 1024 that was some five hundred blocks at every opening, 13 MB on average on the main network, and with 128 it is some sixty. The rounding keeps the node from being told exactly where the wallet stood; with 128 it knows that to within some four hours of the chain instead of some thirty-four ([`docs/concept.md`](../../docs/concept.md), "A wallet opened again asks for few blocks it has"). `a_wallet_opened_again_asks_for_few_blocks_it_has` in `veil_wallet` reads the request on its way to a daemon on a private chain. |
| `android/bc-ur/0001`, for the Android build only | In a library monero_c adds to Monero for payment codes shown as pictures, three places name the element type of a vector instead of leaving it to the compiler | The compiler Monero's dependency build uses for Android cannot work it out. The meaning is the same for every compiler. Veil does not call this code; the library does not build without it. |

`build.sh` notices when the patches here, or the files in `src/`, have
changed since a work directory was built: it puts the library's sources
back, applies the current set, copies `src/` in, and rebuilds only what
changed. A library that lacks a function added
by these patches does not load, because the bindings require every function
Veil calls.

## Bindings

`generate-bindings.sh` produces `native/veil_wallet/src/sys/bindings.rs`
from the library's header, for the short list of functions Veil calls. Run
it again after changing the pinned version or that list.

## Licence obligations

Veil's own code is MIT. The wallet library is not: monero_c is LGPL-3.0.
Veil stays within the LGPL by using the library as a separate shared file
loaded at run time. Anyone distributing a build of Veil must:

- ship the library as a separate file, not linked statically into the app;
- include the LGPL-3.0 and Monero licence texts;
- make the library's source available, which is the pinned revisions above
  plus the patches in this directory.

The texts are in every package of the app, and the app shows them and
says which commit of this repository it was built from (Settings, About
Veil). `notices.sh` collects them into
`app/assets/licences/wallet-library.txt`: the licences of monero_c and
of Monero, of what Monero's source brings along (polyseed, RandomX,
LMDB, utf8proc, bc-ur, RapidJSON, Easylogging++), and of what the
dependency build makes for the libraries for Windows and for Android
(Boost, OpenSSL, libsodium, Unbound, ZeroMQ, and for Windows hidapi and
libiconv), with the text of the GNU General Public License that the
Lesser one builds on. Which parts there are is written into that script
by hand and held against the line the library is linked with, where a
build for Windows or for Android is at hand; a part it does not know
stops it. The library for Linux takes Boost, OpenSSL and the like from
the machine it is built on, as shared libraries that are in no package
of Veil's; what a package for Linux brings along is a matter of the
release step. `../notices.sh --check`, which the `offline` level runs,
says whether the file is still what the source says, on a machine that
has the source. Nobody who knows licences has looked at this; it is not
legal advice.
