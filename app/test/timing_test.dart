import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/design/bar.dart';
import 'package:orion_dive/design/glyphs.dart';
import 'package:orion_dive/design/press.dart';
import 'package:orion_dive/features/pairing/enter_code.dart';
import 'package:orion_dive/features/pairing/show_code.dart';
import 'package:orion_dive/features/session/controls.dart';
import 'package:orion_dive/features/session/picture.dart';
import 'package:orion_dive/features/session/question.dart';
import 'package:orion_dive/features/session/session_state.dart';
import 'package:orion_dive/features/settings/settings_screen.dart';
import 'package:orion_dive_system/system.dart';

import 'helpers/stage.dart';

const _linux = TargetPlatformVariant({TargetPlatform.linux}), _android = TargetPlatformVariant({TargetPlatform.android});
const _shutdown = Confirm(Question(7, Deed.power, name: 'shutdown', effect: Effect.power, undo: Undo.never));
const _delete = Confirm(Question(8, Deed.run, detail: 'rm -rf ~/Documents', effect: Effect.delete, undo: Undo.never));
const _full = ModeChanged('home', Mode.ask, Mode.full), _closed = LinkChanged('home', LinkState.closed);

/// A picture that leaves no room for signs beside it on a phone on its side.
const _wide = Machine(name: 'Home PC', os: Os.linux, w: 2560, h: 1080);

Finder _sign(Glyph glyph) => find.byWidgetPredicate((w) => w is Sign && w.glyph == glyph);

extension on Show {
  SessionNotifier get notifier => container.read(sessionProvider.notifier);
  SessionState get session => container.read(sessionProvider)!;
  EditableText get field => tester.widget<EditableText>(find.byType(EditableText));
  List<bool> get answers => [for (final a in fake.of<Answer>()) a.yes];
  List<bool> get talks => [for (final t in fake.of<Talk>()) t.down];

  /// The question is here, but no frame has been drawn since.
  void arrives([Confirm question = _shutdown]) => fake
    ..emit(const PhaseChanged(Phase.asking))
    ..emit(question);

  Future<void> ask([Confirm question = _shutdown]) async {
    arrives(question);
    await run(patience + 100);
  }

  Future<void> letters(String text, {bool frames = true}) async {
    for (final c in text.split('')) {
      final key = c == ' ' ? LogicalKeyboardKey.space : LogicalKeyboardKey(c.codeUnitAt(0));
      down(key, character: c);
      up(key);
      if (frames) await run(100);
    }
  }

  Future<void> turn(Size size) async {
    tester.view.physicalSize = size;
    await tester.pump();
  }

  /// The camera of the phone, or another program, opens a link with a code.
  Future<void> link() async {
    await tester.binding.defaultBinaryMessenger.handlePlatformMessage(
      'flutter/navigation',
      const JSONMethodCodec().encodeMethodCall(const MethodCall('pushRouteInformation', {'location': 'orion-dive://pair/K7QF2MXD', 'state': null})),
      (_) {},
    );
    await run(1000);
  }
}

/// Keys, fingers, links and turns of the phone in the frame before, in and after the moment in which something else arrives.
void main() {
  setUpAll(loadFonts);

  group('a question', () {
    testWidgets('is not answered by a finger that was meant for the one in its place before', (tester) async {
      final s = await open(tester);
      await s.ask();
      s.fake.emit(const Settled(7, false));
      s.arrives(_delete);
      await tester.tap(find.text('Shut down'));
      await s.run(700);
      expect((s.answers.length, s.session.question!.id), (0, 8));
    }, variant: _linux);

    testWidgets('about a mode gives nothing to a session that has just ended', (tester) async {
      final s = await open(tester);
      await s.emit(_full);
      await s.run(600);
      s.fake.emit(_closed);
      await tester.tap(find.text('Give access'));
      expect(s.fake.of<SetMode>(), isEmpty);
    }, variant: _linux);

    for (final (name, event) in [('that has just come', null), ('about a mode that has just come', _full)]) {
      testWidgets('$name keeps "Back" from closing the device', (tester) async {
        final s = await open(tester, size: upright);
        event == null ? s.arrives() : s.fake.emit(event);
        await tester.binding.handlePopRoute();
        await s.run(700);
        expect((s.answers.length, s.fake.of<Leave>().length, s.fake.of<Stop>().length), (0, 0, 0));
        expect(s.session.glance, isFalse);
        expect(s.question.hitTestable(), findsOneWidget);
      }, variant: _android);

      testWidgets('$name keeps Escape from closing the device', (tester) async {
        final s = await open(tester);
        event == null ? s.arrives() : s.fake.emit(event);
        await s.key(LogicalKeyboardKey.escape);
        await s.run(700);
        expect((s.answers.length, s.fake.of<Leave>().length, s.fake.of<Stop>().length), (0, 0, 0));
        expect(find.byType(AskedView).hitTestable(), findsOneWidget);
      }, variant: _linux);
    }

    for (final (name, prepare, what) in <(String, Future<void> Function(Show), Finder)>[
      ('the field', (s) async {}, _sign(Glyph.keyboard)),
      ('the own hands', (s) async {}, find.byType(RemoteScreen)),
      ('the menu', (s) async {}, find.text('Home PC')),
      ('the own hands from the menu', (s) => s.menu(), find.text('Use it by hand')),
      ('the settings', (s) => s.menu(), find.text('Settings')),
      ('the earlier requests', (s) => s.menu(), find.text('Earlier requests')),
      (
        'the page of the keys',
        (s) async {
          await s.emit(const Troubled(Fault(Place.model, Trouble.noKey)));
          await s.run(700);
        },
        find.text('Add the key'),
      ),
    ]) {
      for (final drawn in [false, true]) {
        testWidgets('is not covered by $name, for which a finger was ${drawn ? 'down' : 'going up'} when it came', (tester) async {
          final s = await open(tester);
          await prepare(s);
          final finger = await tester.startGesture(tester.getCenter(what.hitTestable()));
          await s.run(48);
          s.arrives();
          if (drawn) await s.run(48);
          await finger.up();
          await s.run(1500);
          expect((s.session.typing, s.session.hands, s.answers.length), (false, false, 0));
          expect(find.byType(AskedView).hitTestable(), findsOneWidget);
          if (name != 'the menu') return;
          await s.key(LogicalKeyboardKey.escape);
          await s.run(600);
          expect((s.answers.single, find.text('Disconnect').evaluate().length), (false, 0));
        }, variant: _linux);
      }
    }

    testWidgets('cannot be answered in the moment in which the page in front of it closes', (tester) async {
      final s = await open(tester, size: upright);
      await s.ask();
      await s.link();
      expect(find.byType(EnterCode), findsOneWidget);
      await tester.binding.handlePopRoute();
      await s.run(400);
      await s.yes('Shut down');
      expect(s.answers, isEmpty);
      await s.run(1400);
      await s.yes('Shut down');
      expect(s.answers, [true]);
    }, variant: _android);

    testWidgets('cannot be answered in the moment in which the program is shown again', (tester) async {
      final s = await open(tester, size: upright);
      await s.ask();
      await s.window(AppLifecycleState.hidden);
      await s.window(AppLifecycleState.resumed);
      await s.yes('Shut down');
      expect(s.answers, isEmpty);
      await s.run(s.patience + 100);
      await s.yes('Shut down');
      expect(s.answers, [true]);
    }, variant: const TargetPlatformVariant({TargetPlatform.android, TargetPlatform.windows}));

    testWidgets('cannot be answered in the moment in which the phone is turned and its answers move', (tester) async {
      final s = await open(tester, size: upright);
      await s.ask();
      await s.turn(side);
      await tester.tap(find.text('Shut down'));
      expect(s.answers, isEmpty);
      await s.run(600);
      await tester.tap(find.text('Shut down'));
      expect(s.answers, [true]);
    }, variant: _android);

    testWidgets('takes no finger that was on its way to "Stop", which stood where the yes is now', (tester) async {
      final s = await open(tester);
      await s.emit(const PhaseChanged(Phase.acting));
      await s.run(600);
      final stop = tester.getCenter(find.byType(StopButton).hitTestable());
      s.arrives();
      await s.run(440);
      await tester.tapAt(stop);
      expect(s.answers, isEmpty);
      await s.run(600);
      await tester.tapAt(stop);
      expect(s.answers, [true]);
    }, variant: _linux);

    testWidgets('gives somebody whose button for talking it has taken the time to see it', (tester) async {
      final s = await open(tester, size: upright);
      final finger = await s.finger(s.talk);
      await s.run(700);
      s.arrives();
      await s.run(300);
      await finger.up();
      // He wants to go on talking and presses once more. Where the key was there is a no now.
      await s.run(500);
      await tester.tap(s.no);
      await s.yes('Shut down');
      expect(s.talks, [true, false]);
      expect(s.answers, isEmpty);
      await s.run(1300);
      await s.yes('Shut down');
      expect(s.answers, [true]);
    }, variant: _android);

    testWidgets('about a mode that was asked for aloud is a surprise in the menu', (tester) async {
      final s = await open(tester);
      await s.menu();
      await s.emit(_full);
      await s.run(700);
      await tester.tap(find.text('Give access'));
      expect(s.fake.of<SetMode>(), isEmpty);
      expect(s.fake.of<Speak>(), hasLength(1));
      await s.run(1300);
      await tester.tap(find.text('Give access'));
      expect(s.fake.of<SetMode>(), hasLength(1));
    }, variant: _linux);

    testWidgets('is not left behind the page from which a code was opened', (tester) async {
      final s = await open(tester);
      await s.emit(const HostChanged(HostState(on: true)));
      await s.menu();
      for (final word in ['Settings', 'This device', 'Show a code']) {
        await tester.tap(find.text(word).hitTestable().first);
        await s.run(900);
      }
      expect(find.byType(ShowCode), findsOneWidget);
      await s.ask();
      // The code runs out, so only the user closes its page.
      expect(find.byType(ShowCode).hitTestable(), findsOneWidget);
      await tester.tap(find.text('Control another computer instead'));
      await s.run(900);
      expect(find.byType(EnterCode).hitTestable(), findsOneWidget);
      await s.key(LogicalKeyboardKey.escape);
      await s.run(900);
      expect(find.byType(SettingsScreen), findsNothing);
      expect(find.byType(AskedView).hitTestable(), findsOneWidget);
      expect(s.answers, isEmpty);
    }, variant: _linux);

    testWidgets('that gets a double tap is answered, and what was allowed is not stopped by the second half of it', (tester) async {
      for (final size in shapes.values) {
        final s = await open(tester, size: size);
        await s.emit(const PhaseChanged(Phase.acting));
        await s.run(600);
        await s.ask();
        // On the phone the finger is at the other end when it has said yes.
        final at = tester.getRect(s.onPhone ? s.slide : find.text('Shut down')), yes = s.onPhone ? at.centerRight.translate(-40, 0) : at.center;
        await s.yes('Shut down');
        if (!s.onPhone) await s.run(200, step: 20);
        await tester.tapAt(yes);
        await s.run(300, step: 20);
        expect((s.answers.single, s.fake.of<Stop>().length), (true, 0), reason: '$size');
        await tester.tap(s.stopKey);
        expect(s.fake.of<Stop>(), hasLength(1), reason: '$size');
        await tester.pumpWidget(const SizedBox());
      }
    }, variant: _android);

    testWidgets('that was answered elsewhere gives the keyboard back', (tester) async {
      final s = await open(tester);
      await s.letters('a');
      await s.ask();
      await s.emit(const Settled(7, true));
      await s.emit(const PhaseChanged(Phase.acting));
      await s.run(400);
      s.fake.sent.clear();
      await s.key(LogicalKeyboardKey.space, character: ' ');
      expect(s.fake.of<Listen>(), hasLength(1));
      await s.letters('b');
      expect((s.field.controller.text, s.field.focusNode.hasFocus), ('ab', true));
    }, variant: _linux);

    testWidgets('comes while a key of the row still waits for the next one', (tester) async {
      final s = await open(tester);
      await tester.tap(find.byType(RemoteScreen));
      await s.run(600);
      await tester.tap(find.text('Ctrl'));
      await tester.pump();
      await s.ask();
      expect(find.byType(AskedView).hitTestable(), findsOneWidget);
    }, variant: _linux);

    testWidgets('is not answered by a "yes" that was written for something else and sent in the same moment', (tester) async {
      for (final send in <Future<void> Function(Show)>[(s) => tester.tap(_sign(Glyph.send)), (s) => tester.testTextInput.receiveAction(TextInputAction.send)]) {
        final s = await open(tester);
        await s.letters('y');
        await tester.enterText(find.byType(EditableText), 'Yes');
        await s.run(100);
        s.arrives();
        // The core would take it for the answer.
        await send(s);
        await s.run(1500);
        expect(s.fake.of<Ask>(), isEmpty);
        await s.key(LogicalKeyboardKey.escape);
        await s.run(300);
        await s.key(LogicalKeyboardKey.enter);
        expect(s.field.controller.text, 'Yes');
        await tester.pumpWidget(const SizedBox());
      }
    }, variant: _linux);

    testWidgets('that takes the own hands away is said aloud, and the microphone is open for the answer', (tester) async {
      final s = await open(tester);
      await s.emit(const ListeningChanged(true, false));
      await tester.tap(find.byType(RemoteScreen));
      await s.run(600);
      s.fake.sent.clear();
      s.arrives();
      // Nothing is said for somebody whose microphone is closed.
      expect(
        [
          for (final c in s.fake.sent)
            if (c is Listen || c is Speak) c.name,
        ],
        ['listen', 'speak'],
      );
      expect(s.fake.of<Listen>().single.on, isTrue);
    }, variant: _linux);

    testWidgets('that came behind a hidden window needs longer to be seen', (tester) async {
      final s = await open(tester, size: upright);
      await s.window(AppLifecycleState.hidden);
      s.arrives();
      await s.window(AppLifecycleState.resumed);
      await s.run(900);
      await s.yes('Shut down');
      expect(s.answers, isEmpty);
      await s.run(1300);
      await s.yes('Shut down');
      expect(s.answers, [true]);
    }, variant: _android);
  });

  group('what is typed', () {
    testWidgets('faster than the field comes is all there', (tester) async {
      final s = await open(tester);
      await s.letters('turn it', frames: false);
      await s.run(300);
      expect((s.field.controller.text, s.field.focusNode.hasFocus), ('turn it', true));
    }, variant: _linux);

    testWidgets('right after a request was sent begins the next one', (tester) async {
      final s = await open(tester);
      await s.letters('a');
      await tester.enterText(find.byType(EditableText), 'Turn it off');
      await tester.testTextInput.receiveAction(TextInputAction.send);
      await s.run(48);
      await s.letters('b');
      await s.run(300);
      expect(s.fake.of<Ask>().single.text, 'Turn it off');
      expect((s.field.controller.text, s.field.focusNode.hasFocus), ('b', true));
    }, variant: _linux);

    testWidgets('while a question comes goes on where the question has interrupted it', (tester) async {
      final s = await open(tester);
      await s.letters('d');
      await tester.enterText(find.byType(EditableText), 'delete m');
      s.arrives();
      await tester.pump();
      await s.letters('y files');
      expect(s.answers, isEmpty);
      await s.run(1300);
      await s.key(LogicalKeyboardKey.escape);
      expect(s.answers, [false]);
      await s.run(400);
      await s.key(LogicalKeyboardKey.enter);
      expect(s.field.controller.text, 'delete my files');
    }, variant: _linux);

    testWidgets('is still there after a touch on the picture, and after the computer was away', (tester) async {
      final s = await open(tester);
      await s.letters('d');
      await tester.enterText(find.byType(EditableText), 'delete my');
      await tester.tap(find.byType(RemoteScreen));
      await s.run(600);
      await tester.tap(find.text('Done'));
      await s.run(600);
      await s.key(LogicalKeyboardKey.enter);
      expect(s.field.controller.text, 'delete my');
      await s.emit(const LinkChanged('home', LinkState.off));
      await s.run(600);
      expect(find.byType(EditableText), findsNothing);
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.run(600);
      await s.key(LogicalKeyboardKey.enter);
      expect(s.field.controller.text, 'delete my');
    }, variant: _linux);

    testWidgets('goes on with the same keyboard when the phone is turned', (tester) async {
      final s = await open(tester, size: upright);
      await tester.tap(s.keyboard);
      await s.run(300);
      expect(tester.testTextInput.hasAnyClients, isTrue);
      for (final size in [side, upright]) {
        await s.turn(size);
        await s.run(300);
        expect((s.session.typing, tester.testTextInput.hasAnyClients), (true, true), reason: '$size');
      }
    }, variant: _android);

    testWidgets('stays when the phone is turned, a link opens a page over it, or the program goes away for a while', (tester) async {
      final s = await open(tester, size: upright);
      await tester.tap(s.keyboard);
      await s.run(300);
      await tester.enterText(find.byType(EditableText), 'delete my');
      for (final size in [side, upright]) {
        await s.turn(size);
        await s.run(300);
        expect((s.field.controller.text, s.field.focusNode.hasFocus), ('delete my', true));
      }
      await s.link();
      await tester.binding.handlePopRoute();
      await s.run(900);
      expect((s.field.controller.text, s.field.focusNode.hasFocus), ('delete my', true));
      await s.window(AppLifecycleState.hidden);
      await s.window(AppLifecycleState.resumed);
      await s.run(300);
      expect(s.field.controller.text, 'delete my');
    }, variant: _android);

    testWidgets('is a request once, however often the arrow is pressed before the next frame', (tester) async {
      final s = await open(tester);
      await s.letters('a');
      await tester.enterText(find.byType(EditableText), 'Turn it off');
      await s.run(100);
      final at = tester.getCenter(_sign(Glyph.send));
      await tester.tapAt(at);
      await tester.tapAt(at);
      expect(s.fake.of<Ask>(), hasLength(1));
    }, variant: _linux);

    testWidgets('to a session that has ended opens nothing', (tester) async {
      final s = await open(tester);
      await s.emit(_closed);
      await s.run(600);
      await s.letters('a');
      await s.key(LogicalKeyboardKey.enter);
      await s.run(300);
      expect((s.session.typing, find.byType(EditableText).evaluate().length), (false, 0));
    }, variant: _linux);
  });

  group('the button for talking', () {
    testWidgets('lets go when the phone is turned, because the other page has a key of its own', (tester) async {
      final s = await open(tester, size: upright, on: _wide);
      s.fake.sent.clear();
      final finger = await s.finger(s.talk);
      await s.run(700);
      expect(s.talks, [true]);
      await s.turn(side);
      await s.run(300);
      expect(s.talks, [true, false]);
      // The finger that goes does nothing more, and whoever still speaks presses again.
      await finger.up();
      await s.run(300);
      expect((s.talks.length, s.fake.of<Listen>().where((l) => l.on).length), (2, 0));
      final again = await s.finger(s.talk);
      await s.run(700);
      await again.up();
      await s.run(300);
      expect(s.talks, [true, false, true, false]);
    }, variant: _android);

    // The wide key of the phone is heard from the first touch. So nothing may begin after the question, and what has begun ends with it.
    for (final (name, comes) in <(String, void Function(Show))>[
      ('behind a question that has come', (s) => s.arrives()),
      ('behind a freer mode that is offered', (s) => s.fake.emit(_full)),
      ('with a computer that has gone', (s) => s.fake.emit(_closed)),
    ]) {
      testWidgets('begins nothing $name while it was pressed', (tester) async {
        for (final before in [0, 100, 400, 496]) {
          final s = await open(tester, size: upright);
          s.fake.sent.clear();
          final finger = await s.finger(s.talk);
          await s.run(before);
          final said = [...s.talks];
          comes(s);
          expect(s.talks, said.isEmpty ? isEmpty : [true, false], reason: '$before');
          await s.run(200);
          await finger.up();
          await s.run(700);
          expect(s.talks, said.isEmpty ? isEmpty : [true, false], reason: '$before');
          expect(s.fake.of<Listen>().where((l) => l.on), isEmpty, reason: '$before');
          await tester.pumpWidget(const SizedBox());
        }
      }, variant: _android);

      testWidgets('begins nothing $name in this moment', (tester) async {
        final s = await open(tester, size: upright), at = tester.getCenter(s.talk);
        s.fake.sent.clear();
        comes(s);
        // No frame has been drawn since.
        final finger = await s.press(at);
        await s.run(400);
        await finger.up();
        await s.run(400);
        expect((s.talks.length, s.answers.length, s.fake.of<Listen>().where((l) => l.on).length), (0, 0, 0));
      }, variant: _android);
    }

    testWidgets('and the space bar are of no use to somebody who may only watch, and no letter begins a request', (tester) async {
      final s = await open(
        tester,
        on: const Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: true),
      );
      s.fake.sent.clear();
      await tester.tap(find.byType(TalkButton), warnIfMissed: false);
      await tester.tap(_sign(Glyph.keyboard), warnIfMissed: false);
      await s.key(LogicalKeyboardKey.space, character: ' ');
      await s.letters('a');
      await s.key(LogicalKeyboardKey.enter);
      await s.run(300);
      expect((s.fake.sent.length, s.session.typing), (0, false));
      expect(says('Say what you need'), findsNothing);
      expect(says('Hold to talk, or type'), findsNothing);
    }, variant: _linux);

    testWidgets('opens no microphone when it is allowed only after the computer has gone', (tester) async {
      final allowed = Completer<bool>();
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(System.channel, (call) async => call.method == 'microphone' ? allowed.future : true);
      final s = await open(tester, size: upright);
      await s.emit(const Troubled(Fault(Place.microphone, Trouble.noPermission)));
      await s.run(600);
      await tester.tap(s.talk);
      await s.run(100);
      await s.emit(_closed);
      s.fake.sent.clear();
      allowed.complete(true);
      await s.run(300);
      expect((s.fake.of<Listen>().where((l) => l.on).length, s.session.listening), (0, false));
    }, variant: _android);
  });

  group('the own hands', () {
    testWidgets('end with the session, and the keyboard belongs to it again', (tester) async {
      final s = await open(tester);
      await tester.tap(find.byType(RemoteScreen));
      await s.run(600);
      await s.emit(_closed);
      await s.run(600);
      expect(s.session.hands, isFalse);
      expect(find.text('Try again').hitTestable(), findsOneWidget);
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.run(300);
      await s.letters('a');
      expect(s.field.controller.text, 'a');
    }, variant: _linux);

    testWidgets('are told when the line is lost', (tester) async {
      for (final size in shapes.values) {
        final s = await open(tester, size: size);
        s.notifier.setHands(true);
        await s.run(600, step: 50);
        await s.emit(const LinkChanged('home', LinkState.lost));
        await s.run(600, step: 50);
        expect(says('Connection lost'), findsOneWidget, reason: '$size');
        await s.emit(const LinkChanged('home', LinkState.direct, 9));
        await s.run(600, step: 50);
        expect(says('Connection lost'), findsNothing, reason: '$size');
        expect(s.session.hands, isTrue);
        await tester.pumpWidget(const SizedBox());
      }
    }, variant: _linux);
  });

  testWidgets('the microphone rests while another page lies over the session, and is open for the question that takes the page away', (tester) async {
    final s = await open(tester, size: upright);
    List<bool> orders() {
      final all = [for (final l in s.fake.of<Listen>()) l.on];
      s.fake.sent.clear();
      return all;
    }

    Future<void> cover(String word) async {
      await s.emit(const ListeningChanged(true, false));
      if (word.isNotEmpty) await s.menu();
      orders();
      word.isEmpty ? await s.link() : await tester.tap(find.text(word));
      await s.run(600);
      expect(orders(), [false], reason: word);
      expect(s.session.listening, isFalse, reason: word);
      await s.emit(const ListeningChanged(false, false));
    }

    for (final word in ['Earlier requests', 'What Orion remembers', '']) {
      await cover(word);
      await tester.binding.handlePopRoute();
      await s.run(600);
      expect(orders(), [true], reason: word);
    }
    await cover('What Orion remembers');
    s.arrives();
    expect(
      [
        for (final c in s.fake.sent)
          if (c is Listen || c is Speak) c.name,
      ],
      ['listen', 'speak'],
    );
    expect(orders(), [true]);
    // It does not take the page of a code away, so nobody sees that it is there.
    await s.run(1500);
    await s.key(LogicalKeyboardKey.escape);
    await s.run(600);
    await cover('');
    s.arrives();
    await s.run(600);
    expect(orders(), isEmpty);
    await tester.binding.handlePopRoute();
    await s.run(600);
    expect(orders(), [true]);
  }, variant: _android);

  testWidgets('a request that is asked once more is asked once, however often the word is pressed before the next frame', (tester) async {
    final s = await open(tester);
    await s.emit(const Troubled(Fault(Place.model, Trouble.brokenOff, 'Tidy up my documents')));
    await s.run(700);
    final at = tester.getCenter(find.text('Try again'));
    await tester.tapAt(at);
    await tester.tapAt(at);
    expect(s.fake.of<Ask>(), hasLength(1));
  }, variant: _linux);

  testWidgets('the key that comes when a session ends does nothing for somebody who is still writing', (tester) async {
    final s = await open(tester, size: upright);
    await tester.tap(s.keyboard);
    await s.run(600);
    await tester.enterText(find.byType(EditableText), 'Tidy up my');
    // It takes the place of the field.
    final at = tester.getCenter(find.byType(EditableText));
    await s.emit(_closed, 200);
    expect(tester.getRect(find.widgetWithText(WideKey, 'Try again')).contains(at), isTrue);
    s.fake.sent.clear();
    for (var i = 0; i < 5; i++) {
      await tester.tapAt(at);
      await s.run(200);
    }
    expect(s.fake.sent, isEmpty);
    await s.run(600);
    await tester.tapAt(at);
    expect(s.fake.sent.map((c) => c.name), ['open']);
  }, variant: _android);

  testWidgets('the word under the line takes no key and no finger that was meant for something else', (tester) async {
    final s = await open(tester);
    await s.emit(const PhaseChanged(Phase.acting));
    await s.run(700);
    // Somebody uses the computer. The user wanted to write.
    await s.emit(const PhaseChanged(Phase.paused), 200);
    await s.key(LogicalKeyboardKey.enter);
    await tester.tap(find.text('Go on'));
    expect(s.fake.of<Resume>(), isEmpty);
    await s.run(500);
    await s.key(LogicalKeyboardKey.enter);
    expect(s.fake.of<Resume>(), hasLength(1));
    await s.emit(const PhaseChanged(Phase.failed));
    await s.emit(const Troubled(Fault(Place.model, Trouble.brokenOff, 'Tidy up my documents')), 200);
    await tester.tap(find.text('Try again'));
    expect(s.fake.of<Ask>(), isEmpty);
    await s.run(500);
    await tester.tap(find.text('Try again'));
    expect(s.fake.of<Ask>(), hasLength(1));
  }, variant: _linux);

  testWidgets('to disconnect is asked about also when the work has begun in this moment', (tester) async {
    final s = await open(tester);
    await s.menu();
    s.fake.emit(const PhaseChanged(Phase.thinking));
    await tester.tap(find.text('Disconnect'));
    await s.run(600);
    expect(s.fake.of<Leave>(), isEmpty);
    expect(says('Orion is still working on Home PC. Stop it and disconnect?'), findsOneWidget);
  }, variant: _linux);
}
