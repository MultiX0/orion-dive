import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/demo/scripted_core.dart';
import 'package:orion_dive/design/waves.dart';

import 'helpers/stage.dart';

/// How long the interface works for one frame. The numbers are those of a debug build on the machine of the test, several times slower
/// than the program itself, so the limits only catch something that has become heavy.
void main() {
  setUpAll(loadFonts);

  String told(List<int> micros) {
    micros.sort();
    return '${(micros.reduce((a, b) => a + b) / micros.length / 1000).toStringAsFixed(2)} ms on average, '
        '${(micros[micros.length * 95 ~/ 100] / 1000).toStringAsFixed(2)} ms for the slowest twentieth';
  }

  test('the waves', () {
    final sea = Sea(const Tide(awake: true, most: 100)), levels = Levels(), painter = WavesPainter(sea), clock = Stopwatch(), took = <int>[];
    for (final (name, size) in [('800 by 480', deck), ('1440 by 900', desk)]) {
      took.clear();
      for (var i = 0; i < 600; i++) {
        if (i.isEven) levels.set(ScriptedCore.speech(i ~/ 2), 0);
        final recorder = PictureRecorder();
        clock
          ..reset()
          ..start();
        sea.advance(1 / 60, levels, const Tide(awake: true, most: 100));
        painter.paint(Canvas(recorder), size);
        clock.stop();
        recorder.endRecording().dispose();
        if (i >= 120) took.add(clock.elapsedMicroseconds);
      }
      debugPrint('waves at $name: ${told(took)}');
      expect(took[took.length ~/ 2], lessThan(6000));
    }
    sea.dispose();
  });

  testWidgets('a whole frame while somebody talks and Orion works', (tester) async {
    final s = await open(tester, picture: await remote(tester, 'settings')), clock = Stopwatch(), took = <int>[];
    await s.emit(const ListeningChanged(true, true));
    await s.emit(const Heard('Turn off Bluetooth and save it', 30, true));
    await s.emit(const PhaseChanged(Phase.acting));
    await s.emit(const ValueRead(Figure('temperature', 63.5, unit: '°', part: 0.635)));
    for (var i = 0; i < 600; i++) {
      clock
        ..reset()
        ..start();
      if (i.isEven) {
        s.fake
          ..emit(Level(ScriptedCore.speech(i ~/ 2), 0))
          ..emit(PointerMoved(i / 600, 0.5));
      }
      if (i % 60 == 0) s.fake.emit(Mark(MarkKind.target, i / 700, 0.3, w: 0.1, h: 0.05));
      await tester.pump(const Duration(microseconds: 16667));
      clock.stop();
      if (i >= 120) took.add(clock.elapsedMicroseconds);
    }
    debugPrint('a frame of the session at 800 by 480: ${told(took)}');
    expect(took[took.length ~/ 2], lessThan(16000));
  }, variant: const TargetPlatformVariant({TargetPlatform.linux}));
}
