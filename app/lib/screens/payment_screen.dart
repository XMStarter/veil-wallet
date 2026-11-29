import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:intl/intl.dart';

import '../core/backend.dart';
import '../core/fiat.dart';
import '../l10n/app_localizations.dart';
import '../theme/colors.dart';
import '../theme/type.dart';
import '../widgets/activity_row.dart';
import '../widgets/address_text.dart';
import '../widgets/notice.dart';
import '../widgets/veil_button.dart';
import '../widgets/veil_screen.dart';

/// One payment of the history, with what a row of a list has no room
/// for: its amount to the last place, the fee it cost, the block it is
/// in, the address it came to, and the identifier of its transaction, to
/// copy.
///
/// Everything on it is what the core reports about the payment; nothing
/// is asked of the core and nothing is worked out here. Whom a payment
/// went to is not shown: the core does not report it, and a wallet
/// restored from its phrase would not know it.
class PaymentScreen extends StatefulWidget {
  const PaymentScreen({
    super.key,
    required this.backend,
    required this.transfer,
    required this.hidden,
  });

  final WalletBackend backend;

  /// The payment as the list had it when its row was pressed. The screen
  /// shows what the wallet says about it now.
  final Transfer transfer;

  /// Whether amounts are hidden; Home owns it.
  final ValueNotifier<bool> hidden;

  @override
  State<PaymentScreen> createState() => _PaymentScreenState();
}

class _PaymentScreenState extends State<PaymentScreen> {
  /// The identifier was put into the clipboard.
  bool _copied = false;

  /// The system did not take it.
  bool _copyFailed = false;

  /// The payment as the wallet has it now: the entry of the history that
  /// is the one this screen was opened for. One transaction can pay
  /// several of the wallet's addresses and is then several entries, so
  /// the identifier alone does not tell them apart.
  Transfer _now() {
    final opened = widget.transfer;
    final history = widget.backend.state.value?.history ?? const <Transfer>[];
    for (final entry in history.reversed) {
      if (entry.txid == opened.txid &&
          entry.direction == opened.direction &&
          entry.amount == opened.amount &&
          listEquals(entry.addressIndices, opened.addressIndices)) {
        return entry;
      }
    }
    // Not in the history any more: what was known when the row was
    // pressed stays on show.
    return opened;
  }

  Future<void> _copy(String txid) async {
    var taken = true;
    try {
      // For a while, not for good: the device takes it out again.
      await widget.backend.device.copy(txid);
    } on PlatformException {
      taken = false;
    } on MissingPluginException {
      taken = false;
    }
    if (!mounted) return;
    setState(() {
      _copied = taken;
      _copyFailed = !taken;
    });
  }

  String _state(AppLocalizations text, Transfer transfer) {
    if (transfer.failed) return text.activityFailed;
    if (transfer.pending || transfer.confirmations == 0) {
      return text.activityUnconfirmed;
    }
    if (transfer.confirmations < ActivityRow.settled) {
      return text.activityConfirming(transfer.confirmations);
    }
    return text.paymentConfirmed;
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context)!;
    final backend = widget.backend;
    return ListenableBuilder(
      // Drawn again when the wallet changes, when the price does, and
      // when amounts are hidden or shown.
      listenable: Listenable.merge([
        backend.state,
        backend.usdRate,
        widget.hidden,
      ]),
      builder: (context, _) {
        final transfer = _now();
        final hidden = widget.hidden.value;
        final incoming = transfer.direction == Direction.incoming;
        final palette = VeilPalette.of(context);
        final colour = transfer.failed
            ? palette.muted
            : incoming
            ? palette.threadNavy
            : palette.threadCrimson;
        final worth = hidden
            ? null
            : UsdRate.read(backend.usdRate.value)?.cents(transfer.amount);
        return VeilScreen(
          title: text.paymentTitle,
          actions: [
            if (transfer.txid.isNotEmpty)
              VeilButton(
                label: text.paymentCopy,
                primary: false,
                onPressed: () => _copy(transfer.txid),
              ),
            VeilQuietButton(
              label: text.back,
              onPressed: () => Navigator.of(context).pop(),
            ),
          ],
          children: [
            Text(
              incoming ? text.activityReceived : text.activitySent,
              style: VeilText.body,
              textAlign: TextAlign.center,
            ),
            const SizedBox(height: 4),
            if (hidden)
              Text(
                text.paymentHidden,
                style: VeilText.secondaryIn(context),
                textAlign: TextAlign.center,
              )
            else ...[
              // The amount itself, to its last place: a list rounds, this
              // screen does not. A sign as well as a colour.
              FittedBox(
                fit: BoxFit.scaleDown,
                child: Text(
                  '${incoming ? '+' : '−'}${text.amountXmr(transfer.amount)}',
                  key: const Key('payment amount'),
                  style: VeilText.amount.copyWith(color: colour),
                  maxLines: 1,
                ),
              ),
              if (worth != null)
                Text(
                  text.activityUsd(usdWritten(worth, text.localeName)),
                  style: VeilText.body.copyWith(color: palette.muted),
                  textAlign: TextAlign.center,
                ),
            ],
            const SizedBox(height: 20),
            const Divider(),
            if (transfer.timestamp > 0) ...[
              _Line(
                text.paymentWhen,
                DateFormat.yMMMd(text.localeName).add_Hm().format(
                  DateTime.fromMillisecondsSinceEpoch(
                    transfer.timestamp * 1000,
                  ),
                ),
              ),
              const Divider(),
            ],
            _Line(text.paymentState, _state(text, transfer)),
            const Divider(),
            // The sender paid the fee of a payment that came in; the
            // core reports none for it.
            if (!incoming && !hidden) ...[
              _Line(text.paymentFee, text.amountXmr(transfer.fee)),
              const Divider(),
            ],
            if (incoming && transfer.addressIndices.isNotEmpty) ...[
              _Line(text.paymentAddress, transfer.addressIndices.join(', ')),
              const Divider(),
            ],
            if (transfer.blockHeight > 0) ...[
              _Line(
                text.paymentBlock,
                NumberFormat.decimalPattern(text.localeName)
                    .format(transfer.blockHeight),
              ),
              const Divider(),
            ],
            if (transfer.txid.isNotEmpty) ...[
              const SizedBox(height: 18),
              Text(
                text.paymentId.toUpperCase(),
                style: VeilText.headingIn(context),
              ),
              const SizedBox(height: 8),
              Container(
                color: palette.surface,
                padding: const EdgeInsets.all(12),
                child: AddressText(transfer.txid),
              ),
              if (_copied) ...[
                const SizedBox(height: 8),
                Text(
                  text.paymentCopied,
                  style: VeilText.secondaryIn(context),
                  textAlign: TextAlign.center,
                ),
              ],
              if (_copyFailed) ProblemText(text.paymentCopyFailed),
              const SizedBox(height: 16),
              // Who is asked about a transaction learns which one the
              // asker cares about.
              Notice(text.paymentLookup),
            ],
            if (!incoming) ...[
              const SizedBox(height: 12),
              Text(text.paymentNoPayee, style: VeilText.secondaryIn(context)),
            ],
          ],
        );
      },
    );
  }
}

/// A name and what it stands at, on one line; a long value wraps under
/// itself.
class _Line extends StatelessWidget {
  const _Line(this.label, this.value);

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.baseline,
        textBaseline: TextBaseline.alphabetic,
        children: [
          Text(label, style: VeilText.secondaryIn(context)),
          const SizedBox(width: 12),
          Expanded(
            child: Text(value, style: VeilText.body, textAlign: TextAlign.end),
          ),
        ],
      ),
    );
  }
}
