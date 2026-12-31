import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/features/hands/keys.dart';
import 'package:orion_dive/features/hands/touchpad.dart';
import 'package:orion_dive/features/session/lens.dart';
import 'package:orion_dive/features/session/picture.dart';
import 'package:orion_dive/features/session/session_state.dart';

import 'helpers/stage.dart';

const _android = TargetPlatformVariant({TargetPlatform.android}), _linux = TargetPlatformVariant({TargetPlatform.linux});

/// The other screen is 1280x800 and fills a box of 640x400, so that one point is two pixels.
class _Pad {
  _Pad() {
    lens.place(box, 1.6);
    pad.remoteWidth = 1280;
  }
  static const box = Size(640, 400);
  final lens = Lens();
  final sent = <Json>[];
  late final pad = Touchpad(lens: lens, send: (h) => sent.add(h.fields));
  Duration _time = Duration.zero;

  Duration later([int ms = 16]) => _time += Duration(milliseconds: ms);
  void down(int finger, double x, double y) => pad.down(PointerDownEvent(pointer: finger, position: Offset(x, y), timeStamp: later()));
  void move(int finger, double x, double y) => pad.move(PointerMoveEvent(pointer: finger, position: Offset(x, y), timeStamp: later()));
  void up(int finger, double x, double y) => pad.up(PointerUpEvent(pointer: finger, position: Offset(x, y), timeStamp: later()));
  void frame() => pad.tick(1 / 60, box);
  List<String> get kinds => [for (final s in sent) '${s['kind']}${s['button'] == null || s['button'] == 'left' ? '' : ' ${s['button']}'}'];
}

void main() {
  setUpAll(loadFonts);

  group('one finger', () {
    testWidgets('a short touch is a click where the finger was', (tester) async {
      final t = _Pad()
        ..down(1, 320, 100)
        ..move(1, 323, 102)
        ..up(1, 323, 102);
      expect(t.sent, [
        {'kind': 'down', 'x': 0.5, 'y': 0.25, 'button': 'left'},
        {'kind': 'up', 'x': 0.5, 'y': 0.25, 'button': 'left'},
      ]);
    });

    testWidgets('two quick touches hit the same pixel, so that they are a double click', (tester) async {
      final t = _Pad()
        ..down(1, 320, 100)
        ..up(1, 320, 100)
        ..down(2, 331, 109)
        ..up(2, 331, 109);
      expect(t.sent.map((s) => (s['x'], s['y'])).toSet(), {(0.5, 0.25)});
      expect(t.kinds, ['down', 'up', 'down', 'up']);
      // Much later it is a new click in a new place.
      t.later(900);
      t
        ..down(3, 331, 109)
        ..up(3, 331, 109);
      expect(t.sent.last['x'], isNot(0.5));
    });

    testWidgets('a moving finger moves the pointer, at most once per frame, and presses nothing', (tester) async {
      final t = _Pad()..down(1, 100, 100);
      for (var i = 0; i < 40; i++) {
        t.move(1, 100 + i * 4, 100);
        if (i % 4 == 3) t.frame();
      }
      t.up(1, 260, 100);
      expect(t.kinds.toSet(), {'move'});
      expect(t.sent.length, inInclusiveRange(9, 11));
      expect(t.sent.last, {'kind': 'move', 'x': 260 / 640, 'y': 0.25});
    });

    testWidgets('a long touch is the right button', (tester) async {
      final t = _Pad()..down(1, 320, 200);
      await tester.pump(Touchpad.holdTime + const Duration(milliseconds: 20));
      expect(t.kinds, ['move']);
      t.up(1, 320, 200);
      expect(t.kinds, ['move', 'down right', 'up right']);
    });

    testWidgets('a long touch that then moves drags with the left button from where it began', (tester) async {
      final t = _Pad()..down(1, 320, 200);
      await tester.pump(Touchpad.holdTime + const Duration(milliseconds: 20));
      t
        ..move(1, 400, 200)
        ..frame()
        ..up(1, 480, 200);
      expect(t.kinds, ['move', 'down', 'move', 'move', 'up']);
      expect((t.sent[1]['x'], t.sent.last['x']), (0.5, 0.75));
    });

    testWidgets('a touch that the system takes away does not leave a button down', (tester) async {
      final t = _Pad()..down(1, 320, 200);
      await tester.pump(Touchpad.holdTime + const Duration(milliseconds: 20));
      t.move(1, 400, 200);
      t.pad.cancel(const PointerCancelEvent(pointer: 1));
      expect(t.kinds.last, 'up');
    });

    testWidgets('the edge beside the picture is the edge of the other screen', (tester) async {
      final lens = Lens()..place(const Size(400, 800), 1.6);
      expect(lens.toScreen(const Offset(200, 10)), const Offset(0.5, 0));
      expect(lens.toScreen(const Offset(200, 790)), const Offset(0.5, 1));
      expect(lens.toScreen(const Offset(200, 400)), const Offset(0.5, 0.5));
    });
  });

  group('two fingers', () {
    testWidgets('going up scroll down, and never click', (tester) async {
      final t = _Pad()
        ..down(1, 300, 300)
        ..down(2, 360, 300);
      for (var i = 1; i <= 20; i++) {
        t
          ..move(1, 300, 300 - i * 6)
          ..move(2, 360, 300 - i * 6);
      }
      t
        ..up(1, 300, 180)
        ..up(2, 360, 180);
      expect(t.kinds.toSet(), {'scroll'});
      final steps = t.sent.fold<int>(0, (a, s) => a + (s['dy']! as int));
      // 120 points are 240 pixels of the other screen. One step moves a page by about 100.
      expect(steps, inInclusiveRange(2, 3));
      expect(t.sent.every((s) => s['dx'] == 0), isTrue);
    });

    testWidgets('that go apart zoom, and what was under them stays under them', (tester) async {
      final t = _Pad()
        ..down(1, 200, 100)
        ..down(2, 240, 140);
      final (a, b) = (t.lens.toScreen(const Offset(200, 100)), t.lens.toScreen(const Offset(240, 140)));
      for (var i = 1; i <= 30; i++) {
        t
          ..move(1, 200.0 - i * 3, 100.0 - i * 2)
          ..move(2, 240.0 + i * 3, 140.0 + i * 2);
      }
      expect(t.sent, isEmpty);
      expect(t.lens.zoom, greaterThan(2.5));
      expect((t.lens.toScreen(const Offset(110, 40)) - a).distance, lessThan(0.02));
      expect((t.lens.toScreen(const Offset(330, 200)) - b).distance, lessThan(0.02));
      // The finger that stays after the other one has left does nothing.
      t
        ..up(1, 110, 40)
        ..move(2, 500, 300)
        ..up(2, 500, 300);
      expect(t.sent, isEmpty);
    });

    testWidgets('never show anything beside the other screen, however they move', (tester) async {
      final t = _Pad();
      for (var i = 0; i < 60; i++) {
        t.lens.pinch(Offset(i * 11.0 % 640, i * 7.0 % 400), Offset(i * 23.0 % 640, i * 5.0 % 400), i.isEven ? 1.4 : 0.8);
        final r = t.lens.now;
        expect(r.left <= 0.001 && r.top <= 0.001 && r.right >= 639.999 && r.bottom >= 399.999, isTrue, reason: '$i $r');
        expect(t.lens.zoom, inInclusiveRange(1, Lens.most));
      }
    });
  });

  testWidgets('a zoomed picture moves on when the finger rests at its edge', (tester) async {
    final t = _Pad();
    t.lens.pinch(const Offset(320, 200), const Offset(320, 200), 3);
    t
      ..down(1, 320, 200)
      ..move(1, 636, 200);
    final before = t.lens.now.left;
    for (var i = 0; i < 30; i++) {
      expect(t.pad.tick(1 / 60, _Pad.box), isTrue);
    }
    expect(t.lens.now.left, lessThan(before - 200));
    expect(t.kinds.toSet(), {'move'});
    // At the end of the other screen it rests.
    for (var i = 0; i < 200; i++) {
      t.frame();
    }
    expect(t.pad.tick(1 / 60, _Pad.box), isFalse);
    expect(t.lens.now.right, closeTo(640, 0.01));
  });

  group('a real mouse', () {
    testWidgets('passes through with its three buttons and its wheel', (tester) async {
      final t = _Pad();
      t.pad.hover(const PointerHoverEvent(kind: PointerDeviceKind.mouse, position: Offset(320, 200)));
      t.frame();
      for (final b in [kPrimaryMouseButton, kSecondaryMouseButton, kMiddleMouseButton]) {
        t.pad.down(PointerDownEvent(kind: PointerDeviceKind.mouse, position: const Offset(320, 200), buttons: b));
        t.pad.up(const PointerUpEvent(kind: PointerDeviceKind.mouse, position: Offset(320, 200)));
      }
      expect(t.kinds, ['move', 'down', 'up', 'down right', 'up right', 'down middle', 'up middle']);
      t.sent.clear();
      t.pad.wheel(const PointerScrollEvent(position: Offset(320, 200), scrollDelta: Offset(0, 100)));
      t.pad.wheel(const PointerScrollEvent(position: Offset(320, 200), scrollDelta: Offset(0, -200)));
      expect(t.sent.map((s) => s['dy']), [1, -2]);
    });

    testWidgets('lets go of its buttons when it leaves the picture', (tester) async {
      final t = _Pad();
      t.pad.down(const PointerDownEvent(kind: PointerDeviceKind.mouse, position: Offset(320, 200)));
      t.pad.move(const PointerMoveEvent(kind: PointerDeviceKind.mouse, position: Offset(340, 200), buttons: kPrimaryMouseButton));
      t.pad.exit();
      expect(t.kinds.last, 'up');
      t.pad.letGo();
      expect(t.kinds.where((k) => k == 'up'), hasLength(1));
    });

    testWidgets('with Ctrl and the wheel zooms here instead of there', (tester) async {
      final t = _Pad();
      t.pad.wheel(const PointerScrollEvent(position: Offset(100, 100), scrollDelta: Offset(0, -200)), zoom: true);
      expect(t.lens.zoom, greaterThan(1.4));
      expect(t.sent, isEmpty);
    });
  });

  group('a real keyboard', () {
    Future<Show> hands(WidgetTester tester) async {
      final s = await open(tester, picture: await remote(tester, 'settings'));
      await tester.tap(find.byType(RemoteScreen));
      await s.run(700, step: 50);
      expect(s.container.read(sessionProvider)!.hands, isTrue);
      s.fake.sent.clear();
      return s;
    }

    testWidgets('types letters as text and everything else as keys', (tester) async {
      final s = await hands(tester);
      await s.key(LogicalKeyboardKey.keyA, character: 'a');
      await s.key(LogicalKeyboardKey.keyA, character: 'ش', at: PhysicalKeyboardKey.keyA);
      await s.key(LogicalKeyboardKey.space, character: ' ');
      await s.key(LogicalKeyboardKey.enter);
      await s.key(LogicalKeyboardKey.arrowLeft);
      await s.key(LogicalKeyboardKey.f5);
      expect(s.fake.hands, [
        {'kind': 'text', 'text': 'a'},
        {'kind': 'text', 'text': 'ش'},
        {'kind': 'text', 'text': ' '},
        {'kind': 'key', 'key': 'enter'},
        {'kind': 'key', 'key': 'left'},
        {'kind': 'key', 'key': 'f5'},
      ]);
    }, variant: _linux);

    testWidgets('sends chords, also from an Arabic layout', (tester) async {
      final s = await hands(tester);
      s.down(LogicalKeyboardKey.controlLeft);
      await s.key(LogicalKeyboardKey.keyC, character: 'c');
      await s.key(const LogicalKeyboardKey(0x624), character: 'ؤ', at: PhysicalKeyboardKey.keyC);
      s.down(LogicalKeyboardKey.shiftLeft);
      await s.key(LogicalKeyboardKey.arrowRight);
      s.up(LogicalKeyboardKey.shiftLeft);
      s.up(LogicalKeyboardKey.controlLeft);
      expect(s.fake.hands.map((h) => h['key']), ['ctrl+c', 'ctrl+c', 'ctrl+shift+right']);
    }, variant: _linux);

    testWidgets('AltGr writes its character', (tester) async {
      final s = await hands(tester);
      s.down(LogicalKeyboardKey.controlLeft);
      s.down(LogicalKeyboardKey.altRight);
      await s.key(LogicalKeyboardKey.keyQ, character: '@');
      s.up(LogicalKeyboardKey.altRight);
      s.up(LogicalKeyboardKey.controlLeft);
      expect(s.fake.hands, [
        {'kind': 'text', 'text': '@'},
      ]);
    }, variant: _linux);

    testWidgets('the logo key alone opens the menu there, Ctrl alone does nothing', (tester) async {
      final s = await hands(tester);
      await s.key(LogicalKeyboardKey.metaLeft);
      await s.key(LogicalKeyboardKey.controlLeft);
      expect(s.fake.hands.map((h) => h['key']), ['super']);
    }, variant: _linux);

    testWidgets('Escape belongs to the other computer. Held down it is the way out', (tester) async {
      final s = await hands(tester);
      await s.key(LogicalKeyboardKey.escape);
      expect(s.fake.hands.map((h) => h['key']), ['esc']);
      s.fake.sent.clear();
      s.down(LogicalKeyboardKey.escape);
      await s.run(500, step: 50);
      expect(s.container.read(sessionProvider)!.hands, isTrue);
      await s.run(300, step: 50);
      s.up(LogicalKeyboardKey.escape);
      await s.run(500, step: 50);
      expect(s.container.read(sessionProvider)!.hands, isFalse);
      expect(s.fake.hands, isEmpty);
    }, variant: _linux);

    testWidgets('the row of keys holds a modifier for the next letter', (tester) async {
      final s = await hands(tester);
      await tester.tap(find.text('Ctrl'));
      await tester.pump();
      await s.key(LogicalKeyboardKey.keyV, character: 'v');
      await s.key(LogicalKeyboardKey.keyV, character: 'v');
      expect(s.fake.hands, [
        {'kind': 'key', 'key': 'ctrl+v'},
        {'kind': 'text', 'text': 'v'},
      ]);
      await tester.tap(find.text('Tab'));
      await tester.pump();
      expect(s.fake.hands.last, {'kind': 'key', 'key': 'tab'});
    }, variant: _linux);

    test('leaves a key that is of no use there to the system, its release as well', () {
      final sent = <Json>[], keys = Keys(send: (h) => sent.add(h.fields), onLeave: () {}), board = HardwareKeyboard();
      addTearDown(keys.dispose);
      (bool, bool) used(LogicalKeyboardKey key, PhysicalKeyboardKey at) => (
        keys.event(KeyDownEvent(logicalKey: key, physicalKey: at, timeStamp: Duration.zero), board),
        keys.event(KeyUpEvent(logicalKey: key, physicalKey: at, timeStamp: Duration.zero), board),
      );
      // The "Back" of a phone does nothing when one half of it is taken away.
      expect(used(LogicalKeyboardKey.goBack, PhysicalKeyboardKey.browserBack), (false, false));
      expect(used(LogicalKeyboardKey.enter, PhysicalKeyboardKey.enter), (true, true));
      expect(sent, [
        {'kind': 'key', 'key': 'enter'},
      ]);
    });
  });

  group('the keyboard on the screen', () {
    ({Keys keys, List<Json> sent, void Function(String, {bool composing}) write}) field() {
      final sent = <Json>[];
      final keys = Keys(send: (h) => sent.add(h.fields), onLeave: () {});
      addTearDown(keys.dispose);
      return (
        keys: keys,
        sent: sent,
        write: (text, {composing = false}) => keys.written(
          TextEditingValue(
            text: text,
            selection: TextSelection.collapsed(offset: text.length),
            composing: composing ? TextRange(start: 1, end: text.length) : TextRange.empty,
          ),
        ),
      );
    }

    test('sends what is written, and the words that it corrects', () {
      final f = field();
      f.write(' h');
      f.write(' he');
      f.write(' hel', composing: true);
      f.write(' hello ');
      expect(f.sent.map((s) => s['text']), ['h', 'e', 'l', 'lo ']);
      f.sent.clear();
      f.write(' help ');
      expect(f.sent.map((s) => s['key'] ?? s['text']), ['backspace', 'backspace', 'backspace', 'p ']);
    });

    test('notices a backspace in an empty field', () {
      final f = field();
      f.write('');
      f.write('');
      expect(f.sent.map((s) => s['key']), ['backspace', 'backspace']);
    });

    test('a new line is Enter', () {
      final f = field();
      f.write(' ls');
      f.write(' ls\n');
      expect(f.sent.map((s) => s['key'] ?? s['text']), ['ls', 'enter']);
    });

    test('never cuts a character in half', () {
      final f = field();
      f.write(' \u{1F600}');
      f.write(' \u{1F601}');
      expect(f.sent.map((s) => s['key'] ?? s['text']), ['\u{1F600}', 'backspace', '\u{1F601}']);
    });

    testWidgets('comes with the key row on a phone', (tester) async {
      final s = await open(tester, size: upright, picture: await remote(tester, 'settings'));
      await tester.tap(s.computer);
      await s.run(700, step: 50);
      expect(s.container.read(sessionProvider)!.hands, isTrue);
      await tester.tap(s.keyboard);
      await s.run(400, step: 50);
      s.fake.sent.clear();
      expect(tester.testTextInput.isVisible, isTrue);
      tester.testTextInput.updateEditingValue(const TextEditingValue(text: ' مرحبا', selection: TextSelection.collapsed(offset: 6)));
      await tester.pump();
      expect(s.fake.hands, [
        {'kind': 'text', 'text': 'مرحبا'},
      ]);
      await tester.tap(find.text('Esc'));
      await tester.pump();
      expect(s.fake.hands.last, {'kind': 'key', 'key': 'esc'});
      // Touching the picture leaves it open.
      await tester.tap(s.computer);
      await s.run(200, step: 50);
      expect(s.fake.hands.last['kind'], 'up');
      expect(tester.testTextInput.isVisible, isTrue);
      // The phone closes it by itself.
      tester.view.viewInsets = const FakeViewPadding(bottom: 300);
      await s.run(200, step: 50);
      tester.view.viewInsets = FakeViewPadding.zero;
      await s.run(500, step: 50);
      expect(find.text('Esc'), findsNothing);
      expect(tester.testTextInput.hasAnyClients, isFalse);
      expect(s.container.read(sessionProvider)!.hands, isTrue);
    }, variant: _android);
  });

  testWidgets('hands are not possible on a device that only shows itself', (tester) async {
    final s = await open(
      tester,
      on: const Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: true),
    );
    await tester.tap(find.byType(RemoteScreen));
    await s.run(500, step: 50);
    expect(s.container.read(sessionProvider)!.hands, isFalse);
  });
}
