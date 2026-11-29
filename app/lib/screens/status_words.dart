import '../core/backend.dart';
import '../l10n/app_localizations.dart';
import 'problem_words.dart';

/// What Tor is doing, in words.
String torWords(AppLocalizations text, TorStatus tor) => switch (tor.state) {
  TorState.ready => text.torReady,
  TorState.bootstrapping => text.torConnecting(tor.percent),
  TorState.failed => text.torFailed,
  TorState.lost => text.torLost,
};

/// How the wallet stands against the chain, in words.
String syncWords(
  AppLocalizations text,
  SessionState state, {
  bool viaBridges = false,
}) {
  final sync = state.sync;
  switch (sync.phase) {
    case SyncPhase.notYet:
      return state.tor.state == TorState.ready
          ? text.syncNotYet
          : text.syncWaitingForTor;
    case SyncPhase.running:
      // Three steps, each said: no node has answered yet; a node has, and
      // so many blocks are to come, which is known before the first of
      // them has arrived; and level with the node, finishing.
      final left = sync.blocksLeft;
      if (left == null) return text.syncConnecting;
      return left == 0 ? text.syncStarting : text.syncRunning(left);
    case SyncPhase.done:
      return text.syncDone;
    case SyncPhase.failed:
      final problem = sync.problem;
      return text.syncFailed(
        problem == null
            ? text.problemOther
            : problemWords(text, problem, viaBridges: viaBridges),
      );
  }
}
