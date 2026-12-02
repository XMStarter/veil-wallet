// The app as it is built for now: it offers no Tor bridges
// (WalletBackend.bridgesOffered). The core keeps all it knows of them, and
// the screens for them are tested with a backend that offers them
// (bridges_before_test.dart, settings_test.dart).

import 'package:flutter_test/flutter_test.dart';
import 'package:veil/core/backend.dart';

import 'support.dart';

const bridge = '192.0.2.83:80 0BAC39417268B96B9F514EF763FA6FBA1A788956';

void main() {
  setUpAll(loadFonts);

  test('a wallet is opened with the bridges of the settings only where '
      'bridges are offered', () {
    const settings = AppSettings(bridges: [bridge]);
    expect(bridgesToStartWith(settings, offered: false), isEmpty);
    expect(bridgesToStartWith(settings, offered: true), [bridge]);
    expect(
      bridgesToStartWith(settings, offered: true, withoutBridges: true),
      isEmpty,
    );
    expect(bridgesToStartWith(const AppSettings(), offered: true), isEmpty);
  });

  testWidgets('the first screen has no line for bridges', (tester) async {
    await pumpApp(tester, 'en', backend: FakeBackend());
    expect(find.text('CREATE WALLET'), findsOneWidget);
    expect(find.textContaining('bridges'), findsNothing);
    expect(find.textContaining('Bridges'), findsNothing);
  });

  testWidgets('nor the screen that opens a wallet, nor Settings', (
    tester,
  ) async {
    await pumpApp(
      tester,
      'en',
      backend: FakeBackend(hasWallet: true, confirmed: true),
    );
    expect(find.text('Password'), findsOneWidget);
    expect(find.textContaining('bridges'), findsNothing);

    await openWallet(tester, 'en');
    await press(tester, 'Settings');
    expect(find.text('SETTINGS'), findsOneWidget);
    expect(find.text('Tor bridges'), findsNothing);
    expect(find.textContaining('bridges'), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('bridges kept in the settings are not used and stay there', (
    tester,
  ) async {
    final backend = FakeBackend(hasWallet: true, confirmed: true)
      ..bridgesBroken = true;
    await backend.saveSettings(const AppSettings(bridges: [bridge]));
    await pumpApp(tester, 'en', backend: backend);
    expect(find.textContaining('bridges'), findsNothing);

    // Bridges that would keep Tor from starting do not, since Tor starts
    // without them.
    await type(tester, 'Password', testPassword);
    await press(tester, 'Open wallet');
    expect(find.text('WALLET'), findsOneWidget);
    expect(backend.viaBridges, isFalse);
    expect(backend.settings.value.bridges, [bridge]);
  });

  testWidgets('settings that could not be read keep nothing from opening', (
    tester,
  ) async {
    final backend = FakeBackend(hasWallet: true, confirmed: true)
      ..settingsAre(const AppSettings(lost: true));
    await pumpApp(tester, 'en', backend: backend);
    // The screen about lost settings is about lost bridges; with none
    // offered the wallet is asked for at once.
    expect(find.text('SETTINGS LOST'), findsNothing);
    await type(tester, 'Password', testPassword);
    await press(tester, 'Open wallet');
    expect(find.text('WALLET'), findsOneWidget);
  });
}
