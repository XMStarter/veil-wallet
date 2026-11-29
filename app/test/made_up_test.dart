// What the app reads from outside, given thousands of made-up inputs: a
// code read with the camera, a phrase typed or pasted, the lines of
// bridges and nodes, the settings file, a price of XMR in dollars, and an
// amount as the core writes it, which a list of payments rounds.

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:veil/core/amount.dart';
import 'package:veil/core/fiat.dart';
import 'package:veil/core/payment.dart';
import 'package:veil/core/phrase.dart';
import 'package:veil/core/settings.dart';

import 'made_up.dart';

const _address =
    '73a4nWuvkYoYoksGurDjKZQcZkmaxLaKbbeiKzHnMmqKivrCzq5Q2JtJG1UZNZFqLPbQ3MiXCk2Q5bdwdUNSr7X9QrPubkn';

final _whitespace = RegExp(r'\s');
final _plainNumber = RegExp(r'^[0-9]+(\.[0-9]+)?$');
final _lettersOnly = RegExp(r'^[\p{L}\p{M}]+$', unicode: true);

void main() {
  test('a made-up code or paste is taken apart and nothing is added', () {
    final samples = [
      _address,
      'monero:$_address',
      'monero:$_address?tx_amount=0.25',
      'MONERO:$_address?recipient_name=A&tx_amount=1&tx_description=tea',
      'monero:$_address?tx_amount=1&tx_amount=2',
      'monero:$_address?tx_amount=1e9',
      'monero:$_address?tx_amount=-1',
      '  ${_address.substring(0, 4)} ${_address.substring(4)}\n',
      'bitcoin:bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh?amount=1',
      'https://example.com/?tx_amount=5',
    ];
    madeUpTexts('payment', samples, (text) {
      final target = readPayment(text);
      expect(target.address.contains(_whitespace), isFalse);
      final link = text.trim().toLowerCase().startsWith('monero:');
      if (!link) {
        // Not a link: the text is the address, and no amount comes with
        // it, whatever it says.
        expect(target.amount, isNull);
        // Taken off the ends first, as the reader does it: the ends lose
        // one character more than the middle does, U+0085.
        expect(target.address, text.trim().replaceAll(RegExp(r'\s+'), ''));
        return;
      }
      // Every character of the address was in the link, in that order,
      // before any question mark.
      final body = text.trim().substring('monero:'.length);
      final mark = body.indexOf('?');
      final named = mark < 0 ? body : body.substring(0, mark);
      expect(target.address, named.replaceAll(RegExp(r'\s+'), ''));
      final amount = target.amount;
      if (amount != null) {
        // A plain number that the link itself names as its amount.
        expect(_plainNumber.hasMatch(amount), isTrue, reason: amount);
        expect(mark, greaterThanOrEqualTo(0));
        expect(
          body.substring(mark + 1).split('&'),
          contains('tx_amount=$amount'),
        );
      }
    });
  });

  test('a made-up phrase is its words in letters, or no words', () {
    final sixteen = [
      for (var i = 0; i < 16; i++) 'word${'abcdefghijklmnop'[i]}',
    ];
    final samples = [
      sixteen.join(' '),
      sixteen.join('  ').toUpperCase(),
      [for (var i = 0; i < 16; i++) '${i + 1}. ${sixteen[i]},'].join('\n'),
      'Ábaco niño café cafe\u0301',
      'alpha.  Beta, gamma',
      'alpha\u00a0beta\u200b gamma',
    ];
    madeUpTexts('phrase', samples, (text) {
      final words = phraseWords(text);
      for (final word in words) {
        expect(_lettersOnly.hasMatch(word), isTrue, reason: jsonEncode(word));
      }
      // Never more words than there were pieces between spaces.
      final pieces = text.split(RegExp(r'\s+')).where((piece) => piece != '');
      expect(words.length, lessThanOrEqualTo(pieces.length));
      // What is handed on reads as the same words again.
      expect(phraseWords(words.join(' ')), words);
    });
  });

  test('made-up lines of bridges and nodes are lines that say something', () {
    final samples = [
      'obfs4 192.0.2.55:38114 316E643333645F6D79216558614D3931657A5F5F cert=YXJl iat-mode=0',
      '# a note\n\n192.0.2.83:80 0BAC39417268B96B9F514EF763FA6FBA1A788956\r\n',
      'a.onion:18081, b.onion:18089\nc.onion:38081',
    ];
    madeUpTexts('lines', samples, (text) {
      final bridges = bridgeLines(text);
      for (final line in bridges) {
        expect(line, isNotEmpty);
        expect(line, line.trim());
        expect(line.startsWith('#'), isFalse);
        expect(line.contains('\n'), isFalse);
      }
      // Nothing that was a line of its own is lost or joined to another.
      expect(
        bridges.length,
        text.split('\n').where((line) {
          final said = line.trim();
          return said.isNotEmpty && !said.startsWith('#');
        }).length,
      );
      // Read again as it is kept, it is the same list.
      expect(bridgeLines(bridges.join('\n')), bridges);

      final nodes = nodeLines(text);
      for (final line in nodes) {
        expect(line, isNotEmpty);
        expect(line, line.trim());
        expect(line.contains('\n') || line.contains(','), isFalse);
      }
      expect(nodeLines(nodes.join('\n')), nodes);
    });
  });

  test('a made-up settings file costs settings and nothing else', () async {
    final written = jsonEncode(
      const AppSettings(
        language: 'ru',
        dark: true,
        autoLockMinutes: 15,
        bridges: ['192.0.2.83:80 0BAC39417268B96B9F514EF763FA6FBA1A788956'],
      ).toJson(),
    );
    final samples = [
      written,
      jsonEncode(const AppSettings().toJson()),
      '{"auto_lock_minutes": 5.0}',
      '{"auto_lock_minutes": 0}',
      '{"auto_lock_minutes": 100000}',
      '{"auto_lock_minutes": "15"}',
      '{"bridges": "obfs4"}',
      '{"bridges": [1, null, "a", ["b"]]}',
      '{"language": "de", "dark": "yes"}',
      '{"prices": true}',
      '{"prices": "true"}',
      '{"prices": 1}',
      '[]',
      'null',
      '',
    ];
    final dir = await Directory.systemTemp.createTemp('veil-made-up');
    addTearDown(() => dir.delete(recursive: true));
    final file = File('${dir.path}/settings.json');

    // Bridges are never quietly none: they are the ones in the file, or
    // the settings say that they could not be read.
    void bridgesAreKnown(Object? json, AppSettings settings) {
      if (settings.lost) {
        expect(settings.bridges, isEmpty);
        return;
      }
      expect(json, isA<Map<String, dynamic>>());
      final written = (json as Map<String, dynamic>)['bridges'];
      expect(settings.bridges, written ?? isEmpty);
    }

    void sane(AppSettings settings) {
      expect(settings.language, anyOf(isNull, 'en', 'ru'));
      // There is no "never", and nothing the user could not have chosen.
      expect(AppSettings.autoLockChoices, contains(settings.autoLockMinutes));
      // What is written from it is read as the same settings.
      final again = AppSettings.fromJson(
        jsonDecode(jsonEncode(settings.toJson())),
      );
      expect(again.toJson(), settings.toJson());
    }

    madeUpTexts('settings', samples, (text) {
      Object? json;
      try {
        json = jsonDecode(text);
      } on FormatException {
        return;
      }
      final settings = AppSettings.fromJson(json);
      sane(settings);
      bridgesAreKnown(json, settings);
      // Prices are asked for only where the file says `true` in so many
      // words: no made-up file switches them on by resembling one.
      expect(
        settings.prices,
        json is Map<String, dynamic> && json['prices'] == true,
      );
    });

    // And through the file itself, text or not.
    var number = 0;
    await madeUpTextsAsync('settings file', samples, (text) async {
      number++;
      final bytes = number.isEven
          ? utf8.encode(text)
          : [for (final unit in text.codeUnits) unit & 0xff];
      await file.writeAsBytes(bytes, flush: true);
      final settings = await AppSettings.load(file.path);
      sane(settings);
      Object? json;
      try {
        json = jsonDecode(utf8.decode(bytes));
      } on FormatException {
        // No text, or no JSON: then nothing in it could be read.
        expect(settings.lost, isTrue);
        return;
      }
      bridgesAreKnown(json, settings);
    }, atMost: 300);

    // No file at all is how every installation begins, and is no loss.
    final none = await AppSettings.load('${dir.path}/never-written.json');
    expect(none.lost, isFalse);
    expect(none.bridges, isEmpty);
  });

  test('settings are replaced whole, never left half written', () async {
    final dir = await Directory.systemTemp.createTemp('veil-settings');
    addTearDown(() => dir.delete(recursive: true));
    final file = '${dir.path}/app/settings.json';
    const first = AppSettings(bridges: ['one bridge'], autoLockMinutes: 15);
    await first.save(file);
    await first.copyWith(dark: true).save(file);
    final kept = await AppSettings.load(file);
    expect(kept.bridges, ['one bridge']);
    expect(kept.dark, isTrue);
    // Nothing else lies next to it afterwards.
    expect(
      [
        for (final entry in Directory('${dir.path}/app').listSync())
          entry.uri.pathSegments.last,
      ],
      ['settings.json'],
    );
  });

  test('a made-up price is a price in plain digits, or no price at all', () {
    const samples = [
      '153.20',
      '153',
      '0.5',
      '98765.4321',
      '0.00000001',
      '999999999.99999999',
      '0',
      '1,5',
      '1e3',
      '-153.20',
      ' 153.20',
      '153.20\n',
    ];
    madeUpTexts('price', samples, (text) {
      final rate = UsdRate.read(text);
      if (rate == null) {
        // Refused: then it is not a plain number above nothing, by a
        // second reading that knows nothing of the first.
        final plainNumber = _plainNumber.hasMatch(text);
        final parts = text.split('.');
        final fits =
            plainNumber &&
            parts[0].length <= 9 &&
            (parts.length == 1 || parts[1].length <= 8);
        final nothing = !text.contains(RegExp('[1-9]'));
        expect(fits && !nothing, isFalse);
        return;
      }
      // Taken: every character of it is a digit or the one point.
      expect(_plainNumber.hasMatch(text), isTrue);
      // One XMR is worth the price, to the cent, by a second reading as
      // a fraction: the digits over a power of ten.
      final digits = text.replaceAll('.', '');
      final point = text.indexOf('.');
      final places = point < 0 ? 0 : text.length - point - 1;
      final above = BigInt.parse(digits) * BigInt.from(100);
      final below = BigInt.from(10).pow(places);
      final cents = (above * BigInt.two + below) ~/ (below * BigInt.two);
      expect(rate.cents('1'), cents);
      // Nothing is worth nothing, and more is never worth less.
      expect(rate.cents('0'), BigInt.zero);
      expect(rate.cents('2')! >= rate.cents('1')!, isTrue);
      // Written out, it is money in both languages and nothing else.
      for (final locale in ['en', 'ru']) {
        final written = usdWritten(cents, locale);
        expect(written.contains(r'$'), isTrue);
        expect(
          RegExp(r'^[0-9$.,   ]+$').hasMatch(written),
          isTrue,
          reason: written,
        );
      }
    });
  });

  test('a made-up amount is worth its cents, or is not shown in dollars', () {
    const samples = [
      '12.50',
      '0.15',
      '1.845678901234',
      '0.000000000001',
      '18400000',
      '0',
      'all',
      '1,250',
      '1e3',
      '-1',
      ' 1',
    ];
    final rate = UsdRate.read('153.20')!;
    madeUpTexts('amount in dollars', samples, (text) {
      final cents = rate.cents(text);
      final parts = text.split('.');
      final amount =
          _plainNumber.hasMatch(text) &&
          parts[0].length <= 12 &&
          (parts.length == 1 || parts[1].length <= 12);
      expect(cents != null, amount);
      if (cents == null) return;
      // The second reading, as a fraction: amount × 153.20 × 100 cents.
      final digits = text.replaceAll('.', '');
      final places = parts.length == 1 ? 0 : parts[1].length;
      final above = BigInt.parse(digits) * BigInt.from(15320);
      final below = BigInt.from(10).pow(places);
      expect(cents, (above * BigInt.two + below) ~/ (below * BigInt.two));
      expect(cents >= BigInt.zero, isTrue);
    });
  });

  test('a made-up amount is written in a list close to what it is', () {
    const samples = [
      '12.50',
      '0.15',
      '1.845678901234',
      '0.123456785',
      '0.999999996',
      '0.000000000001',
      '0.000000004999',
      '0.000000005',
      '18446744.073709551615',
      '0',
      '1',
      'all',
      '1,250',
      '1e3',
      '-1',
      ' 1',
    ];
    final one = BigInt.from(10).pow(12);
    final step = BigInt.from(10000);
    // The second reading of an amount: the whole of it in its smallest
    // unit, from its digits and where its point stands.
    BigInt units(String text) {
      final parts = text.split('.');
      final fraction = parts.length == 1 ? '' : parts[1];
      return BigInt.parse(parts[0]) * one +
          (fraction.isEmpty
              ? BigInt.zero
              : BigInt.parse(fraction) *
                    BigInt.from(10).pow(12 - fraction.length));
    }

    madeUpTexts('amount in a list', samples, (text) {
      final shown = xmrShown(text);
      final parts = text.split('.');
      final amount =
          _plainNumber.hasMatch(text) &&
          parts[0].length <= 12 &&
          (parts.length == 1 || parts[1].length <= 12);
      // What is no amount is not made into one.
      if (!amount) {
        expect(shown, text);
        return;
      }
      final exact = units(text);
      // What is shown is an amount too, and reads back.
      expect(_plainNumber.hasMatch(shown), isTrue, reason: shown);
      final places = shown.split('.')[1];
      final read = units(shown);
      // Something is never shown as nothing, nor nothing as something.
      expect(read == BigInt.zero, exact == BigInt.zero, reason: shown);
      if (places.length > 8) {
        // Only an amount too small for eight places has more, and then
        // it is the amount itself.
        expect(exact * BigInt.two < step, isTrue, reason: shown);
        expect(read, exact);
        return;
      }
      // Never further from the amount than half of the last place shown,
      // and at exactly half, the larger of the two.
      final off = (read - exact).abs();
      expect(off * BigInt.two <= step, isTrue, reason: shown);
      if (off * BigInt.two == step) expect(read > exact, isTrue);
      // Two places at least, and no zero after them for the look of it.
      expect(places.length >= 2, isTrue, reason: shown);
      if (places.length > 2) expect(places.endsWith('0'), isFalse);
      // And no zeros in front that the amount does not have.
      expect(shown.startsWith('0') && !shown.startsWith('0.'), isFalse);
    });
  });
}
