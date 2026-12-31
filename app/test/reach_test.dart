import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/design/press.dart';
import 'package:orion_dive/features/devices/device_screen.dart';
import 'package:orion_dive/features/devices/devices_screen.dart';
import 'package:orion_dive/features/pairing/enter_code.dart';
import 'package:orion_dive/features/pairing/show_code.dart';
import 'package:orion_dive/features/session/device_menu.dart';
import 'package:orion_dive/features/session/session_screen.dart';
import 'package:orion_dive/features/settings/settings_screen.dart';

import 'helpers/stage.dart';

const _linux = TargetPlatformVariant({TargetPlatform.linux});

extension on Show {
  /// The control that the next Enter would use.
  Press? get focused {
    final at = FocusManager.instance.primaryFocus?.context;
    return at == null ? null : (at.widget is Press ? at.widget as Press : at.findAncestorWidgetOfExactType<Press>());
  }

  bool get writing => FocusManager.instance.primaryFocus?.context?.findAncestorWidgetOfExactType<EditableText>() != null;

  /// Everything that can be pressed on the screen in front.
  Set<Press> get controls => {
    for (final e in find.byType(Press).hitTestable().evaluate())
      if ((e.widget as Press).onTap != null) e.widget as Press,
  };

  /// Goes around with the Tab key until nothing new comes.
  Future<Set<Press>> around() async {
    final seen = <Press>{};
    for (var i = 0, old = 0; old < 40 && i < 120; i++) {
      await key(LogicalKeyboardKey.tab);
      final f = focused;
      f != null && seen.add(f) ? old = 0 : old++;
    }
    return seen;
  }

  Future<void> go(String label) async {
    for (var i = 0; i < 60; i++) {
      if (focused?.label?.startsWith(label) ?? false) return;
      await key(LogicalKeyboardKey.tab);
    }
    fail('"$label" cannot be reached with the keyboard, there are ${controls.map((c) => c.label)}');
  }

  Future<void> enter([String? label]) async {
    if (label != null) await go(label);
    await key(LogicalKeyboardKey.enter);
    await run(800);
  }

  Future<void> back() async {
    await key(LogicalKeyboardKey.escape);
    await run(600);
  }
}

void main() {
  setUpAll(loadFonts);

  group('without a mouse and without a finger', () {
    testWidgets('the first start leads to a code and to the device', (tester) async {
      final s = await start(tester);
      await s.emit(ready(devices: [], keys: false));
      await s.run(1200);
      await s.enter();
      expect(find.text('It controls my computers'), findsOneWidget);
      await s.enter();
      expect(s.writing, isTrue);
      await tester.enterText(find.byType(EditableText).first, 'sk-ant-xxxxxxxx');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await s.run(100);
      expect(s.fake.of<SetKey>().single.provider, 'claude');
      await s.emit(const KeyChanged('claude', KeyState.good));
      await s.enter('Continue');
      expect(find.byType(EnterCode), findsOneWidget);
      expect(s.writing, isTrue);
      await tester.enterText(find.byType(EditableText), 'ABCD2345');
      await s.run(200);
      expect(s.fake.of<Pair>().single.code, 'ABCD2345');
      await s.back();
      expect(find.byType(DevicesScreen), findsOneWidget);
      await s.enter();
      expect(find.byType(EnterCode), findsOneWidget);
    }, variant: _linux);

    testWidgets('a window that fills the screen can be closed, one with a frame has its cross', (tester) async {
      final s = await start(tester);
      await s.emit(ready());
      await s.run(1200);
      expect(find.text('Close'), findsNothing);
      tester.view.display.size = deck;
      await s.emit(ready(host: const HostState(on: true)));
      await s.run(300);
      expect(find.text('Close'), findsOneWidget);
    }, variant: _linux);

    testWidgets('Escape goes back through the first start', (tester) async {
      final s = await start(tester);
      await s.emit(ready(devices: [], keys: false));
      await s.run(1200);
      await s.enter();
      await s.enter('It is controlled');
      expect(find.byType(CodeView), findsOneWidget);
      await s.back();
      expect(find.text('It controls my computers'), findsOneWidget);
      // The keyboard is on this step again, and not on the one that went.
      expect(s.focused?.label, startsWith('It controls my computers'));
      await s.back();
      expect(find.text('Continue'), findsOneWidget);
      expect(s.focused?.label, 'Continue');
    }, variant: _linux);

    testWidgets('a list has one lit entry, also after a click', (tester) async {
      final s = await start(tester);
      await s.emit(ready());
      await s.run(900);
      await s.enter('Settings');
      expect(s.focused?.label, 'Model');
      await tester.tap(find.text('Display'), kind: PointerDeviceKind.mouse);
      await s.run(600);
      expect(s.focused?.label, 'Display');
      await s.key(LogicalKeyboardKey.arrowUp);
      expect(s.focused?.label, 'This device');
    }, variant: _linux);

    testWidgets('a device opens, its menu too, and all the way back', (tester) async {
      final s = await start(tester);
      await s.emit(ready());
      await s.run(900);
      await s.enter();
      expect(s.fake.of<Open>().single.id, 'home');
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.run(700);
      await s.enter('Home PC');
      expect(find.byType(DeviceMenu), findsOneWidget);
      expect(s.focused?.label, 'Use it by hand');
      await s.enter('Earlier requests');
      await s.back();
      expect((find.byType(SessionScreen).evaluate().length, s.fake.of<Leave>().length), (1, 0));
      await s.enter('Home PC');
      await s.enter('Settings');
      expect(find.byType(SettingsScreen), findsOneWidget);
      await s.back();
      // The session has the keyboard again.
      await s.key(LogicalKeyboardKey.keyA, character: 'a');
      expect(s.writing, isTrue);
      await s.back();
      await s.enter('Home PC');
      await s.enter('Disconnect');
      expect(find.byType(DevicesScreen), findsOneWidget);
      expect(s.focused?.label, startsWith('Home PC'));
      await s.enter();
      expect(s.fake.of<Open>(), hasLength(2));
    }, variant: _linux);

    testWidgets('a device that has just been added has the keyboard', (tester) async {
      final s = await start(tester);
      await s.emit(ready());
      await s.run(900);
      await s.enter('Add a device');
      await tester.enterText(find.byType(EditableText), 'ABCD2345');
      await s.run(200);
      await s.emit(const Paired(PairSide.controls, Device(id: 'new', name: 'Workshop', os: Os.linux)));
      await s.run(3000);
      expect(s.fake.of<Open>().single.id, 'new');
      await s.emit(const LinkChanged('new', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.run(600);
      await s.key(LogicalKeyboardKey.keyA, character: 'a');
      await s.run(100);
      expect(s.writing, isTrue);
    }, variant: _linux);

    testWidgets('a second touch or a second Enter removes nothing', (tester) async {
      final s = await start(tester);
      await s.emit(ready());
      await s.run(900);
      await s.enter('Change');
      final at = tester.getCenter(find.text('Remove'));
      await tester.tapAt(at);
      await tester.pump(const Duration(milliseconds: 90));
      await tester.tapAt(at);
      await s.run(500);
      expect(s.fake.of<Forget>(), isEmpty);
      await s.enter('Remove');
      expect(s.focused?.label, 'Cancel');
      await s.enter();
      expect(s.fake.of<Forget>(), isEmpty);
      await s.enter('Remove');
      await s.enter('Remove');
      expect(s.fake.of<Forget>().single.id, 'home');
      expect(find.byType(DevicesScreen), findsOneWidget);
    }, variant: _linux);

    testWidgets('a letter begins a request also when a button has the focus', (tester) async {
      final s = await open(tester);
      await s.go('Talk');
      await s.key(LogicalKeyboardKey.keyA, character: 'a');
      expect(s.writing, isTrue);
    }, variant: _linux);

    testWidgets('after a button that has gone the keyboard belongs to the session', (tester) async {
      final s = await open(tester);
      await s.emit(const PhaseChanged(Phase.paused));
      await s.run(500);
      await s.enter('Go on');
      expect(s.fake.of<Resume>(), hasLength(1));
      await s.emit(const PhaseChanged(Phase.thinking));
      await s.run(500);
      await s.key(LogicalKeyboardKey.keyA, character: 'a');
      expect(s.writing, isTrue);
    }, variant: _linux);

    for (final MapEntry(key: shape, value: size) in shapes.entries) {
      testWidgets('everything on every page can be reached on the $shape', (tester) async {
        Future<void> check(String page, Show s) async {
          final all = s.controls, seen = await s.around();
          expect(seen.map((p) => p.label), containsAll(all.map((p) => p.label)), reason: page);
        }

        final s = await start(tester, size: size);
        await s.emit(
          ready(
            devices: [home(), home('Office')],
            guests: [const Device(id: 'p', name: 'Phone', os: Os.android)],
          ),
        );
        await s.run(900);
        await check('devices', s);
        await s.enter('Settings');
        await check('settings', s);
        if (size == upright) {
          for (final page in ['Model', 'Keys', 'Voice', 'Language', 'Display', 'About', 'Devices']) {
            await s.enter(page);
            await check(page, s);
            if (page != 'Devices') await s.back();
          }
          await s.enter('Home PC');
          expect(find.byType(DeviceScreen), findsOneWidget);
          await check('one device', s);
          for (final page in ['Mode', 'Earlier requests', 'What Orion remembers']) {
            await s.enter(page);
            await check(page, s);
            await s.back();
          }
          for (var i = 0; i < 3; i++) {
            await s.back();
          }
          await s.enter('Add a computer');
          await check('code', s);
          return;
        }
        if (size == side) {
          await s.enter('Voice');
          await check('voice', s);
          await s.back();
        }
        await s.back();
        await s.enter('This device');
        await check('this device', s);
        await s.back();
        await s.enter('Change');
        expect(find.byType(DeviceScreen), findsOneWidget);
        await check('one device', s);
        await s.back();
        await s.enter('Add a device');
        await check('code', s);
      }, variant: _linux);
    }
  });
}
