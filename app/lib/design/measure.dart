import 'package:flutter/widgets.dart';

/// How wide one line of a text is.
double widthOf(String text, TextStyle style, [TextScaler scaler = TextScaler.noScaling]) {
  final p = TextPainter(
    text: TextSpan(text: text, style: style),
    textDirection: TextDirection.ltr,
    textScaler: scaler,
    maxLines: 1,
  )..layout();
  final w = p.width;
  p.dispose();
  return w;
}

/// The largest size between `least` and `most` with which a text fits into the width.
double sizeFor(String text, double width, double most, double least, TextStyle Function(double size) style, [TextScaler scaler = TextScaler.noScaling]) {
  final w = widthOf(text, style(most), scaler);
  return w <= width ? most : (most * width / w * 0.985).clamp(least, most);
}

final _not = RegExp(r'(^|\s)(لا|لم|لن) ');

/// Binds the last two words of every paragraph, so that no short word stands alone on a line, and an Arabic "not" with its verb.
/// The length of the text stays as it is.
String bound(String text) => text
    .split('\n')
    .map((p) {
      final t = p.replaceAllMapped(_not, (m) => '${m[1]}${m[2]}\u00A0'), last = t.lastIndexOf(' ');
      // A long word fills its line well enough.
      return last < 0 || t.length - last > 14 ? t : t.replaceRange(last, last + 1, '\u00A0');
    })
    .join('\n');

final _sentence = RegExp(r'(?<=[.!?؟…]["”»)]?) (?=["“«(]?[\p{Lu}\u0600-\u06FF])', unicode: true);

/// A new line for every sentence. The length of the text stays as it is. Null for a text that is one sentence.
String? bySentence(String text) {
  final all = text.split(_sentence);
  return all.length < 2 || all.any((s) => s.length < 10) ? null : all.join('\n');
}

/// A text whose lines are about equally long, for sentences that stand in the middle or are large. It breaks where a sentence ends when that
/// costs no line.
class Even extends StatelessWidget {
  const Even(this.text, {super.key, required this.style, this.align = TextAlign.start, this.lines = 9, this.direction});
  final String text;
  final TextStyle style;
  final TextAlign align;
  final int lines;
  final TextDirection? direction;

  /// The text as it is broken, and the narrowest width with which it needs no more lines than in the whole width.
  (String, double) _even(double most, TextDirection reading, TextScaler scaler) {
    final p = TextPainter(textDirection: reading, textScaler: scaler, textAlign: align);
    int rows(String text, double width) =>
        (p
              ..text = TextSpan(text: text, style: style)
              ..layout(maxWidth: width))
            .computeLineMetrics()
            .length;
    final n = rows(text, most), own = n > 1 ? bySentence(text) : null;
    final shown = own != null && rows(own, most) <= n ? own : text;
    var (low, high) = (most / n * 0.9, most);
    if (n > 1 && n <= lines) {
      for (var i = 0; i < 8; i++) {
        final middle = (low + high) / 2;
        rows(shown, middle) > n ? low = middle : high = middle;
      }
    }
    p.dispose();
    return (shown, high.ceilToDouble());
  }

  @override
  Widget build(BuildContext context) {
    final reading = direction ?? Directionality.of(context), scaler = MediaQuery.textScalerOf(context);
    return LayoutBuilder(
      builder: (context, box) {
        final (shown, width) = _even(box.maxWidth, reading, scaler);
        return ConstrainedBox(
          constraints: BoxConstraints(maxWidth: width),
          child: Text(
            shown,
            style: style,
            textAlign: align,
            textDirection: reading,
            maxLines: lines,
            overflow: TextOverflow.ellipsis,
            textWidthBasis: TextWidthBasis.longestLine,
          ),
        );
      },
    );
  }
}
