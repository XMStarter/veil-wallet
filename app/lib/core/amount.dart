/// How an amount of XMR is written in a list of payments: with eight
/// decimal places at most.
///
/// The core reports every amount exactly, with up to twelve places, and
/// that is what the balance, the review of a payment and every sum of
/// money the app works with go by. A list of payments is read, not
/// confirmed, and by the owner's decision of 29 November 2026 it shows no
/// more than eight places. Nothing here changes an amount: it changes how
/// one is written, in whole numbers, since a floating-point number does
/// not keep twelve places.
library;

/// How many decimal places an amount of XMR has at most.
const _exactPlaces = 12;

/// How many of them a list of payments shows at most.
const _shownPlaces = 8;

/// How many are always written, as the core writes them: `1.00`.
const _leastPlaces = 2;

final _amountWritten = RegExp(r'^[0-9]{1,12}(\.[0-9]{1,12})?$');

/// [exact], an amount as the core writes it, as a list of payments shows
/// it:
///
/// - with eight decimal places at most, rounded to the nearest and up
///   from a half: `1.204567891234` is `1.20456789`, `0.123456785` is
///   `0.12345679`;
/// - with no zeros at its end beyond the two places every amount has:
///   `2.500000004` is `2.50`, not `2.50000000`;
/// - and never as nothing where it is something: an amount that would
///   round to zero is written as it stands, `0.000000000001`.
///
/// What is not written as the core writes amounts is returned as it is:
/// the app does not guess at a number it cannot read.
String xmrShown(String exact) {
  if (!_amountWritten.hasMatch(exact)) return exact;
  final point = exact.indexOf('.');
  final whole = point < 0 ? exact : exact.substring(0, point);
  final fraction = point < 0 ? '' : exact.substring(point + 1);
  final units = BigInt.parse(whole + fraction.padRight(_exactPlaces, '0'));

  // In units of the last place shown, to the nearest and up from a half.
  final step = BigInt.from(10).pow(_exactPlaces - _shownPlaces);
  final shown = (units * BigInt.two + step) ~/ (step * BigInt.two);
  if (shown == BigInt.zero && units != BigInt.zero) return exact;

  final one = BigInt.from(10).pow(_shownPlaces);
  var places = (shown % one).toString().padLeft(_shownPlaces, '0');
  while (places.length > _leastPlaces && places.endsWith('0')) {
    places = places.substring(0, places.length - 1);
  }
  return '${shown ~/ one}.$places';
}

/// Whether [exact], an amount as the core writes it, is no money at all:
/// `0.00`. What cannot be read as an amount is not said to be nothing.
bool isNoAmount(String exact) =>
    _amountWritten.hasMatch(exact) && !exact.contains(RegExp('[1-9]'));
