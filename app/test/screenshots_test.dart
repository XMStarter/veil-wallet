// Not a check: draws the screens with the app's own fonts and writes them
// to build/screenshots/ as PNG files, to look at without running the app.

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:veil/core/backend.dart';

import 'support.dart';

Future<void> capture(WidgetTester tester, String name) async {
  final boundary = tester.renderObject<RenderRepaintBoundary>(
    find.byType(RepaintBoundary).first,
  );
  await tester.runAsync(() async {
    final image = await boundary.toImage(pixelRatio: 2);
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    final file = File('build/screenshots/$name.png')
      ..createSync(recursive: true);
    file.writeAsBytesSync(bytes!.buffer.asUint8List());
  });
}

/// The texts the walk below presses and types by, per language.
const labels = {
  'en': (
    create: 'Create wallet',
    password: 'Password',
    repeat: 'Repeat the password',
    written: 'I wrote them down',
    restore: 'Restore from recovery phrase',
    phrase: 'Recovery phrase',
    open: 'Open wallet',
    receive: 'Receive',
    back: 'Back',
    send: 'Send',
    payee: 'Address to pay to',
    everything: 'Send everything',
    next: 'Continue',
    pay: 'Send payment',
    settings: 'Settings',
  ),
  'ru': (
    create: 'Создать кошелёк',
    password: 'Пароль',
    repeat: 'Пароль ещё раз',
    written: 'Слова записаны',
    restore: 'Восстановить по фразе',
    phrase: 'Фраза восстановления',
    open: 'Открыть кошелёк',
    receive: 'Получить',
    back: 'Назад',
    send: 'Отправить',
    payee: 'Адрес получателя',
    everything: 'Отправить всё',
    next: 'Продолжить',
    pay: 'Отправить платёж',
    settings: 'Настройки',
  ),
};

void main() {
  setUpAll(loadFonts);

  for (final language in ['en', 'ru']) {
    final label = labels[language]!;

    testWidgets('the way to a new wallet, drawn ($language)', (tester) async {
      await pumpApp(tester, language);
      // The logo is decoded off the test's fake clock.
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 200)),
      );
      await tester.pumpAndSettle();
      await capture(tester, '1-start-$language');

      await press(tester, label.create);
      await type(tester, label.password, testPassword);
      await type(tester, label.repeat, testPassword);
      await capture(tester, '2-create-$language');

      await press(tester, label.create);
      await capture(tester, '3-phrase-$language');

      await press(tester, label.written);
      await capture(tester, '4-check-$language');
    });

    testWidgets('restoring, drawn ($language)', (tester) async {
      await pumpApp(tester, language);
      await press(tester, label.restore);
      await type(tester, label.phrase, testPhrase);
      await capture(tester, '5-restore-$language');
    });

    testWidgets('unlocking, drawn ($language)', (tester) async {
      await pumpApp(
        tester,
        language,
        backend: FakeBackend(hasWallet: true, confirmed: true),
      );
      await capture(tester, '6-unlock-$language');
    });

    testWidgets('settings that were lost, drawn ($language)', (tester) async {
      final backend = FakeBackend(hasWallet: true, confirmed: true)
        ..settingsAre(const AppSettings(lost: true));
      await pumpApp(tester, language, backend: backend);
      await capture(tester, '6-settings-lost-$language');
    });

    testWidgets('home and receive, drawn ($language)', (tester) async {
      final backend = FakeBackend(hasWallet: true, confirmed: true);
      await pumpApp(tester, language, backend: backend);
      await type(tester, label.password, testPassword);
      await press(tester, label.open);
      await capture(tester, '7-home-new-$language');

      backend.report(
        tor: const TorStatus(TorState.ready, 100, null),
        sync: const SyncStatus(
          SyncPhase.running,
          walletHeight: 2250000,
          nodeHeight: 2256644,
        ),
        total: '12.345678901234',
        unlocked: '10.50',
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
      backend.report(
        sync: const SyncStatus(
          SyncPhase.running,
          walletHeight: 2254000,
          nodeHeight: 2256644,
        ),
      );
      await tester.pumpAndSettle();
      await capture(tester, '8-home-$language');

      await press(tester, label.receive);
      await capture(tester, '9-receive-$language');
      await press(tester, label.back);

      await press(tester, label.send);
      await type(tester, label.payee, testAddresses[1]);
      await capture(tester, '10-send-$language');
      await press(tester, label.everything);
      await press(tester, label.next);
      await capture(tester, '11-review-$language');
      backend.sendEndsAs = SendPhase.outcomeUnknown;
      await press(tester, label.pay);
      await capture(tester, '12-unknown-$language');
    });

    testWidgets('settings and the dark theme, drawn ($language)', (
      tester,
    ) async {
      final backend = FakeBackend(hasWallet: true, confirmed: true);
      await pumpApp(tester, language, backend: backend);
      await type(tester, label.password, testPassword);
      await press(tester, label.open);
      backend.report(
        tor: const TorStatus(TorState.ready, 100, null),
        sync: const SyncStatus(
          SyncPhase.done,
          walletHeight: 2256644,
          nodeHeight: 2256644,
        ),
        total: '12.345678901234',
        unlocked: '10.50',
        locked: '1.845678901234',
        history: [
          transfer(direction: Direction.incoming, amount: '12.50'),
          transfer(direction: Direction.outgoing, amount: '0.15'),
        ],
      );
      await tester.pumpAndSettle();
      await press(tester, label.settings);
      await capture(tester, '13-settings-$language');

      await backend.saveSettings(const AppSettings(dark: true));
      await tester.pumpAndSettle();
      await capture(tester, '14-settings-dark-$language');
      await press(tester, label.back);
      await capture(tester, '15-home-dark-$language');
      await press(tester, label.receive);
      await capture(tester, '16-receive-dark-$language');
    });

    testWidgets('home with a journal and the journal, drawn ($language)', (
      tester,
    ) async {
      // A phone's window, taller than the one the other screens are
      // drawn in, so that the five payments and the way on are in it.
      const phone = Size(360, 780);
      int day(int month, int day, int hour) =>
          DateTime(2026, month, day, hour, 42).millisecondsSinceEpoch ~/ 1000;
      final backend = FakeBackend(hasWallet: true, confirmed: true);
      await pumpApp(tester, language, backend: backend, size: phone);
      await type(tester, label.password, testPassword);
      await press(tester, label.open);
      backend.report(
        tor: const TorStatus(TorState.ready, 100, null),
        sync: const SyncStatus(
          SyncPhase.done,
          walletHeight: 3541300,
          nodeHeight: 3541300,
        ),
        total: '3.482915',
        unlocked: '3.382915',
        locked: '0.10',
        history: [
          for (var number = 1; number <= 29; number++)
            transfer(
              direction: number.isOdd ? Direction.incoming : Direction.outgoing,
              amount: '0.${number}5',
              timestamp: day(1 + number ~/ 4, 3 + number % 20, 9),
            ),
          transfer(
            direction: Direction.incoming,
            amount: '2.00',
            timestamp: day(10, 28, 8),
          ),
          transfer(
            direction: Direction.outgoing,
            amount: '0.50',
            failed: true,
            confirmations: 0,
            timestamp: day(10, 30, 19),
          ),
          transfer(
            direction: Direction.outgoing,
            amount: '0.40',
            timestamp: day(11, 3, 11),
          ),
          transfer(
            direction: Direction.incoming,
            amount: '0.75',
            timestamp: day(11, 12, 14),
          ),
          transfer(
            direction: Direction.outgoing,
            amount: '0.031875',
            timestamp: day(11, 19, 21),
          ),
          transfer(
            direction: Direction.incoming,
            amount: '1.204567891234',
            timestamp: day(11, 24, 9),
            txid: '0b5d17e3a9c4682f0d1e7a3b5c9f24680ace13579bdf02468ace13579bdf0a1c',
            addresses: const [3],
          ),
          transfer(
            direction: Direction.outgoing,
            amount: '0.25',
            timestamp: day(11, 27, 18),
            txid: '7c1e90ab44d2e6f103b85a7dc29e1f608d34b7a26e05f9c12ab3d480517ec3f9',
          ),
          transfer(
            direction: Direction.incoming,
            amount: '0.10',
            confirmations: 3,
            timestamp: day(11, 29, 7),
          ),
        ],
      );
      backend.usdRate.value = '420';
      await tester.pumpAndSettle();
      await capture(tester, '20-home-journal-top-$language');
      final all = find.byKey(const Key('all activity'));
      await tester.ensureVisible(all);
      await tester.pumpAndSettle();
      await capture(tester, '21-home-journal-$language');

      await tester.tap(all);
      await tester.pumpAndSettle();
      await capture(tester, '22-journal-$language');

      await backend.saveSettings(const AppSettings(dark: true));
      await tester.pumpAndSettle();
      await capture(tester, '23-journal-dark-$language');
      await backend.saveSettings(const AppSettings());
      await tester.pumpAndSettle();

      // One payment, from its row: one that went out, one that came in.
      await tester.tap(find.text('−0.25'));
      await tester.pumpAndSettle();
      await capture(tester, '24-payment-sent-$language');
      await press(tester, label.back);
      await tester.tap(find.text('+1.20456789'));
      await tester.pumpAndSettle();
      await capture(tester, '25-payment-received-$language');
      expect(tester.takeException(), isNull);
    });

    testWidgets('about and a licence text, drawn ($language)', (tester) async {
      final backend = FakeBackend(hasWallet: true, confirmed: true);
      await pumpApp(tester, language, backend: backend);
      await type(tester, label.password, testPassword);
      await press(tester, label.open);
      await press(tester, label.settings);
      final about = language == 'ru' ? 'О Veil' : 'About Veil';
      await tester.ensureVisible(find.text(about));
      await tester.tap(find.text(about));
      await tester.pumpAndSettle();
      await capture(tester, '17-about-$language');

      // The app's own licence, from the file the app is built with.
      await tester.ensureVisible(find.text('Veil').last);
      await tester.tap(find.text('Veil').last);
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pumpAndSettle();
      await capture(tester, '18-licence-texts-$language');
      await tester.tap(find.text('Veil').last);
      await tester.pumpAndSettle();
      await capture(tester, '19-licence-text-$language');
      expect(tester.takeException(), isNull);
    });
  }
}
