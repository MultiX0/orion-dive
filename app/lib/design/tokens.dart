import 'package:flutter/widgets.dart';

import '../words/direction.dart';

/// The colours of docs/DESIGN.md.
abstract final class Tone {
  static const ground = Color(0xFF09090B);
  static const text = Color(0xFFF4F4F5);
  static const second = Color(0xFFA3A3AD);

  /// Quiet signs that stand over the waves, where `second` would be too close to the light of a crest.
  static const afloat = Color(0xFFD4D4DA);
  static const accent = Color(0xFFA8CCD8);
  static const good = Color(0xFF9DD6B0);
  static const off = Color(0xFF71717A);
  static const line = Color(0x2EA8CCD8);
  static const frame = Color(0x42A0D2E6);

  /// What lies on the ground is glass: a group of rows, the user's words, something to press.
  static const low = Color(0x13BED8E8);
  static const mid = Color(0x1FBED8E8);
  static const high = Color(0x2EBED8E8);

  /// The line between two rows, and the light on the upper edge of the glass.
  static const parting = Color(0x1CBED8E8);
  static const edge = Color(0x16DEF0FA);

  /// What lies over everything else and hides it.
  static const sheet = Color(0xFF15181B);
  static const bar = Color(0xFF1B1F23);

  static const third = Color(0xFF9696A1);

  /// The user's words on the glass.
  static const mine = Color(0xFFCBE3EB);

  /// What cannot be undone.
  static const warm = Color(0xFFF0A184);

  /// Letters and signs on a light key.
  static const ink = Color(0xFF0C1A21);
}

abstract final class Motion {
  /// Things that come in.
  static const enter = Cubic(0.16, 1, 0.3, 1);

  /// Things that go from one place to another.
  static const move = Cubic(0.65, 0, 0.35, 1);

  static const quick = Duration(milliseconds: 180);
  static const short = Duration(milliseconds: 280);
  static const long = Duration(milliseconds: 460);
}

/// Interface text. Arabic letters come from the second family, so one style serves both scripts.
TextStyle sans(double size, {FontWeight weight = FontWeight.w500, Color color = Tone.text, double height = 1.4}) => TextStyle(
  fontFamily: 'Orion Sans',
  fontFamilyFallback: const ['Plex Arabic'],
  fontSize: size,
  fontWeight: weight,
  color: color,
  height: height,
  letterSpacing: 0,
  leadingDistribution: TextLeadingDistribution.even,
);

/// Large text. Latin letters stand closer together when they are large, Arabic ones are joined and must not move.
TextStyle large(double size, String text, {FontWeight weight = FontWeight.w600, Color color = Tone.text, double height = 1.3}) =>
    sans(size, weight: weight, color: color, height: height).copyWith(letterSpacing: hasArabic(text) ? 0 : -size * 0.018);

/// The words of the phone. The larger they are, the closer the letters stand together.
TextStyle type(double size, String text, {FontWeight weight = FontWeight.w500, Color color = Tone.text, double height = 1.41}) =>
    sans(size, weight: weight, color: color, height: height).copyWith(letterSpacing: hasArabic(text) ? 0 : -size * (0.011 + (size - 17).clamp(0, 20) * 0.0011));

/// A few words under a row or a name, with a little more air between the letters than their size would ask for.
TextStyle small(double k, String text, {Color color = Tone.second}) =>
    type(14 * k, text, color: color, height: 19 / 14).copyWith(letterSpacing: hasArabic(text) ? 0 : -0.056 * k);

/// Titles and numerals.
TextStyle display(double size, {Color color = Tone.text, double height = 1.2}) => TextStyle(
  fontFamily: 'Orion Display',
  fontFamilyFallback: const ['Plex Arabic'],
  fontSize: size,
  color: color,
  height: height,
  letterSpacing: 0,
  leadingDistribution: TextLeadingDistribution.even,
  fontFeatures: const [FontFeature.liningFigures()],
);

TextStyle mono(double size, {Color color = Tone.text, double height = 1.45}) => TextStyle(
  fontFamily: 'Orion Mono',
  fontFamilyFallback: const ['Plex Arabic'],
  fontSize: size,
  color: color,
  height: height,
  letterSpacing: 0,
  leadingDistribution: TextLeadingDistribution.even,
);

/// Follows the size that the user set for text, up to 1.3. What is large already grows less, so that it still fits.
class CalmScaler extends TextScaler {
  const CalmScaler(this.factor);
  factory CalmScaler.of(TextScaler system) => CalmScaler((system.scale(16) / 16).clamp(0.85, 1.3).toDouble());
  final double factor;

  @override
  double scale(double fontSize) => fontSize * (1 + (factor - 1) * (1 - 0.7 * ((fontSize - 20) / 20).clamp(0, 1)));

  @override
  double get textScaleFactor => factor;

  @override
  bool operator ==(Object other) => other is CalmScaler && other.factor == factor;
  @override
  int get hashCode => factor.hashCode;
}

/// Whether things should stay where they are and only fade.
class Calm extends InheritedWidget {
  const Calm({super.key, required this.on, required super.child});
  final bool on;
  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Calm>()?.on ?? false;
  @override
  bool updateShouldNotify(Calm old) => old.on != on;
}
