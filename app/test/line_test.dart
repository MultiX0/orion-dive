import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/live.dart';
import 'package:orion_dive/design/tokens.dart';
import 'package:orion_dive/features/session/line.dart';
import 'package:orion_dive/features/session/session_state.dart';
import 'package:orion_dive/words/direction.dart';

import 'helpers/stage.dart';

const _fits = [(size: 36.0, lines: 1), (size: 31.0, lines: 1), (size: 25.0, lines: 2)];

/// The line alone, on the place that it has on the deck.
class Line {
  Line(this.tester, {this.size = const Size(752, 84), this.fits = _fits, this.speaks = false, this.reading = TextDirection.ltr, this.scale = 1});
  final WidgetTester tester;
  final Size size;
  final List<Fit> fits;
  final bool speaks;
  final TextDirection reading;
  final double scale;
  final spoken = ValueNotifier<Voice>((id: -1, chars: 0, end: true));

  /// The voice has come to a place in the first answer.
  void says(int chars, {bool end = false}) => spoken.value = (id: 1, chars: chars, end: end);

  Future<void> show(LineText? line, {bool over = false}) => tester.pumpWidget(
    MediaQuery(
      data: MediaQueryData(textScaler: CalmScaler(scale)),
      child: Directionality(
        textDirection: reading,
        child: Center(
          child: SizedBox.fromSize(
            size: size,
            child: SpokenLine(line: line, fits: fits, spoken: spoken, speaks: speaks, over: over),
          ),
        ),
      ),
    ),
  );

  Future<void> run(int ms) async {
    for (var t = 0; t < ms; t += 16) {
      await tester.pump(const Duration(milliseconds: 16));
    }
  }

  double get light => tester.state<SpokenLineState>(find.byType(SpokenLine)).light;
  List<(String, Rect)> get places => tester.state<SpokenLineState>(find.byType(SpokenLine)).places;
  List<String> get words => [for (final (w, _) in places) w];
  Rect place(String word) => places.firstWhere((p) => p.$1 == word).$2;

  /// Words of one line stand beside each other, and nothing leaves the place that the line has.
  void check(String why) {
    final all = places;
    for (var i = 0; i < all.length; i++) {
      final (word, r) = all[i];
      expect(r.left, greaterThan(-1), reason: '$why: "$word" begins outside');
      expect(r.right, lessThan(size.width + 1), reason: '$why: "$word" ends outside');
      expect(r.top, inInclusiveRange(0, size.height), reason: '$why: "$word" stands outside');
      for (final (other, o) in all.skip(i + 1)) {
        if ((o.top - r.top).abs() > 2) continue;
        final common = min(o.right, r.right) - max(o.left, r.left);
        expect(common, lessThan(1.5), reason: '$why: "$word" and "$other" lie on each other by $common');
      }
    }
  }
}

LineText user(String text, {int settled = 0, bool ended = false, int key = 1}) => LineText(key: key, who: Speaker.user, text: text, settled: settled, ended: ended);
LineText orion(String text, {bool ended = true, int key = 1, int id = 1}) => LineText(key: key, who: Speaker.orion, text: text, ended: ended, id: id);

const _texts = [
  'Turn off Bluetooth and save it',
  'أطفئ البلوتوث واحفظ التغيير',
  'افتح Firefox على صفحة OpenAI ثم اكتب hello world في الحقل',
  'Open the folder صور العائلة and copy it to disk 2',
  'حرارة المعالج 63.5 درجة، وبقي 412 GB من أصل 1 TB على القرص الأول',
  'يعرض Visual Studio Code الملف main.dart (12 KB) في المجلد C:\\Users\\Public\\Documents',
  'Fish Audio no longer accepts the key',
  'لم يعد \u2068Fish Audio\u2069 يقبل المفتاح',
  'جهاز \u2068The old workstation in the basement\u2069 غير متصل',
  'The device \u2068جهاز العمل القديم\u2069 is not reachable',
  'find ~/Downloads -type f -mtime +90 -delete',
  '3,120 of 4,800',
  'نعم',
  'Yes.',
  '100% من البطارية',
  'فتح \u2068/home/user/ملاحظة لأخي.txt\u2069',
  'Opened \u2068/home/user/ملاحظة لأخي.txt\u2069 in the editor',
  'أضاف Fish Audio, ElevenLabs و(OpenAI) إلى القائمة',
  'cat "/home/user/ملاحظة لأخي.txt"; echo done',
];

void main() {
  setUpAll(loadFonts);

  group('every word has its own place', () {
    for (final reading in TextDirection.values) {
      testWidgets('in an interface that runs ${reading.name}', (tester) async {
        for (final (width, scale) in [(752.0, 1.0), (752.0, 1.3), (372.0, 1.0), (300.0, 1.3)]) {
          final line = Line(
            tester,
            reading: reading,
            scale: scale,
            size: Size(width, width > 500 ? 110 : 330),
            fits: width > 500 ? _fits : const [(size: 33, lines: 3), (size: 28, lines: 5), (size: 23, lines: 7)],
          );
          var key = 0;
          for (final text in _texts) {
            for (final who in [Speaker.user, Speaker.notice, Speaker.deed, Speaker.orion]) {
              await line.show(LineText(key: ++key, who: who, text: text, settled: text.length, id: key));
              await line.run(2600);
              final whole = line.words.join(' ');
              line.check('$who $width x$scale "$text"');
              // A page of an answer can hold a part of it, everything else is there as a whole.
              if (who != Speaker.orion) expect(whole.replaceAll(' ', ''), text.replaceAll(RegExp('[ \u2068\u2069]'), ''), reason: '$who $width x$scale');
            }
          }
        }
        await tester.pumpWidget(const SizedBox());
      });
    }

    testWidgets('and no gap is left where a line ends inside a foreign name', (tester) async {
      final line = Line(tester, size: const Size(372, 330), fits: const [(size: 33, lines: 3), (size: 28, lines: 5)]);
      const texts = [
        'The device \u2068جهاز العمل القديم\u2069 is not reachable',
        'يعرض البرنامج Visual Studio Code الملف في المجلد الأول على القرص',
        'أطفئ البلوتوث واحفظ التغيير ثم أغلق النافذة',
        'Turn off the light in the kitchen and close the door',
      ];
      for (final (i, text) in texts.indexed) {
        await line.show(user(text, settled: text.length, ended: true, key: i));
        await line.run(600);
        final rows = <double, List<Rect>>{};
        for (final (_, r) in line.places) {
          (rows[r.top] ??= []).add(r);
        }
        for (final row in rows.values) {
          row.sort((a, b) => a.left.compareTo(b.left));
          for (var n = 1; n < row.length; n++) {
            expect(row[n].left - row[n - 1].right, inInclusiveRange(4, 12), reason: '"$text" ${row[n]}');
          }
          expect((row.first.left + row.last.right) / 2, closeTo(186, 1.5), reason: '"$text" is not in the middle');
        }
      }
    });

    testWidgets('a path that is longer than the line goes on in the next one', (tester) async {
      final line = Line(tester, size: const Size(300, 330), fits: const [(size: 33, lines: 3), (size: 23, lines: 7)]);
      await line.show(user('/home/user/Pictures/Holidays/2026/Summer/very_long_name_of_a_picture_0001.jpg', ended: true));
      await line.run(400);
      line.check('path');
      expect(line.places.map((p) => p.$2.top).toSet().length, greaterThan(1));
    });

    testWidgets('a name in the other direction lies inside of its path', (tester) async {
      final line = Line(tester);
      for (final (key, text) in ['فتح \u2068/home/ملاحظة لأخي.txt\u2069', 'Opened \u2068/home/ملاحظة لأخي.txt\u2069'].indexed) {
        await line.show(LineText(key: key, who: Speaker.deed, text: text));
        await line.run(400);
        final row = [...line.places]..sort((a, b) => a.$2.left.compareTo(b.$2.left));
        final name = ['/home/', 'لأخي', 'ملاحظة', '.txt'];
        expect(row.map((p) => p.$1), key == 0 ? [...name, 'فتح'] : ['Opened', ...name]);
      }
    });

    testWidgets('the words of one language run in its direction', (tester) async {
      final line = Line(tester);
      await line.show(user('أطفئ البلوتوث الآن', ended: true));
      await line.run(300);
      expect(line.place('أطفئ').left, greaterThan(line.place('البلوتوث').left));
      expect(line.place('البلوتوث').left, greaterThan(line.place('الآن').left));
      await line.show(user('Turn it off', ended: true, key: 2));
      await line.run(300);
      expect(line.place('Turn').left, lessThan(line.place('it').left));
    });
  });

  group('a draft', () {
    testWidgets('that is over does not leave its last word alone', (tester) async {
      final line = Line(tester), text = 'Open my documents folder and tell me how many files are in it.';
      int below() => line.places.where((p) => p.$2.top > line.places.first.$2.top + 2).length;
      await line.show(user(text));
      await line.run(1500);
      expect(below(), 1, reason: 'the test needs a text that leaves one word over: ${line.places}');
      await line.show(user(text, settled: text.length, ended: true));
      await line.run(1500);
      expect(below(), greaterThan(4));
      line.check('at the end');
    });

    testWidgets('keeps the words that are right and changes the others', (tester) async {
      final line = Line(tester);
      await line.show(user('Turn of'));
      await line.run(200);
      expect(line.words, ['Turn', 'of']);
      await line.show(user('Turn off the'));
      await line.run(16);
      expect(line.words, containsAll(<String>['Turn', 'off']));
      await line.run(300);
      expect(line.words, ['Turn', 'off', 'the']);
      await line.show(user('Turn off the light', settled: 18, ended: true));
      await line.run(400);
      expect(line.words, ['Turn', 'off', 'the', 'light']);
      line.check('draft');
    });

    testWidgets('that becomes shorter leaves nothing behind', (tester) async {
      final line = Line(tester);
      await line.show(user('Turn off the light in the kitchen'));
      await line.run(400);
      await line.show(user('Turn it off'));
      await line.run(400);
      expect(line.words, ['Turn', 'it', 'off']);
      await line.show(null);
      await line.run(400);
      expect(line.places, isEmpty);
    });

    testWidgets('of a very long request shows its newest words', (tester) async {
      final line = Line(tester);
      final words = List.generate(120, (i) => 'word$i');
      for (var n = 10; n <= words.length; n += 10) {
        await line.show(user(words.take(n).join(' ')));
        await line.run(100);
      }
      await line.run(300);
      expect(line.words, contains('word119'));
      expect(line.words, isNot(contains('word0')));
      line.check('long');
    });
  });

  group('an answer', () {
    testWidgets('steps back as soon as the user speaks', (tester) async {
      final line = Line(tester), said = orion('You have three files in this folder.');
      await line.show(said);
      await line.run(2500);
      expect(line.light, 1);
      await line.show(said, over: true);
      await line.run(500);
      expect(line.light, closeTo(0.42, 0.02));
      // It was only a noise.
      await line.show(said);
      await line.run(500);
      expect(line.light, 1);
      expect(line.words.length, 7);
      await line.show(said, over: true);
      await line.run(500);
      await line.show(user('And in', key: 2));
      expect(line.light, 1);
    });

    testWidgets('with a voice shows a word when it is spoken, and not before', (tester) async {
      const text = 'The processor is at 63.5 degrees.';
      final line = Line(tester, speaks: true);
      await line.show(orion(text));
      await line.run(300);
      expect(line.places, isEmpty);
      line.says('The processor'.length);
      await line.run(100);
      expect(line.words, ['The', 'processor']);
      line.says(text.length);
      await line.run(400);
      expect(line.words, ['The', 'processor', 'is', 'at', '63.5', 'degrees.']);
    });

    testWidgets('whose voice never comes is read out by itself', (tester) async {
      final line = Line(tester, speaks: true);
      await line.show(orion('Bluetooth is off.'));
      await line.run(2000);
      expect(line.places, isEmpty);
      await line.run(2500);
      expect(line.words, ['Bluetooth', 'is', 'off.']);
    });

    testWidgets('whose voice is cut off goes on without it at once', (tester) async {
      final line = Line(tester, speaks: true);
      await line.show(orion('Bluetooth is off, and the change is saved.'));
      line.says(9);
      await line.run(200);
      expect(line.words, ['Bluetooth']);
      line.says(9, end: true);
      await line.run(1200);
      expect(line.words.last, 'saved.');
    });

    testWidgets('that the voice has already left does not wait for it', (tester) async {
      final line = Line(tester, speaks: true);
      line.spoken.value = (id: 2, chars: 5, end: false);
      await line.show(orion('Bluetooth is off.'));
      await line.run(700);
      expect(line.words, ['Bluetooth', 'is', 'off.']);
    });

    testWidgets('that is too long goes by in pages of whole sentences, and nothing is left out', (tester) async {
      const text =
          'Firefox shows an article about the Orion Nebula. It is about 1,344 light years away and is visible without a telescope. '
          'Behind it a terminal is still copying photos, 3,120 of 4,800 are done. Nothing asks for your attention.';
      final line = Line(tester), seen = <String>[];
      await line.show(orion(text));
      for (var t = 0; t < 26000; t += 100) {
        await line.run(100);
        for (final w in line.words) {
          if (seen.length < text.split(' ').length && text.split(' ')[seen.length] == w) seen.add(w);
        }
        line.check('page');
      }
      expect(seen.join(' '), text);
    });

    testWidgets('that is still being written does not jump when it grows', (tester) async {
      final line = Line(tester, speaks: true);
      await line.show(orion('It is about 3.', ended: false));
      line.says(8);
      await line.run(400);
      final words = line.words;
      // "3." may still become "3.5", so the sentence has not ended yet.
      expect(words, isEmpty);
      await line.show(orion('It is about 3.5 degrees warmer. The', ended: false));
      await line.run(400);
      // The eighth character is in the third word.
      expect(line.words, ['It', 'is', 'about']);
      line.check('grown');
    });
  });

  test('an offset between the two scripts counts signs and not units', () {
    expect(unitsOf('👍 ok', 2), 3);
  });
}
