import 'dart:ui' as ui;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/live.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/features/session/camera.dart';
import 'package:orion_dive/features/session/lens.dart';
import 'package:orion_dive/features/session/pointing.dart';

import 'helpers/drawn.dart';
import 'helpers/stage.dart';

const _screen = Size(1920, 1080), _whole = Size(388, 218.25), _close = Size(388, 340), _low = Size(388, 120);

/// A card with a switch at its end, far away from its name.
final _window =
    (Drawn(1920, 1080)
          ..box(330, 86, 1330, 880, 0xF3F3F3)
          ..card(670, 211, 947, 76, 0xFBFBFB, 0xE3E3E3)
          ..words(738, 229, 90)
          ..words(738, 250, 150, color: 0x616161)
          ..box(1547, 238, 44, 22, 0x0F6CBD)
          ..words(366, 900, 90))
        .pixels;
const _switch = Rect.fromLTWH(1547, 238, 44, 22);

Mark _mark(MarkKind kind, Rect r, {String text = ''}) => Mark(kind, r.left / 1920, r.top / 1080, w: r.width / 1920, h: r.height / 1080, text: text);

void main() {
  late FakeCore core;
  late Live live;
  late Camera camera;

  void place({bool runs = true, bool asks = false, bool warms = false, bool calm = false, bool jumps = false, Size whole = _whole, Size close = _close, Lens? lens}) =>
      camera.place(screen: _screen, whole: whole, close: close, runs: runs, asks: asks, warms: warms, calm: calm, jumps: jumps, lens: lens);

  void run(String name, Future<void> Function(WidgetTester tester) test) => testWidgets(name, (tester) async {
    core = FakeCore()..now = _window;
    live = Live(core);
    camera = Camera(live);
    place(runs: false);
    await test(tester);
    camera.dispose();
    live.dispose();
    core.close();
  });

  Future<void> wait(WidgetTester tester, int ms) async {
    for (var t = 0; t < ms; t += 20) {
      await tester.pump(const Duration(milliseconds: 20));
    }
  }

  run('goes close to a control, lights its row, and goes back a moment after the last mark', (tester) async {
    expect((camera.value.left, camera.value.right, camera.value.window), (0, 1920, _whole));
    place();
    core.emit(_mark(MarkKind.target, _switch, text: 'Bluetooth'));
    await wait(tester, 120);
    expect(camera.near.value, isTrue);
    expect(camera.value.window.height, inExclusiveRange(218.25, 340));
    expect(camera.shade, 0, reason: 'the light changes when the view has nearly arrived');
    await wait(tester, 900);
    expect((camera.value.window, camera.value.seams.length, camera.high.value), (_close, 1, 340));
    expect(camera.value.shows(_switch, edge: 6), isTrue);
    expect(camera.shade, 1);
    expect(camera.row!.contains(_switch.topLeft) && camera.row!.contains(_switch.bottomRight), isTrue);
    await wait(tester, 2400);
    expect((camera.value.window, camera.value.right, camera.near.value), (_whole, 1920, false));
    expect(camera.shade, 0);
    expect(tester.binding.hasScheduledFrame, isFalse, reason: 'nothing moves any more');
  });

  run('keeps the ring when a press comes only as a point, and it is felt once', (tester) async {
    final felt = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'HapticFeedback.vibrate') felt.add(call.arguments as String);
      return null;
    });
    place();
    core.emit(_mark(MarkKind.target, _switch, text: 'Bluetooth'));
    await wait(tester, 700);
    core.emit(Mark(MarkKind.press, _switch.center.dx / 1920, _switch.center.dy / 1080));
    await wait(tester, 400);
    expect(camera.shade, 1);
    expect(camera.hand.points, isTrue);
    expect(felt, ['HapticFeedbackType.lightImpact']);
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null);
  });

  run('shows everything when the user wants to, until the request is over', (tester) async {
    place();
    core.emit(_mark(MarkKind.target, _switch));
    await wait(tester, 600);
    camera.away();
    await wait(tester, 600);
    expect(camera.value.window, _whole);
    core.emit(_mark(MarkKind.press, _switch));
    await wait(tester, 600);
    expect(camera.near.value, isFalse);
    place(runs: false);
    await wait(tester, 100);
    place();
    core.emit(_mark(MarkKind.target, _switch));
    await wait(tester, 600);
    expect(camera.near.value, isTrue);
  });

  run('becomes warm before something that cannot be undone, and stays for as long as nobody has answered', (tester) async {
    place();
    core.emit(_mark(MarkKind.target, _switch, text: 'Delete'));
    await wait(tester, 600);
    place(asks: true, warms: true);
    await wait(tester, 6000);
    expect((camera.near.value, camera.warm), (true, 1));
    place();
    await wait(tester, 2000);
    expect((camera.near.value, camera.warm), (false, 0));
  });

  run('shows the middle in a low window, and there what is touched', (tester) async {
    place(whole: _low, close: _low);
    await wait(tester, 600);
    expect(camera.value.window, _low);
    expect((camera.value.top + camera.value.bottom) / 2, closeTo(540, 1));
    place(whole: _low, close: _low, runs: true);
    core.emit(_mark(MarkKind.target, _switch));
    await wait(tester, 1000);
    expect(camera.value.shows(_switch), isTrue);
  });

  run('with less motion the new view comes out of the old one, and nothing slides', (tester) async {
    place(calm: true);
    core.emit(_mark(MarkKind.target, _switch));
    await tester.pump(const Duration(milliseconds: 20));
    await tester.pump(const Duration(milliseconds: 20));
    expect(camera.value.window, _close);
    expect(camera.before?.window, _whole);
    expect(camera.fresh, inExclusiveRange(0, 1));
    await wait(tester, 300);
    expect((camera.before, camera.fresh), (null, 1));
  });

  run('follows the fingers of the user at once', (tester) async {
    final lens = Lens();
    place(runs: false, close: _close, lens: lens);
    await wait(tester, 600);
    expect(camera.value.window, _close);
    lens.pinch(const Offset(194, 170), const Offset(194, 170), 2);
    await tester.pump(const Duration(milliseconds: 20));
    final to = lens.place(_close, 16 / 9), at = camera.value;
    expect(at.scale, closeTo(to.width / 1920, 0.001));
    expect(at.x(0), closeTo(to.left, 0.01));
    expect(at.y(0), closeTo(to.top, 0.01));
    lens.dispose();
  });

  run('a screen of another size begins again', (tester) async {
    place();
    core.emit(_mark(MarkKind.target, _switch));
    await wait(tester, 600);
    camera.place(screen: const Size(1280, 800), whole: const Size(388, 242.5), close: _close, runs: true);
    await wait(tester, 40);
    expect((camera.value.right, camera.value.window), (1280, const Size(388, 242.5)));
  });

  run('draws every moment of it', (tester) async {
    Future<void> draw() async {
      final r = ui.PictureRecorder();
      PointingPainter(camera, k: 1).paint(Canvas(r), camera.value.window);
      r.endRecording().dispose();
    }

    place();
    live.pointer.value = const Offset(0.2, 0.9);
    for (final m in [
      _mark(MarkKind.target, _switch),
      _mark(MarkKind.press, _switch),
      const Mark(MarkKind.scroll, 0.5, 0.5),
      const Mark(MarkKind.move, 0, 0),
      const Mark(MarkKind.type, 1, 1, text: 'word'),
    ]) {
      core.emit(m);
      for (var i = 0; i < 30; i++) {
        await tester.pump(const Duration(milliseconds: 16));
        await draw();
      }
    }
  });
}
