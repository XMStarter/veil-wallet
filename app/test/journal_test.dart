// The journal: Home shows the latest five payments and leads to a screen
// with all of them, and a list of payments writes an amount with eight
// decimal places at most. The wallet only pretends.

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:veil/core/amount.dart';
import 'package:veil/core/backend.dart';
import 'package:veil/widgets/activity_row.dart';

import 'support.dart';

/// Noon on the fifteenth of a month, which is that month in every time
/// zone, as the core tells a time.
int midMonth(int year, int month) =>
    DateTime.utc(year, month, 15, 12).millisecondsSinceEpoch ~/ 1000;

/// [count] payments, oldest first as the core keeps them, of 1.00, 2.00
/// and so on, in turn received and sent, all made in [month] of 2026.
List<Transfer> payments(int count, {int month = 11}) => [
  for (var number = 1; number <= count; number++)
    transfer(
      direction: number.isOdd ? Direction.incoming : Direction.outgoing,
      amount: '$number.00',
      timestamp: midMonth(2026, month) + number,
    ),
];

/// How the payment of [number] in [payments] is written in a list.
String written(int number) => '${number.isOdd ? '+' : '−'}$number.00';

/// A wallet that is open on Home, synchronised, with [history].
Future<FakeBackend> openHome(
  WidgetTester tester,
  String language,
  List<Transfer> history, {
  Size size = windowSize,
}) async {
  final backend = FakeBackend(hasWallet: true, confirmed: true);
  await pumpApp(tester, language, backend: backend, size: size);
  await type(tester, language == 'ru' ? 'Пароль' : 'Password', testPassword);
  await press(tester, language == 'ru' ? 'Открыть кошелёк' : 'Open wallet');
  backend.report(
    tor: const TorStatus(TorState.ready, 100, null),
    sync: const SyncStatus(
      SyncPhase.done,
      walletHeight: 2256644,
      nodeHeight: 2256644,
    ),
    history: history,
  );
  await tester.pumpAndSettle();
  return backend;
}

/// A window tall enough for a journal of a dozen payments to be drawn
/// whole, so that a test can look for any of them.
const tall = Size(420, 2400);

void main() {
  setUpAll(loadFonts);

  test('a list writes an amount with eight places at most', () {
    const shown = {
      // As it stands, where it is short enough.
      '0.25': '0.25',
      '0.031875': '0.031875',
      '0.12345678': '0.12345678',
      '12.50': '12.50',
      '0.00': '0.00',
      // To the nearest, and up from a half.
      '1.204567891234': '1.20456789',
      '1.845678901234': '1.8456789',
      '0.123456784999': '0.12345678',
      '0.123456785': '0.12345679',
      '0.000000012345': '0.00000001',
      '0.000000005': '0.00000001',
      // No zeros at the end beyond the two every amount has.
      '2.500000004': '2.50',
      '2.510000004': '2.51',
      '0.100000000001': '0.10',
      '3.000000000000': '3.00',
      // A rounding that reaches the whole part.
      '0.999999996': '1.00',
      '9.999999995': '10.00',
      '18446744.073709551615': '18446744.07370955',
      // Two places at least, also where the core wrote fewer.
      '1': '1.00',
      '0.1': '0.10',
      '007.5': '7.50',
      // Something is never written as nothing: it is written exactly.
      '0.000000000001': '0.000000000001',
      '0.000000004999': '0.000000004999',
      '0.000000004': '0.000000004',
    };
    shown.forEach(
      (exact, list) => expect(xmrShown(exact), list, reason: exact),
    );
    // What is no amount is left as it is, not made into one.
    for (final text in [
      '',
      'all',
      '1,5',
      '-1',
      '1e3',
      '.5',
      '5.',
      ' 1',
      '1.2.3',
    ]) {
      expect(xmrShown(text), text, reason: text);
    }
  });

  testWidgets('Home shows the latest five and the way to the rest', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', payments(5));
    for (var number = 1; number <= 5; number++) {
      expect(find.text(written(number)), findsOneWidget);
    }
    // Five payments are all on Home: there is nothing more to lead to.
    expect(find.byKey(const Key('all activity')), findsNothing);
    expect(find.text('ALL ACTIVITY'), findsNothing);

    backend.report(history: payments(6));
    await tester.pumpAndSettle();
    expect(find.byType(ActivityRow), findsNWidgets(5));
    // The oldest has left Home, the five after it are there.
    expect(find.text(written(1)), findsNothing);
    for (var number = 2; number <= 6; number++) {
      expect(find.text(written(number)), findsOneWidget);
    }
    expect(find.text('ALL ACTIVITY'), findsOneWidget);
    expect(find.text('6 payments'), findsOneWidget);
    expect(find.text('RECENT ACTIVITY'), findsOneWidget);

    await press(tester, 'All activity');
    expect(find.text('ACTIVITY'), findsOneWidget);
    expect(find.text(written(1)), findsOneWidget);
    await press(tester, 'Back');
    expect(find.text('WALLET'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  // The wallet library reports a transaction that paid nobody but the
  // wallet itself, and that this wallet did not make, as one that went
  // out with an amount of nothing. All there is to it is its fee, and a
  // list of payments does not show it as a payment of its own.
  testWidgets('what went out and carried nothing is not listed as a payment', (
    tester,
  ) async {
    Transfer nothing(int number) => transfer(
      direction: Direction.outgoing,
      amount: '0.00',
      timestamp: 1795400000 + number,
      txid: 'only-a-fee-$number',
    );
    // Five payments and two entries that are only a fee, the newest of
    // all among them.
    final history = [nothing(0), ...payments(5), nothing(999999)];
    final backend = await openHome(tester, 'en', history);
    expect(find.byType(ActivityRow), findsNWidgets(5));
    for (var number = 1; number <= 5; number++) {
      expect(find.text(written(number)), findsOneWidget);
    }
    expect(find.text('−0.00'), findsNothing);
    // Five are listed, so there is nothing more to lead to, whatever the
    // history counts.
    expect(find.byKey(const Key('all activity')), findsNothing);

    // With a sixth payment the journal is there, and counts what it
    // lists.
    backend.report(history: [nothing(0), ...payments(6), nothing(999999)]);
    await tester.pumpAndSettle();
    expect(find.text('6 payments'), findsOneWidget);
    await press(tester, 'All activity');
    expect(find.text('−0.00'), findsNothing);
    expect(find.textContaining('6 payments'), findsWidgets);
    expect(tester.takeException(), isNull);

    // Only what went out with nothing: a payment that came in is listed
    // whatever it says, and so is one whose amount cannot be read.
    expect(isNoAmount('0.00'), isTrue);
    expect(isNoAmount('0'), isTrue);
    expect(isNoAmount('0.000000000000'), isTrue);
    expect(isNoAmount('0.000000000001'), isFalse);
    expect(isNoAmount('10.00'), isFalse);
    expect(isNoAmount(''), isFalse);
    expect(isNoAmount('none'), isFalse);
    final kept = paymentsListed([
      transfer(direction: Direction.incoming, amount: '0.00'),
      transfer(direction: Direction.outgoing, amount: 'none'),
      transfer(direction: Direction.outgoing, amount: '0.00'),
    ]);
    expect(kept.map((entry) => entry.direction), [
      Direction.incoming,
      Direction.outgoing,
    ]);
  });

  testWidgets('a list rounds an amount and the balance stays exact', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', [
      transfer(direction: Direction.incoming, amount: '1.204567891234'),
      transfer(direction: Direction.outgoing, amount: '0.123456785'),
      transfer(direction: Direction.incoming, amount: '2.500000004'),
      transfer(direction: Direction.incoming, amount: '0.000000000001'),
      transfer(direction: Direction.outgoing, amount: '0.031875'),
      transfer(direction: Direction.incoming, amount: '0.999999996'),
    ], size: tall);
    backend.report(
      total: '4.550111064235',
      unlocked: '3.550111068235',
      locked: '0.999999996',
    );
    await tester.pumpAndSettle();

    // The balance is the wallet's money to the last place.
    expect(find.text('4.550111064235 XMR'), findsOneWidget);
    expect(find.text('Available: 3.550111068235 XMR'), findsOneWidget);
    expect(find.text('Pending: 0.999999996 XMR'), findsOneWidget);

    // The rows are not: eight places at most, no zeros for the look of it.
    expect(find.text('+1.00'), findsOneWidget);
    expect(find.text('−0.031875'), findsOneWidget);
    expect(find.text('+0.000000000001'), findsOneWidget);
    expect(find.text('+2.50'), findsOneWidget);
    expect(find.text('−0.12345679'), findsOneWidget);
    expect(find.text('+1.204567891234'), findsNothing);

    // The journal writes them the same way.
    await press(tester, 'All activity');
    expect(find.text('+1.20456789'), findsOneWidget);
    expect(find.text('−0.12345679'), findsOneWidget);
    expect(find.text('+0.000000000001'), findsOneWidget);
    expect(find.textContaining('1.204567891234'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the dollars of a row are those of the exact amount', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', [
      // Written as 0.00000001, and worth what 0.000000014 is.
      transfer(direction: Direction.incoming, amount: '0.000000014'),
    ]);
    backend.usdRate.value = '500000000';
    await tester.pumpAndSettle();
    expect(find.text('+0.00000001'), findsOneWidget);
    expect(find.text(r'≈ $7.00'), findsOneWidget);
  });

  testWidgets('the journal lists every payment, newest first, by month', (
    tester,
  ) async {
    final history = [
      ...payments(2, month: 9),
      ...payments(7, month: 10).skip(2),
      ...payments(9, month: 11).skip(7),
      // Not in a block yet: the latest of all, as the core sorts them.
      transfer(
        direction: Direction.outgoing,
        amount: '10.00',
        confirmations: 0,
        pending: true,
        timestamp: midMonth(2026, 11) + 10,
      ),
    ];
    await openHome(tester, 'en', history, size: tall);
    await press(tester, 'All activity');

    expect(find.text('10 payments.'), findsOneWidget);
    expect(find.byType(ActivityRow), findsNWidgets(10));
    expect(find.text('Not confirmed yet'), findsOneWidget);

    double top(String text) => tester.getTopLeft(find.text(text)).dy;
    final order = [
      'NOVEMBER 2026',
      '−10.00',
      written(9),
      written(8),
      'OCTOBER 2026',
      written(7),
      written(6),
      written(5),
      written(4),
      written(3),
      'SEPTEMBER 2026',
      written(2),
      written(1),
    ];
    for (var at = 1; at < order.length; at++) {
      expect(find.text(order[at]), findsOneWidget, reason: order[at]);
      expect(
        top(order[at - 1]),
        lessThan(top(order[at])),
        reason: '${order[at - 1]} stands above ${order[at]}',
      );
    }
    expect(tester.takeException(), isNull);
  });

  testWidgets('the journal speaks Russian, with its count in the right case', (
    tester,
  ) async {
    final backend = await openHome(tester, 'ru', [
      ...payments(3, month: 10),
      ...payments(6, month: 11).skip(3),
    ], size: tall);
    expect(find.text('ВЕСЬ ЖУРНАЛ'), findsOneWidget);
    expect(find.text('6 операций'), findsOneWidget);
    await press(tester, 'Весь журнал');
    expect(find.text('ЖУРНАЛ'), findsOneWidget);
    expect(find.text('6 операций.'), findsOneWidget);
    expect(find.text('НОЯБРЬ 2026'), findsOneWidget);
    expect(find.text('ОКТЯБРЬ 2026'), findsOneWidget);
    expect(find.text('СКРЫТЬ СУММЫ'), findsOneWidget);

    // One, a few, many: the three forms Russian has.
    backend.report(history: payments(21));
    await tester.pumpAndSettle();
    expect(find.text('21 операция.'), findsOneWidget);
    backend.report(history: payments(22));
    await tester.pumpAndSettle();
    expect(find.text('22 операции.'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('what is hidden on Home is hidden in the journal, and back', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', payments(6));
    backend.report(total: '21.00');
    backend.usdRate.value = '100';
    await tester.pumpAndSettle();
    await tester.tap(find.text('21.00 XMR'));
    await tester.pumpAndSettle();
    expect(find.text('Balance hidden'), findsOneWidget);
    expect(find.text(written(6)), findsNothing);

    // Hidden there, hidden here, dollars included; how many payments
    // there are is not an amount.
    await press(tester, 'All activity');
    expect(find.byType(ActivityRow), findsNWidgets(6));
    expect(find.text(written(6)), findsNothing);
    expect(find.textContaining('≈'), findsNothing);
    expect(find.text('6 payments.'), findsOneWidget);
    expect(find.text('HIDE AMOUNTS'), findsNothing);

    await press(tester, 'Show amounts');
    expect(find.text(written(6)), findsOneWidget);
    expect(find.text(r'≈ $600.00'), findsOneWidget);
    expect(
      find.text("6 payments. In dollars at today's rate."),
      findsOneWidget,
    );
    expect(find.text('HIDE AMOUNTS'), findsOneWidget);

    // Shown here, shown there.
    await press(tester, 'Back');
    expect(find.text('Balance hidden'), findsNothing);
    expect(find.text('21.00 XMR'), findsOneWidget);
    expect(find.text(written(6)), findsOneWidget);

    // And hidden from here.
    await press(tester, 'All activity');
    await press(tester, 'Hide amounts');
    await press(tester, 'Back');
    expect(find.text('Balance hidden'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the journal follows the wallet while it is open', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en', payments(6), size: tall);
    await press(tester, 'All activity');
    expect(find.text('6 payments.'), findsOneWidget);
    expect(find.textContaining('As of the last finished'), findsNothing);
    expect(find.textContaining('may or may not have gone out'), findsNothing);

    // A synchronisation under way: the list may be behind, and says so.
    backend.report(
      sync: const SyncStatus(
        SyncPhase.running,
        walletHeight: 2256000,
        nodeHeight: 2256644,
      ),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('As of the last finished'), findsOneWidget);

    // It found a payment, which is confirmed as the blocks come.
    backend.report(
      sync: const SyncStatus(
        SyncPhase.done,
        walletHeight: 2256644,
        nodeHeight: 2256644,
      ),
      history: [
        ...payments(6),
        transfer(
          direction: Direction.incoming,
          amount: '0.75',
          confirmations: 3,
          timestamp: midMonth(2026, 11) + 7,
        ),
      ],
    );
    await tester.pumpAndSettle();
    expect(find.text('7 payments.'), findsOneWidget);
    expect(find.text('+0.75'), findsOneWidget);
    expect(find.text('3 of 10 confirmations'), findsOneWidget);
    expect(find.textContaining('As of the last finished'), findsNothing);

    // A payment in doubt may be missing from the list, and the list says
    // so instead of letting its absence be read as "not sent".
    backend.report(send: const SendStatus(SendPhase.outcomeUnknown));
    await tester.pumpAndSettle();
    expect(find.textContaining('Do not send it again'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a long journal builds the rows on show and reaches its end', (
    tester,
  ) async {
    await openHome(tester, 'en', payments(1500));
    await press(tester, 'All activity');
    expect(find.text('1500 payments.'), findsOneWidget);
    // Not fifteen hundred rows: those in the window and a few around it.
    expect(
      find.byType(ActivityRow, skipOffstage: false).evaluate().length,
      lessThan(40),
    );
    expect(find.text(written(1500)), findsOneWidget);
    expect(find.text(written(1)), findsNothing);

    final list = tester.state<ScrollableState>(find.byType(Scrollable).last);
    list.position.jumpTo(list.position.maxScrollExtent);
    await tester.pumpAndSettle();
    // The extent of a list built as it goes is an estimate; go on to the
    // end of what it turns out to be.
    list.position.jumpTo(list.position.maxScrollExtent);
    await tester.pumpAndSettle();
    expect(find.text(written(1)), findsOneWidget);
    expect(
      find.byType(ActivityRow, skipOffstage: false).evaluate().length,
      lessThan(40),
    );
    // The two buttons under the list have stayed where they were.
    expect(find.text('BACK').hitTestable(), findsOneWidget);
    expect(find.text('HIDE AMOUNTS').hitTestable(), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the wallet locks itself from the journal too', (tester) async {
    final backend = await openHome(tester, 'en', payments(6));
    await backend.saveSettings(const AppSettings(autoLockMinutes: 1));
    await press(tester, 'All activity');
    expect(find.text('ACTIVITY'), findsOneWidget);

    await tester.pump(const Duration(seconds: 61));
    await tester.pumpAndSettle();
    expect(backend.state.value, isNull);
    expect(find.text('OPEN WALLET'), findsOneWidget);
    // Nothing is left underneath to go back to.
    expect(find.text('ACTIVITY'), findsNothing);
    expect(find.text('BACK'), findsNothing);
    expect(find.text(written(6)), findsNothing);
  });

  for (final language in ['en', 'ru']) {
    for (final scale in [1.0, 1.5]) {
      testWidgets('rows fit a narrow window, type at $scale, in $language', (
        tester,
      ) async {
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        addTearDown(tester.platformDispatcher.clearAllTestValues);
        final backend = await openHome(tester, language, [
          ...payments(4),
          // The widest a row gets: an amount too small to round, in a
          // month with a long name, not confirmed, with its dollars.
          transfer(
            direction: Direction.outgoing,
            amount: '0.000000000001',
            confirmations: 4,
            timestamp: midMonth(2026, 9),
          ),
          transfer(
            direction: Direction.incoming,
            amount: '18446744.073709551615',
            timestamp: midMonth(2026, 9) + 1,
          ),
        ], size: const Size(320, 640));
        backend.usdRate.value = '999999999';
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);

        await press(tester, language == 'ru' ? 'Весь журнал' : 'All activity');
        expect(find.text('+18446744.07370955'), findsOneWidget);
        expect(find.text('−0.000000000001'), findsOneWidget);
        expect(tester.takeException(), isNull);
      });
    }
  }
}
