import 'package:flutter/widgets.dart';

bool _rtl(int c) => c >= 0x590 && c <= 0x8FF || c >= 0xFB1D && c <= 0xFDFF || c >= 0xFE70 && c <= 0xFEFF;
bool _ltr(int c) => c >= 0x41 && c <= 0x5A || c >= 0x61 && c <= 0x7A || c >= 0xC0 && c <= 0x24F || c >= 0x370 && c <= 0x52F || c >= 0x3040 && c <= 0xD7FF;

bool hasArabic(String text) => text.codeUnits.any(_rtl);

/// A word of the language itself: neither a name nor a path, a unit or a command.
final _plain = RegExp(r'''^["'(«“]*[^\sA-Z0-9\\/_.:@~#$%&*+=<>|-]+[.,;:!?)"'»”…]*$''');
final _word = RegExp(r'\S+'), _apart = RegExp('[\u2066-\u2068][^\u2069]*\u2069');

/// The direction of a sentence, decided by its words. Names, paths and units say little about its language, the first plain word says more:
/// an Arabic sentence full of Latin names still runs from the right. Null without letters.
TextDirection? directionOf(String text) => _byWords(text.replaceAll(_apart, ' ')) ?? _byWords(text);

TextDirection? _byWords(String text) {
  double right = 0, left = 0;
  for (final m in _word.allMatches(text)) {
    final word = m[0]!;
    if (word.codeUnits.any(_rtl)) {
      right += right + left == 0 ? 2 : 1;
    } else if (word.codeUnits.any(_ltr)) {
      left += !_plain.hasMatch(word)
          ? 0.4
          : right == 0 && left < 1
          ? 2
          : 1;
    }
  }
  if (right + left == 0) return null;
  return right * 1.3 >= left ? TextDirection.rtl : TextDirection.ltr;
}

/// A short name or amount stays on one line.
String whole(String name) => name.length > 24 ? name : name.replaceAll(' ', '\u00A0');

/// Keeps a foreign piece (a name, a path, an amount) together inside a sentence of the other direction.
String apart(String text) => '\u2068${whole(text)}\u2069';

/// The invisible signs of `apart`. A layout needs them, a single word or a voice does not.
final isolates = RegExp('[\u2066-\u2069]');

/// How many UTF-16 units the first `points` code points of `text` take. Positions on the wire count code points.
int unitsOf(String text, int points) {
  if (points <= 0) return 0;
  var left = points;
  for (var i = 0; i < text.length; i++) {
    final c = text.codeUnitAt(i);
    if (c >= 0xD800 && c <= 0xDBFF && i + 1 < text.length) i++;
    if (--left == 0) return i + 1;
  }
  return text.length;
}
