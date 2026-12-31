import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/design/bar.dart';
import 'package:orion_dive/design/glass.dart';
import 'package:orion_dive/design/item.dart';
import 'package:orion_dive/design/ladder.dart';
import 'package:orion_dive/design/light.dart';
import 'package:orion_dive/design/sheet.dart';
import 'package:orion_dive/design/signs.dart';
import 'package:orion_dive/design/slide.dart';
import 'package:orion_dive/design/tokens.dart';

import 'helpers/stage.dart';

/// The parts of which the phone is built, each by itself.
void main() {
  setUpAll(loadFonts);

  Future<void> show(WidgetTester tester, Widget child, {bool rtl = false, Size size = upright, bool calm = false}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      RepaintBoundary(
        key: shot,
        child: MediaQuery(
          data: MediaQueryData(size: size, padding: const EdgeInsets.only(top: 30, bottom: 20), viewPadding: const EdgeInsets.only(top: 30, bottom: 20)),
          child: Directionality(
            textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
            child: Calm(
              on: calm,
              child: DefaultTextStyle(
                style: sans(17),
                child: Shortcuts(
                  shortcuts: WidgetsApp.defaultShortcuts,
                  child: FocusScope(autofocus: true, child: child),
                ),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump(const Duration(milliseconds: 600));
  }

  group('the wide key', () {
    testWidgets('is heard from the first touch and let go with the finger', (tester) async {
      final heard = <String>[];
      await show(tester, Center(child: WideKey('Hold to talk', onHold: (on) => heard.add(on ? 'down' : 'up'), onTap: () => heard.add('tap'))));
      final g = await tester.startGesture(tester.getCenter(find.byType(WideKey)));
      expect(heard, ['down']);
      await tester.pump(const Duration(seconds: 2));
      await g.up(timeStamp: const Duration(seconds: 2));
      expect(heard, ['down', 'up']);
    });

    testWidgets('takes a short touch for a tap', (tester) async {
      final heard = <String>[];
      await show(tester, Center(child: WideKey('Hold to talk', onHold: (on) => heard.add(on ? 'down' : 'up'), onTap: () => heard.add('tap'))));
      await tester.tap(find.byType(WideKey));
      expect(heard, ['down', 'up', 'tap']);
    });

    for (final rtl in [false, true]) {
      testWidgets('throws away what was said when the finger is lifted over the sign at the side, ${rtl ? 'from the right' : 'from the left'}', (tester) async {
        final heard = <String>[];
        await show(
          tester,
          Center(
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 90),
              child: WideKey('Release to send', away: 6, onHold: (on) => heard.add(on ? 'down' : 'up'), onAway: () => heard.add('away')),
            ),
          ),
          rtl: rtl,
        );
        final g = await tester.startGesture(tester.getCenter(find.byType(WideKey)));
        await g.moveTo(Offset(rtl ? 412 - 45 : 45, 457));
        await tester.pump(const Duration(milliseconds: 300));
        await g.up(timeStamp: const Duration(seconds: 1));
        expect(heard, ['down', 'away']);
      });
    }

    testWidgets('lets go when it disappears under the finger', (tester) async {
      final heard = <String>[];
      await show(tester, Center(child: WideKey('Hold to talk', onHold: (on) => heard.add(on ? 'down' : 'up'))));
      final g = await tester.startGesture(tester.getCenter(find.byType(WideKey)));
      await show(tester, const SizedBox());
      expect(heard, ['down', 'up']);
      await g.up();
      expect(heard, ['down', 'up']);
    });

    testWidgets('is pressed by the keyboard and a screen reader', (tester) async {
      var taps = 0;
      final semantics = tester.ensureSemantics();
      await show(tester, Center(child: WideKey('Stop', look: KeyLook.white, onTap: () => taps++, autofocus: true)));
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      expect(taps, 1);
      tester.semantics.tap(find.semantics.byLabel('Stop'));
      expect(taps, 2);
      semantics.dispose();
    });
  });

  group('the slide', () {
    for (final rtl in [false, true]) {
      testWidgets('acts only at the other end, ${rtl ? 'from the right' : 'from the left'}', (tester) async {
        var done = 0;
        await show(tester, Center(child: SlideTo('Slide to delete', sign: Signs.trash, onDone: () => done++)), rtl: rtl);
        final box = tester.getRect(find.byType(SlideTo)), from = Offset(rtl ? box.right - 40 : box.left + 40, box.center.dy), way = rtl ? -1.0 : 1.0;
        await tester.tapAt(from);
        await tester.pump(const Duration(seconds: 1));
        expect(done, 0);
        await tester.dragFrom(from, Offset(way * 150, 0));
        await tester.pump(const Duration(seconds: 1));
        expect(done, 0);
        await tester.dragFrom(from, Offset(way * 340, 0));
        await tester.pump(const Duration(milliseconds: 50));
        await tester.pump(const Duration(seconds: 1));
        expect(done, 1);
        await show(tester, const SizedBox());
      });
    }

    testWidgets('is a button for a screen reader', (tester) async {
      var done = 0;
      final semantics = tester.ensureSemantics();
      await show(tester, Center(child: SlideTo('Slide to delete', sign: Signs.trash, onDone: () => done++)));
      tester.semantics.tap(find.semantics.byLabel('Slide to delete'));
      await tester.pump(const Duration(milliseconds: 50));
      await tester.pump(const Duration(seconds: 1));
      expect(done, 1);
      await show(tester, const SizedBox());
      semantics.dispose();
    });
  });

  group('the ladder', () {
    const names = ['Look only', 'Careful', 'Ask first', 'Auto', 'Full access'];
    for (final rtl in [false, true]) {
      testWidgets('is pulled, touched and moved with the keyboard, ${rtl ? 'from the right' : 'from the left'}', (tester) async {
        var at = 2;
        await show(
          tester,
          StatefulBuilder(
            builder: (context, set) => Center(
              child: Ladder(names: names, at: at, label: 'Mode', warm: 4, onPick: (i) => set(() => at = i)),
            ),
          ),
          rtl: rtl,
        );
        final box = tester.getRect(find.byType(Ladder)), step = box.width / 5, y = box.top + 22;
        double x(int i) => rtl ? box.right - step * (i + 0.5) : box.left + step * (i + 0.5);
        await tester.tapAt(Offset(x(3), y));
        await tester.pump(const Duration(milliseconds: 400));
        expect(at, 3);
        final g = await tester.startGesture(Offset(x(3), y));
        await g.moveTo(Offset(x(2), y));
        await tester.pump();
        await g.moveTo(Offset(x(0) + 8, y));
        await tester.pump();
        expect(at, 3, reason: 'nothing is chosen before the finger is lifted');
        await g.up();
        await tester.pump(const Duration(milliseconds: 400));
        expect(at, 0);
      });
    }
  });

  testWidgets('the segments tell which one was pressed', (tester) async {
    var now = 'b';
    await show(
      tester,
      StatefulBuilder(
        builder: (context, set) => Center(
          child: Segments(values: const ['a', 'b', 'c'], now: now, name: (v) => 'Part $v', onPick: (v) => set(() => now = v)),
        ),
      ),
    );
    await tester.tap(find.text('Part c'));
    await tester.pump(const Duration(milliseconds: 400));
    expect(now, 'c');
  });

  testWidgets('the sheet goes when it is pulled down far enough', (tester) async {
    var closed = 0;
    await show(
      tester,
      Align(
        alignment: Alignment.bottomCenter,
        child: Sheet(most: 600, onClose: () => closed++, child: const SizedBox(height: 300)),
      ),
    );
    final top = tester.getTopLeft(find.byType(Sheet)) + const Offset(200, 10);
    await tester.dragFrom(top, const Offset(0, 50));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    expect(closed, 0);
    await tester.dragFrom(top, const Offset(0, 200));
    await tester.pump(const Duration(milliseconds: 500));
    expect(closed, 1);
  });

  testWidgets('light: a dark picture throws none and the same picture is not painted again', (tester) async {
    final hues = ValueNotifier<Hues?>(null);
    await show(tester, WallLight(hues: hues, lamp: const Rect.fromLTWH(12, 92, 388, 218)));
    hues.value = Hues.of(Uint8List(64 * 36 * 4), 64, 36);
    for (var i = 0; i < 90; i++) {
      await tester.pump(const Duration(milliseconds: 33));
    }
    expect(tester.hasRunningAnimations, false);
    expect(Hues.of(Uint8List(64 * 36 * 4), 64, 36), hues.value);
  });

  for (final rtl in [false, true]) {
    testWidgets('all of them in one picture, ${rtl ? 'Arabic' : 'English'}', (tester) async {
      final picture = await remote(tester, 'settings');
      if (picture == null) return;
      final hues = ValueNotifier<Hues?>(Hues.of(picture.rgba, picture.w, picture.h));
      String t(String en, String ar) => rtl ? ar : en;
      await show(
        tester,
        ColoredBox(
          color: Tone.ground,
          child: Stack(
            children: [
              Positioned.fill(child: WallLight(hues: hues, lamp: const Rect.fromLTWH(12, 92, 388, 218))),
              Positioned(
                left: 12,
                right: 12,
                top: 206,
                child: Group(
                  children: [
                    Item(t('Model', 'النموذج'), sign: Signs.cpu, value: 'Opus 5.6', leads: true, onTap: () {}),
                    Item(t('Speak answers', 'انطق الإجابات'), sign: Signs.speakerHigh, toggled: true, onTap: () {}),
                    Item(t('Open microphone', 'ميكروفون مفتوح'), note: t('Listens while connected', 'يسمع ما دام متصلاً'), sign: Signs.microphone, toggled: false, high: 70, onTap: () {}),
                    Padding(
                      padding: const EdgeInsetsDirectional.fromSTEB(55, 0, 16, 14),
                      child: Segments(values: [t('Quick', 'سريع'), t('Standard', 'عادي'), t('Thorough', 'دقيق')], now: t('Standard', 'عادي'), name: (v) => v, onPick: (_) {}),
                    ),
                  ],
                ),
              ),
              Positioned(
                left: 0,
                right: 0,
                bottom: 100,
                child: Sheet(
                  most: 420,
                  onClose: () {},
                  foot: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      SlideTo(t('Slide to delete', 'اسحب للحذف'), sign: Signs.trash, onDone: () {}),
                      const SizedBox(height: 8),
                      WhiteKey(t('No, keep them', 'لا، أبقها'), onTap: () {}),
                    ],
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 14),
                    child: Ladder(
                      names: [t('Look only', 'نظر فقط'), t('Careful', 'بحذر'), t('Ask first', 'اسألني أولاً'), t('Auto', 'تلقائي'), t('Full access', 'وصول كامل')],
                      at: 2,
                      warm: 4,
                      label: 'Mode',
                      onPick: (_) {},
                    ),
                  ),
                ),
              ),
              Positioned(
                left: 12,
                right: 12,
                bottom: 30,
                child: TalkBar(
                  side: SideKey(Signs.keyboard, label: 'Type', onTap: () {}),
                  main: WideKey(t('Hold to talk', 'اضغط وتكلم'), sign: mic, onHold: (_) {}),
                ),
              ),
            ],
          ),
        ),
        rtl: rtl,
      );
      await save(tester, 'kit/${rtl ? 'ar' : 'en'}', ratio: 2);
      await show(tester, const SizedBox());
    });
  }
}
