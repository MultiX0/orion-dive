import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/core.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/demo/scenes.dart' as scenes;
import 'package:orion_dive/demo/scripted_core.dart';
import 'package:orion_dive/features/session/session_screen.dart';
import 'package:orion_dive/features/session/session_state.dart';

import 'helpers/stage.dart';

/// Everything that the scripted core can play.
const _all = <String, Scene>{
  'values': scenes.values,
  'bluetooth': scenes.bluetooth,
  'message': scenes.message,
  'reading': scenes.reading,
  'command': scenes.command,
  'paused': scenes.paused,
  'noCredit': scenes.noCredit,
  'keyRefused': scenes.keyRefused,
  'noMicrophone': scenes.noMicrophone,
  'lost': scenes.lost,
  'locked': scenes.locked,
  'asks': scenes.asks,
  'shutdown': scenes.shutdown,
  'tricked': scenes.tricked,
  'freer': scenes.freer,
};

Future<Pixels?> _grey(String _, int n) async => Pixels(n, 2, 2, Uint8List(16));

/// What every core owes the interface.
void _keepsTheRules(List<CoreEvent> events, String where) {
  final said = <int, String>{};
  int? asked;
  var phase = Phase.idle, pictures = 0;
  for (final e in events) {
    switch (e) {
      case Heard(:final text, :final settled, :final last):
        expect(settled, last ? text.runes.length : inInclusiveRange(0, text.runes.length), reason: '$where: $text');
      case Say(:final id, :final text):
        said[id] = (said[id] ?? '') + text;
      case Spoken(:final id, :final chars):
        expect(chars, lessThanOrEqualTo(said[id]!.runes.length), reason: '$where: the voice is ahead of the text');
      case Confirm(:final question):
        expect(asked, isNull, reason: '$where: two questions at once');
        asked = question.id;
      case Settled(:final id):
        expect(id, asked, reason: where);
        asked = null;
      case PhaseChanged(phase: final p):
        phase = p;
      case PictureReady(:final n):
        expect(n, greaterThan(pictures), reason: where);
        pictures = n;
      case Level(:final mic, :final voice):
        expect((mic >= 0 && mic <= 1, voice >= 0 && voice <= 1), (true, true), reason: where);
      default:
    }
  }
  expect(asked, isNull, reason: '$where: a question was left open');
  expect(phase, isIn([Phase.idle, Phase.done, Phase.failed]), reason: where);
}

void main() {
  setUpAll(loadFonts);

  testWidgets('every scene keeps the rules, with a yes and with a no, spoken and typed', (tester) async {
    for (final (language, yes) in [('en', true), ('en', false), ('ar', true), ('ar', false)]) {
      for (final MapEntry(key: name, value: scene) in _all.entries) {
        final core = ScriptedCore(settings: {'language': language}, screens: _grey, plays: false), events = <CoreEvent>[];
        core.events.listen((e) {
          events.add(e);
          if (e case Confirm(:final question)) core.send(Answer(question.id, yes: yes));
          if (e case PhaseChanged(phase: Phase.paused)) core.send(const Resume());
        });
        await tester.pump();
        core.send(const Open('home'));
        await tester.pump(const Duration(seconds: 1));
        await tester.pump(const Duration(seconds: 2));
        if (yes) core.send(const Listen(true));
        var over = false;
        unawaited(core.play(scene, typed: !yes).then((_) => over = true));
        for (var i = 0; i < 1200 && !over; i++) {
          await tester.pump(const Duration(milliseconds: 33));
        }
        expect(over, isTrue, reason: '$name $language does not end');
        _keepsTheRules(events, '$name $language');

        final before = events.length;
        core.close();
        await tester.pump(const Duration(seconds: 3));
        expect(events.length, before, reason: 'a closed core is silent');
      }
    }
  });

  testWidgets('a scene begins with a picture, also when the one before was stopped while there was none', (tester) async {
    final core = ScriptedCore(settings: {'language': 'en'}, screens: _grey, plays: false), all = <Sight>[];
    core.events.listen((e) {
      if (e is SightChanged) all.add(e.why);
    });
    core.send(const Open('home'));
    await tester.pump(const Duration(seconds: 1));
    await tester.pump(const Duration(seconds: 2));
    unawaited(core.play(scenes.locked));
    await tester.pump(const Duration(milliseconds: 100));
    core.send(const Stop());
    await tester.pump(const Duration(seconds: 5));
    expect(all, [Sight.locked]);
    unawaited(core.play(scenes.values));
    await tester.pump();
    expect(all, [Sight.locked, Sight.clear]);
    core.close();
    await tester.pump(const Duration(seconds: 3));
  });

  for (final MapEntry(key: shape, value: size) in shapes.entries) {
    for (final language in ['en', 'ar']) {
      testWidgets('the whole demo on the screen: $shape $language', (tester) async {
        final core = ScriptedCore(settings: {'language': language}, screens: _grey, clock: () => film, plays: false);
        final s = await start(tester, size: size, core: core);
        await s.run(600);
        await tester.tap(find.text(language == 'ar' ? 'جهاز البيت' : 'Home PC'));
        await s.run(3200, step: 40);
        expect(find.byType(SessionScreen), findsOneWidget);
        SessionState session() => s.container.read(sessionProvider)!;

        for (final MapEntry(key: name, value: scene) in _all.entries) {
          var over = false, waited = 0;
          unawaited(core.play(scene).then((_) => over = true));
          for (var i = 0; i < 1500 && !over; i++) {
            await tester.pump(const Duration(milliseconds: 40));
            // Answers after a moment, as a person does.
            waited = session().question != null || session().phase == Phase.paused ? waited + 1 : 0;
            if (waited == 15) {
              final asked = session().question != null;
              await s.key(asked ? LogicalKeyboardKey.keyY : LogicalKeyboardKey.enter, character: asked ? 'y' : null);
            }
          }
          expect(over, isTrue, reason: '$name does not end on the screen');
          await s.run(1200, step: 40);
          expect(session().question, isNull, reason: name);
          expect(session().busy, isFalse, reason: name);
        }
        expect(session().link, LinkState.off);
        core.close();
        await s.run(3000, step: 100);
      }, variant: const TargetPlatformVariant({TargetPlatform.linux}));

      testWidgets('a device that was never used, and one with many long names: $shape $language', (tester) async {
        for (final setup in [Setup.fresh, Setup.crowded]) {
          final core = ScriptedCore(setup: setup, settings: {'language': language}, screens: _grey, clock: () => film, plays: false);
          final s = await start(tester, size: size, core: core);
          await s.run(900, step: 30);
          expect(find.text(language == 'ar' ? 'جهاز البيت' : 'Home PC'), setup == Setup.fresh ? findsNothing : findsOneWidget);
          core.close();
          await tester.pumpWidget(const SizedBox());
        }
      }, variant: const TargetPlatformVariant({TargetPlatform.linux}));
    }
  }
}
