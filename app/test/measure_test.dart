import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/design/measure.dart';
import 'package:orion_dive/design/tokens.dart';
import 'package:orion_dive/words/direction.dart';

import 'helpers/stage.dart';

void main() {
  setUpAll(loadFonts);

  test('no short word stands alone at the end of a paragraph', () {
    expect(bound('Orion does it while you watch.'), 'Orion does it while you\u00A0watch.');
    expect(bound('For everything\nOpus 5'), 'For\u00A0everything\nOpus\u00A05');
    // A long word fills its line well enough.
    expect(bound('Press the button Kommunikationseinstellungen'), 'Press the button Kommunikationseinstellungen');
    expect(bound('Fish Audio لا يقبل هذا المفتاح.'), 'Fish Audio لا\u00A0يقبل هذا\u00A0المفتاح.');
    expect((bound(''), bound('One')), ('', 'One'));
  });

  test('sentences are told from numbers and abbreviations', () {
    expect(bySentence('There are two files. Do you mean the first one?'), 'There are two files.\nDo you mean the first one?');
    expect(bySentence('يوجد ملفّان باسم واحد. هل تقصد الأول؟'), 'يوجد ملفّان باسم واحد.\nهل تقصد الأول؟');
    expect(bySentence('The disk has approx. 5 gigabytes left'), isNull);
    expect(bySentence('Version 3.5 is there'), isNull);
    // One short word has no line of its own.
    expect(bySentence('No. The other one is newer.'), isNull);
  });

  testWidgets('the lines of a sentence are about equally long, and never more than it needs', (tester) async {
    const texts = [
      'Orion is still working on Home PC. Stop it and disconnect?',
      'There are two files called report. Do you mean the one from Tuesday?',
      'This code is not right. Look again and type it once more.',
      'ما زال Orion يعمل على جهاز البيت. هل توقفه وتقطع الاتصال؟',
      'لا جهاز يعرض هذا الرمز. تأكّد من اتصال الجهازين بالإنترنت.',
      'Whoever has the code can see this screen',
      'No',
    ];
    for (final text in texts) {
      for (final width in [180.0, 260.0, 340.0, 520.0, 900.0]) {
        final direction = directionOf(text)!, style = sans(24);
        Future<List<Rect>> lines(Widget child) async {
          await tester.pumpWidget(
            Directionality(
              textDirection: TextDirection.ltr,
              child: Center(
                child: SizedBox(
                  width: width,
                  child: Center(child: child),
                ),
              ),
            ),
          );
          final p = tester.renderObject<RenderParagraph>(find.byType(RichText));
          expect(p.size.width, lessThanOrEqualTo(width));
          final by = <int, Rect>{};
          for (final b in p.getBoxesForSelection(TextSelection(baseOffset: 0, extentOffset: p.text.toPlainText().length))) {
            final r = b.toRect(), at = (r.center.dy / p.size.height * 40).round();
            by[at] = by[at]?.expandToInclude(r) ?? r;
          }
          return by.values.toList();
        }

        final plain = await lines(Text(text, style: style, textDirection: direction)), even = await lines(Even(text, style: style, direction: direction));
        final reason = '"$text" in $width';
        expect(even.length, plain.length, reason: reason);
        double shortest(List<Rect> l) => l.map((r) => r.width).reduce((a, b) => a < b ? a : b);
        final broken = tester.widget<Text>(find.byType(Text)).data!.contains('\n');
        if (even.length > 1 && !broken) expect(shortest(even), greaterThanOrEqualTo(shortest(plain) - 1), reason: reason);
      }
    }
  });
}
