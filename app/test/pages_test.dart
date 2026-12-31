import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/design/bar.dart';
import 'package:orion_dive/design/field.dart';
import 'package:orion_dive/design/item.dart';
import 'package:orion_dive/design/page.dart';
import 'package:orion_dive/design/phone_frame.dart';
import 'package:orion_dive/design/slide.dart';
import 'package:orion_dive/features/devices/computer_page.dart';
import 'package:orion_dive/features/devices/device_screen.dart';
import 'package:orion_dive/features/devices/home.dart';
import 'package:orion_dive/features/history/history_page.dart';
import 'package:orion_dive/features/history/history_screen.dart';
import 'package:orion_dive/features/pairing/enter_code.dart';
import 'package:orion_dive/features/session/session_screen.dart';
import 'package:orion_dive/features/settings/keys_page.dart';
import 'package:orion_dive/features/settings/settings_page.dart';
import 'package:orion_dive/features/settings/settings_screen.dart';
import 'package:orion_dive/features/settings/voice_page.dart';
import 'package:orion_dive/features/start/first_start.dart';
import 'package:orion_dive/features/start/start_page.dart';
import 'package:orion_dive_system/system.dart';

import 'helpers/stage.dart';

/// A phone with one page over home.
Future<Show> _over(WidgetTester tester, Widget page, {Ready? r, String language = 'en', FakeViewPadding padding = FakeViewPadding.zero}) async {
  final s = await start(tester, size: upright, padding: padding);
  await s.emit(r ?? ready(language: language));
  await s.run(400, step: 50);
  tester.state<NavigatorState>(find.byType(Navigator).first).push(route<void>(page));
  await s.run(700, step: 50);
  s.fake.sent.clear();
  return s;
}

extension on Show {
  /// What the settings were told to change to.
  List<Json> get patches => [for (final c in fake.of<ChangeSettings>()) c.fields];
  Future<void> tap(Finder what) async {
    await tester.tap(what);
    await run(700, step: 50);
  }
}

const _past = Past(
  at: 1000,
  asked: 'Delete the old downloads',
  said: '15 gigabytes are free again.',
  did: [
    Step(Deed.run, name: 'rm old.zip'),
    Step(Deed.look),
    Step(Deed.open, name: 'Files', ok: false),
  ],
  usd: 0.041,
  took: 11,
);

void main() {
  setUpAll(loadFonts);

  group('a page of the phone', () {
    for (final (language, at, by) in [('en', 6.0, 300.0), ('ar', 406.0, -300.0)]) {
      testWidgets('goes with a finger from the edge where it begins, $language', (tester) async {
        final s = await _over(tester, const SettingsScreen(), language: language);
        final before = tester.getTopLeft(find.byType(SettingsPage));
        final g = await tester.startGesture(Offset(at, 500));
        for (var i = 0; i < 10; i++) {
          await g.moveBy(Offset(by / 10, 0));
          await s.run(16);
        }
        expect(tester.getTopLeft(find.byType(SettingsPage)).dx - before.dx, closeTo(by, 40));
        await g.up();
        await s.run(700);
        expect(find.byType(SettingsPage), findsNothing);
        expect(find.byType(Home), findsOneWidget);
      });
    }

    testWidgets('comes back when the finger has not gone far', (tester) async {
      final s = await _over(tester, const SettingsScreen()), before = tester.getTopLeft(find.byType(SettingsPage));
      final g = await tester.startGesture(const Offset(6, 500));
      for (var i = 0; i < 6; i++) {
        await g.moveBy(const Offset(15, 0));
        await s.run(60);
      }
      await s.run(200);
      await g.up();
      await s.run(700);
      expect(tester.getTopLeft(find.byType(SettingsPage)), before);
      // And it can be used again.
      await s.tap(find.text('Language'));
      expect(find.text('System language'), findsOneWidget);
    });

    testWidgets('leaves the edge to a system that goes back from there itself', (tester) async {
      tester.view.systemGestureInsets = const FakeViewPadding(left: 30, right: 30);
      final s = await _over(tester, const SettingsScreen());
      await tester.flingFrom(const Offset(6, 500), const Offset(300, 0), 1500);
      await s.run(700);
      expect(find.byType(SettingsPage), findsOneWidget);
    });

    testWidgets('has its title in the bar once the large one has gone', (tester) async {
      final s = await _over(tester, const SettingsScreen(), padding: const FakeViewPadding(top: 36, bottom: 20));
      double seen() {
        final small = find.descendant(of: find.byType(PhoneFrame), matching: find.text('Settings')).last;
        return tester.widgetList<Opacity>(find.ancestor(of: small, matching: find.byType(Opacity))).fold(1, (a, o) => a * o.opacity);
      }

      expect(seen(), 0);
      await tester.drag(find.byType(Scrollable).last, const Offset(0, -200));
      await s.run(500, step: 50);
      expect(seen(), 1);
    });
  });

  group('the settings', () {
    testWidgets('change how careful the work is done without leaving the page', (tester) async {
      final s = await _over(tester, const SettingsScreen());
      await s.tap(find.text('Thorough'));
      expect(s.patches, [
        {'model': 'claude-opus-5-6', 'effort': 'high'},
      ]);
    });

    testWidgets('have a limit of money that goes in steps and ends at both sides', (tester) async {
      final s = await _over(
        tester,
        const SettingsScreen(start: Section.model),
        r: ready(more: const {'limit_usd': 50.0}),
      );
      await s.tap(find.bySemanticsLabel(RegExp(r'\+$')));
      expect(s.patches, isEmpty);
      await s.tap(find.bySemanticsLabel(RegExp(r'-$')));
      expect(s.patches.single.keys, ['limit_usd']);
      expect(s.patches.single['limit_usd'], lessThan(50));
    });

    testWidgets('show which keys work, and take a new one where its name stands', (tester) async {
      final s = await _over(tester, const SettingsScreen());
      expect(says('2 of 5 work'), findsOneWidget);
      await s.tap(find.text('Keys'));
      expect(find.byType(KeyBox), findsNothing);
      await s.tap(find.text('Deepgram'));
      await tester.enterText(find.byType(EditableText), ' dg-1 ');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await s.run(100, step: 50);
      expect(s.fake.of<SetKey>().map((k) => (k.provider, k.value)), [('deepgram', 'dg-1')]);
      await s.emit(const KeyChanged('deepgram', KeyState.checking));
      await s.emit(const KeyChanged('deepgram', KeyState.good));
      await s.run(500, step: 50);
      // It has nothing more to say, so it closes.
      expect(find.byType(KeyBox), findsNothing);
      await s.tap(find.text('Deepgram'));
      await s.tap(find.text('Remove'));
      expect(s.fake.of<SetKey>().last.value, '');
    });

    testWidgets('open the key that is asked for', (tester) async {
      await _over(tester, const SettingsScreen(start: Section.keys, provider: 'fish'));
      expect(tester.widget<KeyBox>(find.byType(KeyBox)).provider, 'fish');
    });

    testWidgets('list the voices of the provider, find one by its name and take it', (tester) async {
      final s = await _over(tester, const SettingsScreen());
      await s.tap(find.text('Voice'));
      await s.tap(find.widgetWithText(Item, 'Voice'));
      expect(find.byType(VoicesPage), findsOneWidget);
      expect(s.fake.of<ListVoices>().single.provider, 'fish');
      await s.emit(VoicesListed('fish', [for (var i = 0; i < 200; i++) VoiceName(id: 'v$i', name: 'Voice number $i')]));
      await s.run(300, step: 50);
      await tester.enterText(find.byType(EditableText), 'number 199');
      await s.run(300, step: 50);
      await s.tap(find.text('Voice number 199'));
      expect(s.patches.last, {
        'voice': {
          'ids': {'fish': 'v199'},
        },
      });
    });

    testWidgets('name the voice, which only the provider knows', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(
        ready(
          more: const {
            'voice': {
              'ids': {'fish': 'v1'},
            },
          },
        ),
      );
      await s.run(400, step: 50);
      await s.tap(find.bySemanticsLabel('Settings'));
      expect(says('Fish Audio'), findsOneWidget);
      expect(s.fake.of<ListVoices>().single.provider, 'fish');
      await s.emit(const VoicesListed('fish', [VoiceName(id: 'v1', name: 'Orion')]));
      await s.run(300, step: 50);
      expect(says('Orion, Fish Audio'), findsOneWidget);
    });

    testWidgets('that were opened by a key lead back to where that was, the others to the first page', (tester) async {
      final s = await _over(tester, const SettingsScreen());
      await s.tap(find.text('Display'));
      await s.tap(find.text('Calm motion'));
      expect(s.patches.single, {'calm': true});
      await tester.binding.handlePopRoute();
      await s.run(700, step: 50);
      expect(find.byType(SettingsPage), findsOneWidget);
      await tester.binding.handlePopRoute();
      await s.run(700, step: 50);
      expect(find.byType(SettingsScreen), findsNothing);
    });

    testWidgets('name this phone where the name stands', (tester) async {
      final s = await _over(tester, const SettingsScreen(start: Section.device));
      await s.tap(find.widgetWithText(WriteRow, 'Name'));
      await tester.enterText(find.byType(EditableText), 'Pocket');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await s.run(300, step: 50);
      expect(s.patches.single, {'name': 'Pocket'});
    });
  });

  group('the page of a computer', () {
    testWidgets('changes its name and its mode and says at the start which one to open', (tester) async {
      final s = await _over(tester, const DeviceScreen('home'));
      expect(find.byType(ComputerPage), findsOneWidget);
      await s.tap(find.widgetWithText(WriteRow, 'Name'));
      await tester.enterText(find.byType(EditableText), 'Studio');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await s.run(300, step: 50);
      expect(s.fake.of<Rename>().map((r) => (r.id, r.to)), [('home', 'Studio')]);
      await s.tap(find.text('Open at start'));
      expect(s.patches.single, {'start_with': 'home'});
      await s.tap(find.text('Mode'));
      await s.tap(find.text('Careful'));
      expect(s.fake.of<SetMode>().map((m) => (m.id, m.mode)), [('home', Mode.careful)]);
    });

    testWidgets('forgets it only with a slide', (tester) async {
      final s = await _over(tester, const DeviceScreen('home'));
      await s.tap(find.text('Remove'));
      await s.tap(find.text('No, keep it'));
      expect((s.fake.of<Forget>().length, find.byType(DeviceScreen).evaluate().length), (0, 1));
      await s.tap(find.text('Remove'));
      final box = tester.getRect(find.byType(SlideTo));
      await tester.dragFrom(Offset(box.left + 40, box.center.dy), Offset(box.width, 0));
      await s.run(900, step: 50);
      expect(s.fake.of<Forget>().single.id, 'home');
      expect(find.byType(DeviceScreen), findsNothing);
    });
  });

  group('the earlier requests', () {
    Future<Show> list(WidgetTester tester, List<Past> past, {bool there = false, bool watches = false}) async {
      final s = await _over(tester, const HistoryScreen('home'));
      if (there) {
        await s.emit(const LinkChanged('home', LinkState.direct, 9));
        await s.emit(MachineOpened(Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: watches)));
        await s.emit(const PhaseChanged(Phase.idle));
      }
      await s.emit(HistoryRead('home', past));
      await s.run(300, step: 50);
      return s;
    }

    testWidgets('open into what was done, with the command as it was run, and what it cost', (tester) async {
      final s = await list(tester, const [_past]);
      expect(find.byType(HistoryPage), findsOneWidget);
      // Looking is no step that somebody wants to read.
      expect(find.text('2 steps, 11 seconds'), findsOneWidget);
      expect((says('rm old.zip').evaluate().length, find.text(r'$0.041').evaluate().length), (0, 0));
      await s.tap(find.text('Delete the old downloads'));
      expect((says('rm old.zip').evaluate().length, find.text(r'$0.041').evaluate().length), (1, 1));
      await s.tap(find.text('Delete the old downloads'));
      expect(says('rm old.zip'), findsNothing);
    });

    testWidgets('are asked again at once when the computer is there', (tester) async {
      final s = await list(tester, const [_past], there: true);
      await s.tap(find.text('Delete the old downloads'));
      await tester.tap(find.text('Ask again'));
      await s.run(900, step: 50);
      expect(s.fake.of<Ask>().map((a) => a.text), ['Delete the old downloads']);
      expect((find.byType(HistoryPage).evaluate().length, find.byType(SessionScreen).evaluate().length), (0, 1));
    });

    testWidgets('are asked again as soon as the computer has answered, and only if he waits for it', (tester) async {
      final s = await list(tester, const [_past]);
      await s.tap(find.text('Delete the old downloads'));
      await tester.tap(find.text('Ask again'));
      await s.run(900, step: 50);
      expect(s.fake.of<Ask>(), isEmpty);
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.emit(const PhaseChanged(Phase.idle));
      await s.run(100, step: 50);
      expect(s.fake.of<Ask>(), hasLength(1));
    });

    testWidgets('are not asked by somebody who has gone home meanwhile', (tester) async {
      final s = await list(tester, const [_past]);
      await s.tap(find.text('Delete the old downloads'));
      await tester.tap(find.text('Ask again'));
      await s.run(900, step: 50);
      await tester.binding.handlePopRoute();
      await s.run(900, step: 50);
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.run(100, step: 50);
      expect(s.fake.of<Ask>(), isEmpty);
    });

    testWidgets('cannot be asked by a device that only watches', (tester) async {
      final s = await list(tester, const [_past], there: true, watches: true);
      await s.tap(find.text('Delete the old downloads'));
      expect(find.text('Ask again'), findsNothing);
    });

    testWidgets('load older ones while the list is scrolled', (tester) async {
      final s = await list(tester, [for (var i = 0; i < 40; i++) Past(at: 1000 - i, asked: 'Request $i', said: 'Done.')]);
      s.fake.sent.clear();
      await tester.drag(find.byType(Scrollable).last, const Offset(0, -6000));
      await s.run(500, step: 50);
      expect(s.fake.of<ReadHistory>(), isNotEmpty);
    });
  });

  group('the first start of a phone', () {
    testWidgets('does not ask what it is for when nobody can control it', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready(devices: const [], keys: false, host: const HostState(possible: false)));
      await s.run(900, step: 50);
      expect(find.byType(FirstStart), findsOneWidget);
      await s.tap(find.byType(WideKey));
      expect(find.byType(KeyBox), findsWidgets);
      await s.tap(find.text('Later'));
      expect(find.byType(EnterCode), findsOneWidget);
      await tester.binding.handlePopRoute();
      await s.run(900, step: 50);
      expect(find.byType(Home), findsOneWidget);
    });

    for (final allows in [true, false]) {
      testWidgets('asks for the microphone last, and goes on ${allows ? 'with' : 'without'} it', (tester) async {
        final asked = <String>[];
        System.hears = false;
        addTearDown(() => System.hears = true);
        tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(System.channel, (call) async {
          if (call.method == 'microphone') asked.add(call.method);
          return call.method == 'microphone' && allows;
        });
        final s = await start(tester, size: upright);
        await s.emit(ready(devices: const [], keys: false, host: const HostState(possible: false)));
        await s.run(900, step: 50);
        await s.tap(find.byType(WideKey));
        await s.tap(find.text('Later'));
        expect(find.byType(HearPage), findsOneWidget);
        expect(asked, isEmpty);
        await s.tap(find.text('Allow the microphone'));
        expect((asked.length, System.hears), (1, allows));
        expect(find.byType(EnterCode), findsOneWidget);
      });
    }
  });
}
