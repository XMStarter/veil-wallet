import 'package:intl/intl.dart';

/// What an amount of XMR is worth in US dollars, for the screens to say
/// beside it. Nothing here fetches anything: the price is a text the
/// backend reports, and where it comes from is not this file's business.
///
/// There is one price, today's, for every payment however old. A price
/// for the day of each payment would have to be asked for by date, which
/// tells whoever answers on which days the user was paid.
///
/// The arithmetic is in whole numbers. An amount has up to twelve decimal
/// places, which a floating-point number does not keep.

/// How many decimal places an amount of XMR has at most.
const _amountPlaces = 12;

/// How many decimal places of a price are read.
const _ratePlaces = 8;

final _rateWritten = RegExp(r'^[0-9]{1,9}(\.[0-9]{1,8})?$');
final _amountWritten = RegExp(r'^[0-9]{1,12}(\.[0-9]{1,12})?$');

/// A decimal number in digits as a whole number of its smallest unit:
/// `"1.5"` with three places is 1500.
BigInt _units(String written, int places) {
  final point = written.indexOf('.');
  final whole = point < 0 ? written : written.substring(0, point);
  final fraction = point < 0 ? '' : written.substring(point + 1);
  return BigInt.parse(whole + fraction.padRight(places, '0'));
}

/// The price of one XMR in US dollars.
class UsdRate {
  const UsdRate._(this._scaled);

  /// The price, in units of a hundred-millionth of a dollar.
  final BigInt _scaled;

  /// Reads a price as it is reported: digits, and at most one point with
  /// digits after it, such as `153.2`. Null for anything else, and for a
  /// price of nothing: no price is shown before a wrong one is. The text
  /// is input from outside and is taken as it stands, with no spaces, no
  /// sign, no comma and no exponent.
  static UsdRate? read(String? text) {
    if (text == null || !_rateWritten.hasMatch(text)) return null;
    final scaled = _units(text, _ratePlaces);
    if (scaled == BigInt.zero) return null;
    return UsdRate._(scaled);
  }

  /// What [amount] of XMR is worth, in cents, rounded to the nearest one
  /// and up from a half. [amount] is written as the core writes amounts:
  /// digits, a point, at most twelve places. Null if it is not.
  BigInt? cents(String amount) {
    if (!_amountWritten.hasMatch(amount)) return null;
    final atomic = _units(amount, _amountPlaces);
    // atomic / 10^12 XMR, times scaled / 10^8 dollars, times 100 cents.
    final above = atomic * _scaled * BigInt.from(100);
    final below = BigInt.from(10).pow(_amountPlaces + _ratePlaces);
    return (above * BigInt.two + below) ~/ (below * BigInt.two);
  }
}

/// [cents] as dollars the way [locale] writes money: `$1,234.56` in
/// English, `1 234,56 $` in Russian. The digits are put together here
/// and not handed to a formatter as a number, which would round them.
String usdWritten(BigInt cents, String locale) {
  final format = NumberFormat.currency(
    locale: locale,
    symbol: r'$',
    decimalDigits: 2,
  );
  final symbols = format.symbols;
  final hundred = BigInt.from(100);
  final dollars = (cents ~/ hundred).toString();
  final rest = (cents % hundred).toString().padLeft(2, '0');
  final grouped = StringBuffer();
  for (var at = 0; at < dollars.length; at++) {
    if (at > 0 && (dollars.length - at) % 3 == 0) {
      grouped.write(symbols.GROUP_SEP);
    }
    grouped.write(dollars[at]);
  }
  // Where the sign stands and what separates it is the locale's: nothing
  // is written the way it writes nothing, with the digits put in.
  final nothing = '0${symbols.DECIMAL_SEP}00';
  return format
      .format(0)
      .replaceFirst(nothing, '$grouped${symbols.DECIMAL_SEP}$rest');
}
