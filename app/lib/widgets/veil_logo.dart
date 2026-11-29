import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../theme/colors.dart';
import '../theme/theme.dart';
import '../theme/type.dart';

/// The logo on the first screen: the profile under the veil and the
/// wordmark, from the picture, and under them the logo's line of small
/// words, set as text.
///
/// The picture is 1280 by 859 pixels and most of it is its white ground;
/// the drawing and the wordmark take 450 by 548 of them. Only that part is
/// shown, cut out here and not in the file, so the file stays as it was
/// made. It is drawn as large as its pixels allow and no larger: one pixel
/// of the picture is never spread over more than one pixel of the screen,
/// which is what would blur it. So how large the logo is goes by the
/// screen: on a phone of 1080 pixels across it takes about half the width.
/// A larger logo needs a larger picture.
///
/// The small words under the wordmark are twelve pixels high in the
/// picture, which no screen shows legibly at that size, so they are not
/// taken from it: they are set in the interface typeface, between two
/// thin lines as in the picture, at a size that can be read.
class VeilLogo extends StatelessWidget {
  const VeilLogo({super.key, required this.label});

  /// What a screen reader says for the logo.
  final String label;

  static const _asset = 'assets/brand/veil-logo.jpg';

  /// The picture's size in its own pixels.
  static const _picture = Size(1280, 859);

  /// The part with the drawing and the wordmark, with thirty pixels of
  /// ground around them. It ends above the picture's own small words.
  static const _part = Rect.fromLTRB(386, 92, 895, 695);

  /// The widest the part is ever drawn, in logical pixels, on a screen
  /// with so few pixels to the logical one that it could be drawn wider.
  static const _widest = 300.0;

  /// The logo's own words under the wordmark. They are part of the logo,
  /// in its language, and so are not among the app's translated texts.
  static const _words = 'PRIVACY CRYPTO WALLET';

  /// How many of the picture's pixels go into one logical pixel on a
  /// screen with [devicePixelRatio] physical pixels to the logical one:
  /// never fewer than the screen has, so that nothing is stretched.
  @visibleForTesting
  static double picturePixelsPerLogical(double devicePixelRatio) =>
      math.max(devicePixelRatio, _part.width / _widest);

  /// The size the part with the drawing is laid out at, when nothing
  /// around it makes it smaller.
  @visibleForTesting
  static Size sizeAt(double devicePixelRatio) =>
      _part.size / picturePixelsPerLogical(devicePixelRatio);

  @override
  Widget build(BuildContext context) {
    final palette = VeilPalette.of(context);
    final light = Theme.of(context).brightness == Brightness.light;
    final perLogical = picturePixelsPerLogical(
      MediaQuery.devicePixelRatioOf(context),
    );
    final size = _part.size / perLogical;
    final drawing = SizedBox.fromSize(
      size: size,
      child: Image.asset(
        _asset,
        semanticLabel: label,
        // The picture at `perLogical` of its pixels to a logical one, not
        // fitted to the box: the box shows the part of it that
        // `alignment` names and nothing of the rest.
        scale: perLogical,
        fit: BoxFit.none,
        alignment: Alignment(
          2 * _part.left / (_picture.width - _part.width) - 1,
          2 * _part.top / (_picture.height - _part.height) - 1,
        ),
        // The picture's ground is white and a screen's is not quite: in
        // the light theme the two are made one, so that no edge shows
        // where the picture ends. In the dark theme the picture stays
        // what it is, on a white card with its words (below).
        color: light ? palette.ground : null,
        colorBlendMode: light ? BlendMode.multiply : null,
      ),
    );
    // The words are the logo's, so they go with the picture: in the dark
    // theme they stand on its white card, in the light theme's colours.
    final onGround = light ? palette : VeilPalette.light;
    final line = Container(width: 28, height: 1, color: onGround.fieldBorder);
    final words = ExcludeSemantics(
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          line,
          const SizedBox(width: 12),
          Text(
            _words,
            maxLines: 1,
            softWrap: false,
            style: VeilText.secondary.copyWith(
              fontSize: 12,
              letterSpacing: 3,
              height: 1.2,
              color: onGround.ink,
            ),
          ),
          const SizedBox(width: 12),
          line,
        ],
      ),
    );
    final logo = Column(
      mainAxisSize: MainAxisSize.min,
      children: [drawing, const SizedBox(height: 8), words],
    );
    // Smaller where the screen is too narrow or too low for it, never
    // larger than it is.
    return FittedBox(
      fit: BoxFit.scaleDown,
      child: light
          ? logo
          : DecoratedBox(
              decoration: const BoxDecoration(
                color: VeilColors.field,
                borderRadius: BorderRadius.all(
                  Radius.circular(VeilSizes.cornerRadius),
                ),
              ),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(20, 8, 20, 24),
                child: logo,
              ),
            ),
    );
  }
}
