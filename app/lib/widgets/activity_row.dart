import 'package:flutter/material.dart';
import 'package:intl/intl.dart';

import '../core/amount.dart';
import '../core/backend.dart';
import '../core/fiat.dart';
import '../l10n/app_localizations.dart';
import '../theme/colors.dart';
import '../theme/type.dart';

/// The entries of [history] that a list of payments shows, in the order
/// they come in: all but those that went out and carried nothing.
///
/// The wallet library reports a transaction that paid nobody but the
/// wallet itself as one that went out with an amount of nothing, when
/// the wallet that looks at it did not make it: after a restore, or
/// where the same wallet is open in another app. All it cost is its fee,
/// so in a list it was the fee standing there as a payment of its own.
/// By the owner's decision of 29 November 2026 such an entry is not
/// listed. The balance has the fee taken off all the same, which no
/// entry then accounts for.
List<Transfer> paymentsListed(List<Transfer> history) => [
  for (final transfer in history)
    if (transfer.direction != Direction.outgoing ||
        !isNoAmount(transfer.amount))
      transfer,
];

/// One payment in a list: which way it went, when, and how much, in XMR
/// and, where a price is known, in dollars at that price. Home and the
/// journal draw the same row, and pressing it leads to the payment.
class ActivityRow extends StatelessWidget {
  const ActivityRow({
    super.key,
    required this.transfer,
    required this.hidden,
    required this.rate,
    this.onTap,
  });

  final Transfer transfer;

  /// What pressing the row does; nothing where it is null.
  final VoidCallback? onTap;

  /// Amounts are not shown: for a screen someone else can see.
  final bool hidden;

  /// Today's price of one XMR; null where no dollars are to be shown.
  final UsdRate? rate;

  /// How many confirmations make received funds spendable.
  static const settled = 10;

  /// How much of the row's width the amount may take before it is drawn
  /// smaller. The words on the left wrap in what is left.
  static const _amountShare = 0.62;

  String _when(AppLocalizations text) {
    if (transfer.failed) return text.activityFailed;
    if (transfer.pending || transfer.confirmations == 0) {
      return text.activityUnconfirmed;
    }
    if (transfer.confirmations < settled) {
      return text.activityConfirming(transfer.confirmations);
    }
    final time = DateTime.fromMillisecondsSinceEpoch(transfer.timestamp * 1000);
    return DateFormat.yMMMd(text.localeName).add_Hm().format(time);
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context)!;
    final incoming = transfer.direction == Direction.incoming;
    // A sign and a label as well as a colour, so that the two can be told
    // apart without it.
    final sign = incoming ? '+' : '−';
    // The dollars are those of the exact amount, not of the one written.
    final worth = rate?.cents(transfer.amount);
    final colour = transfer.failed
        ? VeilPalette.of(context).muted
        : incoming
        ? VeilPalette.of(context).threadNavy
        : VeilPalette.of(context).threadCrimson;
    final row = Padding(
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: LayoutBuilder(
        builder: (context, row) => Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    incoming ? text.activityReceived : text.activitySent,
                    style: VeilText.body,
                  ),
                  Text(_when(text), style: VeilText.secondaryIn(context)),
                ],
              ),
            ),
            const SizedBox(width: 12),
            if (!hidden)
              ConstrainedBox(
                constraints: BoxConstraints(
                  maxWidth: row.maxWidth * _amountShare,
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.end,
                  children: [
                    // Eight places at most, and all of them on show: an
                    // amount too wide for its share is drawn smaller,
                    // never cut.
                    FittedBox(
                      fit: BoxFit.scaleDown,
                      alignment: Alignment.centerRight,
                      child: Text(
                        '$sign${xmrShown(transfer.amount)}',
                        style: VeilText.listAmount.copyWith(color: colour),
                        maxLines: 1,
                      ),
                    ),
                    // About, and without the sign: which way the payment
                    // went is said by the line above.
                    if (worth != null)
                      FittedBox(
                        fit: BoxFit.scaleDown,
                        alignment: Alignment.centerRight,
                        child: Text(
                          text.activityUsd(usdWritten(worth, text.localeName)),
                          style: VeilText.secondaryIn(context),
                          maxLines: 1,
                        ),
                      ),
                  ],
                ),
              ),
          ],
        ),
      ),
    );
    if (onTap == null) return row;
    return Semantics(
      button: true,
      child: InkWell(onTap: onTap, child: row),
    );
  }
}
