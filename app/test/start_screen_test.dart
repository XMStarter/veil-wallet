import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:veil/app.dart';
import 'package:veil/core/backend.dart';
import 'package:veil/theme/colors.dart';
import 'package:veil/theme/theme.dart';
import 'package:veil/widgets/veil_button.dart';
import 'package:veil/widgets/veil_logo.dart';

import 'support.dart';

void main() {
  setUpAll(loadFonts);

  testWidgets('the start screen offers the two ways to a wallet, in English', (
    tester,
  ) async {
    await pumpApp(tester, 'en');
    expect(find.text('CREATE WALLET'), findsOneWidget);
    expect(find.text('RESTORE FROM RECOVERY PHRASE'), findsOneWidget);
    expect(
      find.text('A Monero wallet. Everything goes through Tor.'),
      findsOneWidget,
    );
    expect(
      find.textContaining('does not work with real funds'),
      findsOneWidget,
    );
    expect(find.bySemanticsLabel('Veil'), findsOneWidget);
  });

  testWidgets('and in Russian', (tester) async {
    await pumpApp(tester, 'ru');
    expect(find.text('СОЗДАТЬ КОШЕЛЁК'), findsOneWidget);
    expect(find.text('ВОССТАНОВИТЬ ПО ФРАЗЕ'), findsOneWidget);
    expect(find.text('Кошелёк Monero. Всё идёт через Tor.'), findsOneWidget);
    expect(
      find.textContaining('не работает с настоящими средствами'),
      findsOneWidget,
    );
  });

  testWidgets('a language the app does not have falls back to English', (
    tester,
  ) async {
    await pumpApp(tester, 'fr');
    expect(find.text('CREATE WALLET'), findsOneWidget);
  });

  for (final language in ['en', 'ru']) {
    testWidgets(
      'buttons are 54 px high, in one column, with one primary ($language)',
      (tester) async {
        await pumpApp(tester, language);
        final buttons = find.byType(VeilButton);
        expect(buttons, findsNWidgets(2));
        for (final button in buttons.evaluate()) {
          final size = tester.getSize(find.byWidget(button.widget));
          expect(size.height, VeilSizes.buttonHeight);
          expect(size.width, windowSize.width - 2 * VeilSizes.screenPadding);
        }
        // One main action per screen.
        expect(find.byType(FilledButton), findsOneWidget);
        expect(find.byType(OutlinedButton), findsOneWidget);
        final context = tester.element(find.byType(FilledButton));
        final style = Theme.of(context).filledButtonTheme.style!;
        expect(style.backgroundColor!.resolve({}), VeilColors.ink);
        final shape = style.shape!.resolve({})! as RoundedRectangleBorder;
        expect(shape.borderRadius, const BorderRadius.all(Radius.circular(2)));
        // Nothing is cut off or spills over in the narrow window.
        expect(tester.takeException(), isNull);
      },
    );
  }

  testWidgets(
    'in a wide desktop window the column stays as narrow as a phone',
    (tester) async {
      await pumpApp(tester, 'en', size: const Size(1600, 900));
      final button = tester.getSize(find.byType(VeilButton).first);
      expect(button.width, VeilSizes.columnWidth - 2 * VeilSizes.screenPadding);
    },
  );

  // The logo is a picture of so many pixels and no more. Spread over more
  // of the screen's pixels than it has, it blurs; so it is never drawn
  // larger than that, whatever the screen.
  for (final (name, physical, ratio) in [
    ('a phone of 1080 pixels across', Size(1080, 2340), 2.625),
    ('a phone of 720 pixels across', Size(720, 1280), 2.0),
    ('a denser phone', Size(1440, 3120), 3.5),
    ('a desktop window', Size(420, 800), 1.0),
  ]) {
    testWidgets('the logo is never stretched: $name', (tester) async {
      tester.view.physicalSize = physical;
      tester.view.devicePixelRatio = ratio;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        VeilApp(
          backend: FakeBackend(network: WalletNetwork.mainnet),
          locale: const Locale('en'),
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);

      // How many of the picture's pixels there are to one of the screen's,
      // as the picture is drawn: its own scale, and whatever the layout
      // made of it after that.
      final image = tester.widget<Image>(find.byType(Image));
      final laidOut = VeilLogo.sizeAt(ratio);
      final drawn = tester.getRect(find.byType(Image));
      final perScreenPixel =
          VeilLogo.picturePixelsPerLogical(ratio) *
          (laidOut.width / drawn.width) /
          ratio;
      expect(image.fit, BoxFit.none);
      expect(perScreenPixel, greaterThanOrEqualTo(1 - 1e-9), reason: name);
      // And it keeps its shape.
      expect(
        drawn.width / drawn.height,
        closeTo(laidOut.width / laidOut.height, 1e-6),
      );
      // The logo's small words are text, at a size that can be read, and
      // nothing lies over anything.
      final words = find.text('PRIVACY CRYPTO WALLET');
      expect(words, findsOneWidget);
      final tagline = find.text(
        'A Monero wallet. Everything goes through Tor.',
      );
      expect(
        tester.getRect(words).top,
        greaterThanOrEqualTo(drawn.bottom - 1e-6),
      );
      expect(
        tester.getRect(tagline).top,
        greaterThanOrEqualTo(tester.getRect(words).bottom),
      );
      expect(
        tester.getRect(find.byType(VeilButton).first).top,
        greaterThanOrEqualTo(tester.getRect(tagline).bottom),
      );
    });
  }

  testWidgets('on a phone of 1080 pixels across the logo is drawn pixel for '
      'pixel, and larger than the whole picture fitted to the column was', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1080, 2340);
    tester.view.devicePixelRatio = 2.625;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      VeilApp(
        backend: FakeBackend(network: WalletNetwork.mainnet),
        locale: const Locale('ru'),
      ),
    );
    await tester.pumpAndSettle();
    final drawn = tester.getSize(find.byType(Image));
    expect(drawn.width * 2.625, closeTo(509, 1e-6));
    expect(drawn.height * 2.625, closeTo(603, 1e-6));
    // Before, the picture of 1280 pixels was fitted to the column: at this
    // size, 953 of the screen's pixels across.
    final column = (1080 / 2.625) - 2 * VeilSizes.screenPadding;
    expect(1.0, greaterThan(column * 2.625 / 1280));
  });

  // The smallest screen an Android phone has, with the largest type its
  // settings offer: the logo is what gives way, and the words and buttons
  // under it stay whole. This is the app that is released, the one for
  // the main network; with the notice an app for stagenet adds there is
  // less room than that, as there was before the logo could give way.
  testWidgets('on a low screen with large type the logo gives way and nothing '
      'is pushed out', (tester) async {
    for (final language in ['en', 'ru']) {
      for (final scale in [1.5, 2.0]) {
        tester.view.physicalSize = const Size(640, 960);
        tester.view.devicePixelRatio = 2;
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        addTearDown(tester.view.reset);
        addTearDown(tester.platformDispatcher.clearAllTestValues);
        await tester.pumpWidget(
          VeilApp(
            backend: FakeBackend(network: WalletNetwork.mainnet),
            locale: Locale(language),
          ),
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: '$language at $scale');
        final logo = tester.getRect(find.byType(Image));
        expect(logo.height, lessThan(VeilLogo.sizeAt(2).height));
        expect(logo.height, greaterThan(0));
        // The line under the logo is whole and above the buttons.
        final tagline = tester.getRect(
          find.text(
            language == 'en'
                ? 'A Monero wallet. Everything goes through Tor.'
                : 'Кошелёк Monero. Всё идёт через Tor.',
          ),
        );
        expect(tagline.top, greaterThanOrEqualTo(logo.bottom));
        expect(
          tester.getRect(find.byType(VeilButton).first).top,
          greaterThanOrEqualTo(tagline.bottom),
        );
      }
    }
  });

  testWidgets('a device that has a wallet asks for its password instead', (
    tester,
  ) async {
    await pumpApp(
      tester,
      'en',
      backend: FakeBackend(hasWallet: true, confirmed: true),
    );
    expect(find.text('CREATE WALLET'), findsNothing);
    expect(find.text('OPEN WALLET'), findsOneWidget);
    expect(find.text('Password'), findsOneWidget);
  });
}
