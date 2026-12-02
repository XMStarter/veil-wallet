package io.github.xmstarter.veil

/**
 * The one call the Kotlin side makes into the core, which the Dart side
 * drives otherwise. It is for the moment the Dart side is gone while a
 * wallet is open: the app taken off the list of recent apps, or its
 * screen ended by Android. `veil_end_every_session` in
 * `native/veil_core/src/ffi.rs` closes every session that is still going,
 * as the Dart side would on locking: a synchronisation under way stops
 * where it can, what it scanned is saved, the wallet is let go and Tor is
 * stopped. It waits until that is done.
 *
 * The library is the one the Dart side has loaded by the same name, and
 * Android hands back the same one: the sessions it holds are the Dart
 * side's. Were it another, this would find no session and close none,
 * and the process would end as it did before this call existed.
 */
object Core {
    init {
        System.loadLibrary("veil_core")
    }

    /** Closes every open session and says how many there were. */
    @JvmStatic
    external fun endEverySession(): Int
}
