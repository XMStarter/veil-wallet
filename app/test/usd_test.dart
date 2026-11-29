// What a payment is worth in dollars: the arithmetic, how it is written,
// and where Home says it. The price is one the test names; nothing in
// the app fetches one.

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:veil/core/backend.dart';
import 'package:veil/core/fiat.dart';

import 'support.dart';

/// Spaces of every kind as plain ones, to compare what a locale writes
/// without naming the space it uses.
String plain(String text) => text.replaceAll(RegExp(r'[  ]'), ' ');

/// A wallet that is open on Home with three payments in its history.
Future<FakeBackend> openHome(
  WidgetTester tester,
  String language, {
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
    total: '14.195678901234',
    unlocked: '12.35',
    locked: '1.845678901234',
    history: [
      transfer(direction: Direction.incoming, amount: '12.50'),
      transfer(direction: Direction.outgoing, amount: '0.15'),
      transfer(
        direction: Direction.incoming,
        amount: '1.845678901234',
        confirmations: 4,
      ),
    ],
  );
  await tester.pumpAndSettle();
  return backend;
}

void main() {
  setUpAll(loadFonts);

  test('a price is digits with at most one point, or it is no price', () {
    for (final text in ['153.20', '153', '0.5', '0.00000001', '999999999']) {
      expect(UsdRate.read(text), isNotNull, reason: text);
    }
    for (final text in [
      null,
      '',
      '0',
      '0.00',
      ' 153',
      '153 ',
      '1,5',
      '1e3',
      '-1',
      '+1',
      '.5',
      '5.',
      '1.2.3',
      '1.123456789',
      '1234567890',
      '0x10',
      'NaN',
      '١٥٣',
    ]) {
      expect(UsdRate.read(text), isNull, reason: '$text');
    }
  });

  test('an amount is worth its cents, rounded up from a half', () {
    final rate = UsdRate.read('153.20')!;
    expect(rate.cents('1'), BigInt.from(15320));
    expect(rate.cents('12.50'), BigInt.from(191500));
    expect(rate.cents('0.15'), BigInt.from(2298));
    // 1.845678901234 × 153.20 = 282.7580076…
    expect(rate.cents('1.845678901234'), BigInt.from(28276));
    expect(rate.cents('0'), BigInt.zero);
    // The smallest amount there is, which no cent is made of.
    expect(rate.cents('0.000000000001'), BigInt.zero);
    // Half a cent goes up, less than half goes down.
    expect(UsdRate.read('0.5')!.cents('0.01'), BigInt.one);
    expect(UsdRate.read('0.49')!.cents('0.01'), BigInt.zero);
    // Every place of an amount counts: this is one cent only with the
    // last of its twelve.
    expect(UsdRate.read('5000000')!.cents('0.000000000001'), BigInt.zero);
    expect(UsdRate.read('5000000')!.cents('0.000000001'), BigInt.one);
    // What is no amount is worth nothing that could be shown.
    for (final amount in ['', 'all', '1,5', '-1', '1e3', '1.0000000000001']) {
      expect(rate.cents(amount), isNull, reason: amount);
    }
  });

  test('dollars are written the way the language writes money', () {
    expect(usdWritten(BigInt.from(123456), 'en'), r'$1,234.56');
    expect(plain(usdWritten(BigInt.from(123456), 'ru')), r'1 234,56 $');
    expect(usdWritten(BigInt.from(5), 'en'), r'$0.05');
    expect(usdWritten(BigInt.zero, 'en'), r'$0.00');
    expect(plain(usdWritten(BigInt.from(99), 'ru')), r'0,99 $');
    // More than a floating-point number keeps to the cent.
    expect(
      usdWritten(BigInt.parse('1234567890123456789'), 'en'),
      r'$12,345,678,901,234,567.89',
    );
  });

  testWidgets('with a price every payment on Home says its dollars', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en');
    expect(find.textContaining('≈'), findsNothing);
    backend.usdRate.value = '153.20';
    await tester.pumpAndSettle();
    expect(find.text(r'≈ $1,915.00'), findsOneWidget);
    expect(find.text(r'≈ $22.98'), findsOneWidget);
    expect(find.text(r'≈ $282.76'), findsOneWidget);
    expect(find.text("In dollars at today's rate."), findsOneWidget);
    // And the balance, in one line under it.
    expect(
      tester.widget<Text>(find.byKey(const Key('balance in dollars'))).data,
      r'≈ $2,174.78',
    );
    // The amounts in XMR are still there, as they were.
    expect(find.text('+12.50'), findsOneWidget);
    expect(find.text('−0.15'), findsOneWidget);
    expect(tester.takeException(), isNull);

    // A new price is a new figure, with nothing else changed.
    backend.usdRate.value = '200';
    await tester.pumpAndSettle();
    expect(find.text(r'≈ $2,500.00'), findsOneWidget);
    expect(find.text(r'≈ $1,915.00'), findsNothing);
    expect(find.text(r'≈ $2,839.14'), findsOneWidget);
  });

  testWidgets('the balance says its dollars quietly: under the XMR, above what '
      'is available, in the muted colour, and not at all when it is nothing', (
    tester,
  ) async {
    final backend = await openHome(tester, 'ru');
    backend.usdRate.value = '153.20';
    await tester.pumpAndSettle();
    final dollars = find.byKey(const Key('balance in dollars'));
    expect(plain(tester.widget<Text>(dollars).data!), '≈ 2 174,78 \$');
    final total = tester.getRect(find.text('14.195678901234 XMR'));
    final line = tester.getRect(dollars);
    final available = tester.getRect(find.textContaining('Доступно'));
    expect(line.top, greaterThanOrEqualTo(total.bottom));
    expect(available.top, greaterThanOrEqualTo(line.bottom));
    // Smaller than the balance by far, and not in ink.
    final style = tester.widget<Text>(dollars).style!;
    expect(style.fontSize, lessThan(20));
    expect(
      style.color,
      isNot(tester.widget<Text>(find.text('14.195678901234 XMR')).style!.color),
    );

    backend.report(
      total: '0.00',
      unlocked: '0.00',
      locked: '0.00',
      history: [],
    );
    await tester.pumpAndSettle();
    expect(dollars, findsNothing);
    expect(find.textContaining('≈'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('and in Russian, as Russian writes money', (tester) async {
    final backend = await openHome(tester, 'ru');
    backend.usdRate.value = '153.20';
    await tester.pumpAndSettle();
    final written = tester
        .widgetList<Text>(find.textContaining('≈'))
        .map((text) => plain(text.data!))
        .toList();
    expect(
      written,
      containsAll([r'≈ 1 915,00 $', r'≈ 22,98 $', r'≈ 282,76 $']),
    );
    expect(find.text('В долларах по сегодняшнему курсу.'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('without a price, or with one that cannot be read, Home names '
      'no dollar', (tester) async {
    final backend = await openHome(tester, 'en');
    for (final price in [null, '', '0', 'a lot', '1,5', '-153.20']) {
      backend.usdRate.value = price;
      await tester.pumpAndSettle();
      expect(find.textContaining('≈'), findsNothing, reason: '$price');
      expect(find.textContaining(r'$'), findsNothing, reason: '$price');
      expect(find.textContaining('dollars'), findsNothing, reason: '$price');
      expect(find.text('+12.50'), findsOneWidget);
    }
  });

  testWidgets('amounts that are hidden are hidden in dollars too', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en');
    backend.usdRate.value = '153.20';
    await tester.pumpAndSettle();
    expect(find.textContaining('≈'), findsNWidgets(4));

    await tester.tap(find.text('14.195678901234 XMR'));
    await tester.pumpAndSettle();
    expect(find.text('Balance hidden'), findsOneWidget);
    expect(find.textContaining('≈'), findsNothing);
    expect(find.textContaining(r'$'), findsNothing);
    expect(find.textContaining('dollars'), findsNothing);

    await tester.tap(find.text('Balance hidden'));
    await tester.pumpAndSettle();
    expect(find.textContaining('≈'), findsNWidgets(4));
  });

  testWidgets('a wallet without payments says nothing about dollars', (
    tester,
  ) async {
    final backend = await openHome(tester, 'en');
    backend
      ..report(history: [])
      ..usdRate.value = '153.20';
    await tester.pumpAndSettle();
    expect(find.text('No payments yet.'), findsOneWidget);
    expect(find.textContaining('dollars'), findsNothing);
  });

  for (final language in ['en', 'ru']) {
    testWidgets('nothing spills over in a narrow window, with long amounts and '
        'a high price ($language)', (tester) async {
      final backend = await openHome(
        tester,
        language,
        size: const Size(320, 640),
      );
      backend
        ..report(
          history: [
            transfer(
              direction: Direction.incoming,
              amount: '1234.567890123456',
            ),
            transfer(
              direction: Direction.outgoing,
              amount: '999999.999999999999',
              confirmations: 3,
            ),
          ],
        )
        ..usdRate.value = '98765.4321';
      await tester.pumpAndSettle();
      // The two payments, and the balance.
      expect(find.textContaining('≈'), findsNWidgets(3));
      expect(tester.takeException(), isNull);
    });
  }
}
