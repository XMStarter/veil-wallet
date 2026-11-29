import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

import '../core/backend.dart';
import '../core/fiat.dart';
import '../l10n/app_localizations.dart';
import '../theme/type.dart';
import '../widgets/activity_row.dart';
import '../widgets/notice.dart';
import '../widgets/veil_button.dart';
import '../widgets/veil_screen.dart';
import 'navigation.dart';
import 'payment_screen.dart';

/// Every payment of the wallet, newest first, under the month it was made
/// in. Home shows the latest few and leads here for the rest.
///
/// The list is the wallet's history as the core reports it and changes
/// with it while the screen is open. Nothing is asked of the core here.
class JournalScreen extends StatelessWidget {
  const JournalScreen({super.key, required this.backend, required this.hidden});

  final WalletBackend backend;

  /// Whether amounts are hidden. Home owns it, so that what is hidden on
  /// one of the two screens is hidden on the other.
  final ValueNotifier<bool> hidden;

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context)!;
    return ListenableBuilder(
      // Drawn again when the wallet changes, when the price does, and
      // when amounts are hidden or shown.
      listenable: Listenable.merge([backend.state, backend.usdRate, hidden]),
      builder: (context, _) {
        final state = backend.state.value;
        return VeilScreen(
          title: text.journalTitle,
          body: state == null
              ? const SizedBox.shrink()
              : _list(context, text, state),
          actions: [
            VeilQuietButton(
              label: hidden.value ? text.journalShow : text.journalHide,
              onPressed: () => hidden.value = !hidden.value,
            ),
            VeilQuietButton(
              label: text.back,
              onPressed: () => Navigator.of(context).pop(),
            ),
          ],
        );
      },
    );
  }

  Widget _list(
    BuildContext context,
    AppLocalizations text,
    SessionState state,
  ) {
    // Amounts that are hidden are hidden in dollars too.
    final rate = hidden.value ? null : UsdRate.read(backend.usdRate.value);
    final lines = _lines(text, paymentsListed(state.history));
    return ListView.builder(
      // The first is what is said above the payments.
      itemCount: lines.length + 1,
      itemBuilder: (context, at) {
        if (at == 0) return _above(context, text, state, rate != null);
        final line = lines[at - 1];
        final transfer = line.transfer;
        if (transfer == null) {
          return Padding(
            padding: const EdgeInsets.only(top: 18),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(line.month!, style: VeilText.headingIn(context)),
                const SizedBox(height: 8),
                const Divider(),
              ],
            ),
          );
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ActivityRow(
              transfer: transfer,
              hidden: hidden.value,
              rate: rate,
              onTap: () => open(
                context,
                PaymentScreen(
                  backend: backend,
                  transfer: transfer,
                  hidden: hidden,
                ),
              ),
            ),
            const Divider(),
          ],
        );
      },
    );
  }

  /// What is said once, above the payments: how many there are, whose
  /// rate the dollars are at, and when the list may not be all of it.
  Widget _above(
    BuildContext context,
    AppLocalizations text,
    SessionState state,
    bool inDollars,
  ) {
    final count = paymentsListed(state.history).length;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(
          count == 0
              ? text.homeNoActivity
              : inDollars
              ? '${text.journalCount(count)}. ${text.homeUsdNote}'
              : '${text.journalCount(count)}.',
          style: VeilText.secondaryIn(context),
        ),
        // The payments are those of the last synchronisation that
        // finished; say so while they may be behind, which after a
        // restore is most of the time it takes.
        if (state.sync.phase != SyncPhase.done) ...[
          const SizedBox(height: 4),
          Text(text.journalStale, style: VeilText.secondaryIn(context)),
        ],
        // A payment in doubt may not be in the list yet. Nobody is to
        // read its absence as "not sent" and send it again.
        if (state.send.phase == SendPhase.outcomeUnknown) ...[
          const SizedBox(height: 12),
          Notice(text.journalUnknownNotice, warning: true),
        ],
      ],
    );
  }

  /// The history, newest first, with a line for the month in front of the
  /// first payment of each.
  static List<_Line> _lines(AppLocalizations text, List<Transfer> history) {
    final month = DateFormat('LLLL y', text.localeName);
    final lines = <_Line>[];
    String? last;
    for (final transfer in history.reversed) {
      // A payment without a time belongs under whatever stands above it.
      if (transfer.timestamp > 0) {
        final time = DateTime.fromMillisecondsSinceEpoch(
          transfer.timestamp * 1000,
        );
        final name = month.format(time).toUpperCase();
        if (name != last) {
          lines.add(_Line.month(name));
          last = name;
        }
      }
      lines.add(_Line.payment(transfer));
    }
    return lines;
  }
}

/// One line of the journal: a month, or a payment.
class _Line {
  const _Line.month(String this.month) : transfer = null;
  const _Line.payment(Transfer this.transfer) : month = null;

  final String? month;
  final Transfer? transfer;
}
