// One payment on a screen of its own, reached from its row on Home or in
// the journal: the amount to its last place, the fee, the block, the
// address it came to, and the identifier of its transaction, to copy.
// The wallet only pretends.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:veil/core/backend.dart';
import 'package:veil/widgets/activity_row.dart';

import 'support.dart';

/// Identifiers of the right shape: sixty-four characters of hexadecimal.
/// No transaction has them.
const sentId =
    '7c1e90ab44d2e6f103b85a7dc29e1f608d34b7a26e05f9c12ab3d480517ec3f9';
const receivedId =
    '0b5d17e3a9c4682f0d1e7a3b5c9f24680ace13579bdf02468ace13579bdf0a1c';

/// Spaces of every kind as plain ones, to compare what a locale writes
/// without naming the space it uses.
String plain(String text) => text.replaceAll(RegExp('[\u00A0\u202F]'), ' ');

Transfer sent({int confirmations = 100, bool failed = false}) => Transfer(
  txid: sentId,
  direction: Direction.outgoing,
  amount: '0.250000000001',
  fee: '0.0000306',
  blockHeight: confirmations == 0 ? 0 : 3541208,
  confirmations: confirmations,
  timestamp: DateTime(2026, 11, 27, 18, 42).millisecondsSinceEpoch ~/ 1000,
  pending: confirmations == 0 && !failed,
  failed: failed,
  addressIndices: const [],
);

Transfer received({
  String amount = '1.204567891234',
  int confirmations = 100,
  List<int> addresses = const [3],
}) => Transfer(
  txid: receivedId,
  direction: Direction.incoming,
  amount: amount,
  fee: '0.00',
  blockHeight: 3540112,
  confirmations: confirmations,
  timestamp: DateTime(2026, 11, 24, 9, 15).millisecondsSinceEpoch ~/ 1000,
  pending: false,
  failed: false,
  addressIndices: addresses,
);

/// A wallet that is open on Home, synchronised, with [history].
Future<FakeBackend> openHome(
  WidgetTester tester,
  String language,
  List<Transfer> history, {
  Size size = const Size(420, 1600),
}) async {
  final backend = FakeBackend(hasWallet: true, confirmed: true);
  await pumpApp(tester, language, backend: backend, size: size);
  await type(tester, language == 'ru' ? 'Пароль' : 'Password', testPassword);
  await press(tester, language == 'ru' ? 'Открыть кошелёк' : 'Open wallet');
  backend.report(
    tor: const TorStatus(TorState.ready, 100, null),
    sync: const SyncStatus(
      SyncPhase.done,
      walletHeight: 3541300,
      nodeHeight: 3541300,
    ),
    history: history,
  );
  await tester.pumpAndSettle();
  return backend;
}

/// Presses the row that shows [amount].
Future<void> pressRow(WidgetTester tester, String amount) async {
  final row = find.ancestor(
    of: find.text(amount),
    matching: find.byType(ActivityRow),
  );
  await tester.ensureVisible(row);
  await tester.tap(row);
  await tester.pumpAndSettle();
}

String amountOnShow(WidgetTester tester) =>
    tester.widget<Text>(find.byKey(const Key('payment amount'))).data!;

void main() {
  setUpAll(loadFonts);

  testWidgets('a payment that went out says its amount exactly and its fee', (
    tester,
  ) async {
    await openHome(tester, 'en', [received(), sent()]);
    // The list rounds; the payment's own screen does not.
    expect(find.text('−0.25'), findsOneWidget);
    await pressRow(tester, '−0.25');

    expect(find.text('PAYMENT'), findsOneWidget);
    expect(find.text('Sent'), findsOneWidget);
    expect(amountOnShow(tester), '−0.250000000001 XMR');
    expect(find.text('Nov 27, 2026 18:42'), findsOneWidget);
    expect(find.text('Confirmed'), findsOneWidget);
    expect(find.text('Network fee'), findsOneWidget);
    expect(find.text('0.0000306 XMR'), findsOneWidget);
    expect(find.text('3,541,208'), findsOneWidget);
    // An address is where a payment came in, not where one went.
    expect(find.text('Address number'), findsNothing);
    expect(find.textContaining('does not show whom'), findsOneWidget);

    // The identifier, in groups of four, whole.
    expect(find.text('TRANSACTION ID'), findsOneWidget);
    // What looking at a payment gives away, which is nothing, comes
    // before what copying its identifier somewhere else does.
    expect(
      find.textContaining('tells nobody anything about it'),
      findsOneWidget,
    );
    expect(find.textContaining('only if you copy this ID'), findsOneWidget);
    expect(shown('7c1e 90ab 44d2'), findsOneWidget);
    expect(shown('517e c3f9'), findsOneWidget);
    expect(find.bySemanticsLabel(sentId), findsOneWidget);

    await press(tester, 'Back');
    expect(find.text('WALLET'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a payment that came in says the address and no fee', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', [sent(), received()]);
    backend.usdRate.value = '420';
    await tester.pumpAndSettle();
    await pressRow(tester, '+1.20456789');

    expect(find.text('Received'), findsOneWidget);
    expect(amountOnShow(tester), '+1.204567891234 XMR');
    // The dollars of the exact amount: 1.204567891234 × 420.
    expect(find.text(r'≈ $505.92'), findsOneWidget);
    expect(find.text('Address number'), findsOneWidget);
    expect(find.text('3'), findsOneWidget);
    expect(find.text('3,540,112'), findsOneWidget);
    // The sender paid the fee, and the wallet knows who it is itself.
    expect(find.text('Network fee'), findsNothing);
    expect(find.textContaining('does not show whom'), findsNothing);
    expect(shown('0b5d 17e3'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the identifier is copied for a minute, and it is said', (
    tester,
  ) async {
    final copied = clipboard(tester);
    await openHome(tester, 'en', [sent()]);
    await pressRow(tester, '−0.25');
    expect(find.textContaining('is in the clipboard'), findsNothing);

    await press(tester, 'Copy the ID');
    expect(copied, [sentId]);
    expect(
      find.text(
        'The ID is in the clipboard. It is taken out again in a minute.',
      ),
      findsOneWidget,
    );

    // Still what the clipboard holds a minute later: taken out again.
    await tester.pump(const Duration(seconds: 61));
    await tester.pumpAndSettle();
    expect(copied, [sentId, '']);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the screen follows the payment as it is confirmed', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', [sent(confirmations: 0)]);
    await pressRow(tester, '−0.25');
    expect(find.text('Not confirmed yet'), findsOneWidget);
    // Not in a block yet, so there is none to name.
    expect(find.text('Block'), findsNothing);

    backend.report(history: [sent(confirmations: 4)]);
    await tester.pumpAndSettle();
    expect(find.text('4 of 10 confirmations'), findsOneWidget);
    expect(find.text('3,541,208'), findsOneWidget);

    backend.report(history: [sent(confirmations: 10)]);
    await tester.pumpAndSettle();
    expect(find.text('Confirmed'), findsOneWidget);

    // A payment that failed says so, and is not coloured as money gone.
    backend.report(history: [sent(confirmations: 0, failed: true)]);
    await tester.pumpAndSettle();
    expect(find.text('Failed'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('one transaction to two addresses is two payments', (
    tester,
  ) async {
    await openHome(tester, 'en', [
      received(amount: '0.40', addresses: const [2]),
      received(amount: '0.60', addresses: const [5]),
    ]);
    await pressRow(tester, '+0.40');
    expect(amountOnShow(tester), '+0.40 XMR');
    expect(find.text('2'), findsOneWidget);
    await press(tester, 'Back');
    await pressRow(tester, '+0.60');
    expect(amountOnShow(tester), '+0.60 XMR');
    expect(find.text('5'), findsOneWidget);
  });

  testWidgets('hidden amounts are hidden on the payment too', (tester) async {
    final backend = await openHome(tester, 'en', [received(), sent()]);
    backend.report(total: '0.954567891233');
    backend.usdRate.value = '420';
    await tester.pumpAndSettle();
    await tester.tap(find.text('0.954567891233 XMR'));
    await tester.pumpAndSettle();

    // The rows are still there to press, without their amounts.
    await tester.tap(find.text('Sent'));
    await tester.pumpAndSettle();
    expect(find.text('PAYMENT'), findsOneWidget);
    expect(find.text('Amounts are hidden'), findsOneWidget);
    expect(find.byKey(const Key('payment amount')), findsNothing);
    expect(find.textContaining('XMR'), findsNothing);
    expect(find.textContaining('≈'), findsNothing);
    expect(find.text('Network fee'), findsNothing);
    // What is no amount is still said.
    expect(find.text('Confirmed'), findsOneWidget);
    expect(shown('7c1e 90ab'), findsOneWidget);
  });

  testWidgets('the journal leads to a payment and back to itself', (
    tester,
  ) async {
    await openHome(tester, 'en', [
      for (var number = 1; number <= 6; number++)
        transfer(direction: Direction.incoming, amount: '$number.00'),
      sent(),
    ]);
    await press(tester, 'All activity');
    await pressRow(tester, '+1.00');
    expect(find.text('PAYMENT'), findsOneWidget);
    expect(amountOnShow(tester), '+1.00 XMR');
    await press(tester, 'Back');
    expect(find.text('ACTIVITY'), findsOneWidget);
    expect(find.text('7 payments.'), findsOneWidget);
  });

  testWidgets('the wallet locks itself from a payment too', (tester) async {
    final backend = await openHome(tester, 'en', [sent()]);
    await backend.saveSettings(const AppSettings(autoLockMinutes: 1));
    await pressRow(tester, '−0.25');
    expect(find.text('PAYMENT'), findsOneWidget);

    await tester.pump(const Duration(seconds: 61));
    await tester.pumpAndSettle();
    expect(backend.state.value, isNull);
    expect(find.text('OPEN WALLET'), findsOneWidget);
    expect(find.text('PAYMENT'), findsNothing);
    expect(shown('7c1e 90ab'), findsNothing);
  });

  for (final scale in [1.0, 1.5]) {
    testWidgets('a payment in Russian fits a narrow window, type at $scale', (
      tester,
    ) async {
      tester.platformDispatcher.textScaleFactorTestValue = scale;
      addTearDown(tester.platformDispatcher.clearAllTestValues);
      final backend = await openHome(tester, 'ru', [
        received(amount: '18446744.073709551615', addresses: const [1, 2, 3]),
        sent(confirmations: 4),
      ], size: const Size(320, 640));
      backend.usdRate.value = '999999999';
      await tester.pumpAndSettle();

      await pressRow(tester, '−0.25');
      expect(find.text('ОПЕРАЦИЯ'), findsOneWidget);
      expect(find.text('Отправлено'), findsOneWidget);
      expect(amountOnShow(tester), '−0.250000000001 XMR');
      expect(find.text('4 из 10 подтверждений'), findsOneWidget);
      expect(find.text('Комиссия сети'), findsOneWidget);
      // The block, grouped as Russian groups a number.
      expect(
        find.byWidgetPredicate(
          (widget) =>
              widget is Text &&
              widget.data != null &&
              plain(widget.data!) == '3 541 208',
        ),
        findsOneWidget,
      );
      expect(find.text('НОМЕР ТРАНЗАКЦИИ'), findsOneWidget);
      expect(find.text('СКОПИРОВАТЬ НОМЕР'), findsOneWidget);
      expect(tester.takeException(), isNull);
      await press(tester, 'Назад');

      await pressRow(tester, '+18446744.07370955');
      expect(amountOnShow(tester), '+18446744.073709551615 XMR');
      expect(find.text('Номер адреса'), findsOneWidget);
      expect(find.text('1, 2, 3'), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  }
}
