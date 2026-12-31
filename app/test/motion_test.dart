@Tags(['screens'])
library;

import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/demo/scripted_core.dart';
import 'package:orion_dive/features/session/figures.dart';
import 'package:orion_dive/features/session/line.dart';
import 'package:orion_dive/features/session/marks.dart';
import 'package:orion_dive/features/session/picture.dart';
import 'package:orion_dive/features/session/question.dart';

import 'helpers/stage.dart';

const _linux = TargetPlatformVariant({TargetPlatform.linux});

/// Lets the program run at 60 frames a second and keeps some of them for a strip in build/screens/motion.
class Film {
  Film(this.s, this.name, {required this.crop, this.columns = 1});
  final Show s;
  final String name;
  final Rect crop;
  final int columns;
  final _kept = <ui.Image>[];
  int frame = 0;

  /// [each] is called before every frame, [see] after it. Every [keep]th frame is kept.
  Future<void> roll(int frames, {int keep = 0, void Function(int f)? each, void Function(int f)? see}) async {
    for (var i = 0; i < frames; i++, frame++) {
      each?.call(i);
      await s.tester.pump(const Duration(microseconds: 16667));
      see?.call(i);
      if (keep > 0 && i % keep == 0) _kept.add(await capture(s.tester));
    }
  }

  Future<void> develop() async {
    const gap = 6.0;
    final rows = (_kept.length / columns).ceil(), w = crop.width + gap, h = crop.height + gap;
    final recorder = ui.PictureRecorder(), canvas = Canvas(recorder)..drawColor(const Color(0xFF3A3D45), BlendMode.src);
    for (final (i, image) in _kept.indexed) {
      canvas.drawImageRect(image, crop, Offset(gap + i % columns * w, gap + i ~/ columns * h) & crop.size, Paint()..filterQuality = FilterQuality.medium);
    }
    final all = recorder.endRecording();
    final image = await s.tester.runAsync(() => all.toImage((columns * w + gap).ceil(), (rows * h + gap).ceil()));
    await save(s.tester, 'motion/$name', image: image);
    for (final i in _kept) {
      i.dispose();
    }
  }
}

/// The largest step between two frames, and the largest change of that step.
({double step, double jerk}) _steps(List<Offset> way) {
  var step = 0.0, jerk = 0.0;
  for (var i = 1; i < way.length; i++) {
    final d = way[i] - way[i - 1];
    step = max(step, d.distance);
    if (i > 1) jerk = max(jerk, (d - (way[i - 1] - way[i - 2])).distance);
  }
  return (step: step, jerk: jerk);
}

void main() {
  setUpAll(loadFonts);
  final numbers = <String>[];
  tearDownAll(() => debugPrint(numbers.join('\n')));

  testWidgets('words appear one after the other, and the ones that stand do not move', (tester) async {
    final s = await open(tester, picture: await remote(tester, 'settings'));
    final film = Film(s, 'words', crop: const Rect.fromLTWH(24, 326, 752, 74), columns: 2);
    await s.emit(const ListeningChanged(true, true));
    final seen = <String, List<Offset>>{};
    void look(int _) {
      for (final (word, r) in tester.state<SpokenLineState>(find.byType(SpokenLine)).placesNow) {
        (seen[word] ??= []).add(r.topLeft);
      }
    }

    // As a recognizer sends them: every 200 ms or so, and it changes its mind once.
    const drafts = ['How', 'How hot', 'How hot is a', 'How hot is the computer', 'How hot is the computer today'];
    for (final (i, d) in drafts.indexed) {
      s.fake.emit(Heard(d, i == 4 ? d.length : max(0, d.length - 9), i == 4));
      await film.roll(14, keep: 7, see: look);
    }
    await film.roll(20, keep: 10, see: look);
    for (final MapEntry(key: word, value: way) in seen.entries) {
      final (:step, :jerk) = _steps(way);
      numbers.add('user "$word": largest step ${step.toStringAsFixed(1)} px a frame, jerk ${jerk.toStringAsFixed(1)}');
      expect(step, lessThan(14), reason: word);
      expect(jerk, lessThan(6), reason: word);
    }

    seen.clear();
    const answer = 'The processor is at 63.5 degrees.';
    await s.emit(const Say(1, answer, true));
    await film.roll(12, keep: 12);
    await film.roll(110, keep: 11, each: (f) => f.isEven ? s.fake.emit(Spoken(1, min(answer.length, f ~/ 3))) : null, see: (f) => f < 2 ? null : look(f));
    for (final MapEntry(key: word, value: way) in seen.entries) {
      expect(_steps(way).step, 0, reason: 'a word of an answer has its place from the beginning: $word');
    }
    await film.develop();
  }, variant: _linux);

  testWidgets('the second pointer travels to its target and presses it', (tester) async {
    final s = await open(tester, picture: await remote(tester, 'settings'));
    final film = Film(s, 'target', crop: const Rect.fromLTWH(180, 146, 170, 100), columns: 6);
    await s.emit(const PhaseChanged(Phase.acting));
    s.fake.emit(const PointerMoved(0.45, 0.62));
    await film.roll(10);
    final way = <Offset>[], place = tester.getSize(find.byType(RemoteScreen));
    void look(int _) {
      final p = tester.state<MarksLayerState>(find.byType(MarksLayer)).pointer;
      if (p != null) way.add(Offset(p.dx * place.width, p.dy * place.height));
    }

    s.fake.emit(const Mark(MarkKind.target, 0.641, 0.375, w: 0.0405, h: 0.0345, text: 'Bluetooth'));
    await film.roll(32, keep: 3, see: look);
    s.fake.emit(const Mark(MarkKind.press, 0.641, 0.375, w: 0.0405, h: 0.0345, text: 'Bluetooth'));
    await film.roll(24, keep: 3, see: look);
    // The next one before the first has rested.
    s.fake.emit(const Mark(MarkKind.target, 0.6305, 0.541, w: 0.053, h: 0.041, text: 'Save'));
    await film.roll(12, keep: 3, see: look);
    s.fake.emit(const Mark(MarkKind.press, 0.6305, 0.541, w: 0.053, h: 0.041, text: 'Save'));
    await film.roll(30, keep: 3, see: look);
    final (:step, :jerk) = _steps(way);
    numbers.add('pointer: largest step ${step.toStringAsFixed(1)} px a frame, jerk ${jerk.toStringAsFixed(1)}, over ${way.length} frames');
    expect(way.last, offsetMoreOrLessEquals(Offset((0.6305 + 0.0265) * place.width, (0.541 + 0.0205) * place.height), epsilon: 0.5));
    expect(step, lessThan(16));
    expect(jerk, lessThan(6));
    await film.develop();
  }, variant: _linux);

  testWidgets('values make room for themselves and count up without going back', (tester) async {
    final s = await open(tester, picture: await remote(tester, 'settings'));
    final film = Film(s, 'values', crop: const Rect.fromLTWH(440, 50, 360, 290), columns: 4);
    await s.emit(const PhaseChanged(Phase.thinking));
    await film.roll(30);
    final name = <Offset>[], shown = <double>[];
    void look(int _) {
      name.add(tester.getTopLeft(find.text('Home PC')));
      for (final p in tester.widgetList<CustomPaint>(find.descendant(of: find.byType(Figures), matching: find.byType(CustomPaint)))) {
        final painter = p.painter;
        if (painter.runtimeType.toString() == '_Numeral') {
          shown.add(double.parse((painter as dynamic).shown as String));
          break;
        }
      }
    }

    s.fake.emit(const ValueRead(Figure('temperature', 63.5, unit: '°', part: 0.635)));
    await film.roll(18, keep: 5, see: look);
    s.fake.emit(const ValueRead(Figure('free space', 412, unit: 'GB', part: 0.41)));
    await film.roll(80, keep: 7, see: look);
    final (:step, :jerk) = _steps(name);
    numbers.add(
      'name that makes room: ${(name.last - name.first).distance.toStringAsFixed(0)} px, largest step ${step.toStringAsFixed(1)}, jerk ${jerk.toStringAsFixed(1)}',
    );
    expect(step, lessThan(14));
    expect(jerk, lessThan(4));
    expect(shown.last, 63.5);
    for (var i = 1; i < shown.length; i++) {
      expect(shown[i], greaterThanOrEqualTo(shown[i - 1]));
    }
    await film.develop();
  }, variant: _linux);

  testWidgets('a question comes in from below, and goes', (tester) async {
    final s = await open(tester, picture: await remote(tester, 'settings'));
    final film = Film(s, 'question', crop: const Rect.fromLTWH(0, 300, 800, 180), columns: 2);
    await s.emit(const Heard('Shut the computer down', 22, true));
    await s.emit(const PhaseChanged(Phase.thinking));
    await film.roll(40);
    final way = <Offset>[];
    s.fake.emit(const PhaseChanged(Phase.asking));
    s.fake.emit(const Confirm(Question(1, Deed.power, name: 'shutdown')));
    await film.roll(36, keep: 4, see: (_) => way.add(tester.getTopLeft(find.byType(AskedView))));
    final (:step, :jerk) = _steps(way);
    numbers.add('question: ${(way.last - way.first).distance.toStringAsFixed(0)} px, largest step ${step.toStringAsFixed(1)}, jerk ${jerk.toStringAsFixed(1)}');
    expect(way.first.dy, greaterThan(way.last.dy));
    expect(step, lessThan(9));
    for (var i = 1; i < way.length; i++) {
      expect(way[i].dy, lessThanOrEqualTo(way[i - 1].dy + 0.01));
    }
    s.fake.emit(const Settled(1, false));
    s.fake.emit(const PhaseChanged(Phase.thinking));
    await film.roll(28, keep: 4);
    await film.develop();
  }, variant: _linux);

  testWidgets('the waves follow a real voice and never tear', (tester) async {
    final s = await open(tester, picture: await remote(tester, 'settings'));
    final film = Film(s, 'waves', crop: const Rect.fromLTWH(0, 330, 800, 150), columns: 2);
    await s.emit(const ListeningChanged(true, true));
    await film.roll(30);
    var highest = 0.0, sum = 0.0, n = 0, worst = 0.0;
    List<double>? before;
    Future<void> measure() async {
      final image = await capture(tester), bytes = (await tester.runAsync(() => image.toByteData()))!;
      final crest = _crest(bytes, image.width, image.height);
      image.dispose();
      for (final (i, y) in crest.indexed) {
        highest = max(highest, 480 - y);
        sum += 480 - y;
        n++;
        if (before != null) worst = max(worst, (y - before![i]).abs());
      }
      before = crest;
    }

    // The user speaks for two seconds, then Orion.
    for (final user in [true, false]) {
      for (var f = 0; f < 120; f++) {
        await film.roll(
          1,
          keep: f % 20 == 10 ? 1 : 0,
          each: (_) => f.isEven ? s.fake.emit(user ? Level(ScriptedCore.speech(f ~/ 2), 0) : Level(0, ScriptedCore.speech(80 + f ~/ 2))) : null,
        );
        if (f < 60) await measure();
      }
      before = null;
    }
    numbers.add(
      'waves with a real voice: ${(sum / n).toStringAsFixed(0)} px high on average, ${highest.toStringAsFixed(0)} at most, a crest moves ${worst.toStringAsFixed(1)} px a frame at most',
    );
    expect(highest, lessThan(140), reason: 'they stay under the line');
    expect(highest, greaterThan(60), reason: 'a voice is to be seen');
    expect(worst, lessThan(20));
    await film.develop();
  }, variant: _linux);
}

/// The highest water in some columns beside the line and under the picture. The ground is nearly black, the water is not.
List<double> _crest(ByteData rgba, int width, int height) => [
  for (var x = 640; x < width - 10; x += 10)
    () {
      for (var y = height - 136; y < height; y++) {
        final i = (y * width + x) * 4;
        if (rgba.getUint8(i + 2) > 58) return y.toDouble();
      }
      return height.toDouble();
    }(),
];
