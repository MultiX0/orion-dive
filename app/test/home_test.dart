import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/core.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/design/bar.dart';
import 'package:orion_dive/design/page.dart';
import 'package:orion_dive/features/devices/dark_screen.dart';
import 'package:orion_dive/features/devices/device_screen.dart';
import 'package:orion_dive/features/devices/home.dart';
import 'package:orion_dive/features/devices/home_picture.dart';
import 'package:orion_dive/features/devices/news.dart';
import 'package:orion_dive/features/pairing/enter_code.dart';
import 'package:orion_dive/features/pairing/show_code.dart';
import 'package:orion_dive/features/session/places.dart';
import 'package:orion_dive/features/session/session_screen.dart';
import 'package:orion_dive/features/session/session_state.dart';

import 'helpers/stage.dart';

final _office = Device(id: 'office', name: 'Office', os: Os.windows, seen: film.subtract(const Duration(days: 3)));
const _new = Device(id: 'media', name: 'media-server', os: Os.linux);
final _rest = pictureAtRest(upright, const EdgeInsets.only(top: 36, bottom: 20), 1, 16 / 10);

/// A plain picture in the size of a real screen.
Pixels _blue(int n) {
  const w = 1280, h = 800;
  final rgba = Uint8List(w * h * 4);
  for (var i = 0; i < rgba.length; i += 4) {
    rgba.setAll(i, const [40, 90, 200, 255]);
  }
  return Pixels(n, w, h, rgba);
}

/// Home of a phone, with a computer that answers and shows a picture.
Future<Show> _home(WidgetTester tester, {List<Device>? devices, bool there = true, bool calm = false, Json more = const {}, HostState host = const HostState()}) async {
  final s = await start(tester, size: upright, padding: const FakeViewPadding(top: 36, bottom: 20), calm: calm);
  // Every system says at the start that the window is there.
  await s.window(AppLifecycleState.resumed);
  await s.emit(ready(devices: devices ?? [home(), _office, _new], more: more, host: host));
  await s.run(200, step: 50);
  if (there) {
    await _answers(s);
    await s.show(_blue(1));
  }
  await s.run(600, step: 50);
  return s;
}

Future<void> _answers(Show s, [String id = 'home']) async {
  await s.emit(LinkChanged(id, LinkState.direct, 9));
  await s.emit(const MachineOpened(machine));
  await s.emit(const PhaseChanged(Phase.idle));
}

extension on Show {
  SessionState? get session => container.read(sessionProvider);
  bool get inside => find.byType(SessionScreen).evaluate().isNotEmpty && find.byType(Home).evaluate().isEmpty;
  bool get outside => find.byType(Home).evaluate().isNotEmpty && find.byType(SessionScreen).evaluate().isEmpty;

  /// While home and the session take each other's place both of them have the picture, and it is one for whoever looks at it.
  Future<void> still(String way) async {
    for (var t = 0; t < 900; t += 16) {
      final all = find.byType(HomePicture).evaluate();
      expect(all, isNotEmpty, reason: '$way, $t ms');
      for (final e in all) {
        expect(tester.getRect(find.byWidget(e.widget)), rectMoreOrLessEquals(_rest, epsilon: 0.01), reason: '$way, $t ms');
      }
      await tester.pump(const Duration(milliseconds: 16));
    }
  }
}

void main() {
  setUpAll(loadFonts);

  group('the glance', () {
    testWidgets('opens the computer that was used last and lights its picture, and nobody is heard', (tester) async {
      final s = await _home(tester);
      expect(s.fake.of<Open>().map((o) => (o.id, o.look)), [('home', true)]);
      expect(says('On, Linux'), findsOneWidget);
      expect((s.fake.of<Listen>().length, s.fake.of<Talk>().length), (0, 0));
      expect(s.fake.of<Watch>().last.fields, {'on': true, 'w': 388, 'h': 243, 'fps': 10});
      expect(s.container.read(lampProvider).value?.at, _rest);
    });

    testWidgets('does not open a computer that nobody has ever opened', (tester) async {
      final s = await _home(tester, devices: const [_new], there: false);
      expect(s.fake.of<Open>(), isEmpty);
      expect(says('Never opened'), findsOneWidget);
      expect(s.container.read(lampProvider).value, isNull);
    });

    testWidgets('ends with a page over it only for the picture, and comes back with home', (tester) async {
      final s = await _home(tester);
      await tester.tap(find.bySemanticsLabel('Settings'));
      await s.run(700, step: 50);
      expect((s.fake.of<Watch>().last.on, s.fake.of<Leave>().length), (false, 0));
      expect(s.container.read(lampProvider).value, isNull);
      await tester.binding.handlePopRoute();
      await s.run(700, step: 50);
      expect((s.fake.of<Watch>().last.on, s.fake.of<Open>().length), (true, 1));
      expect(s.container.read(lampProvider).value, isNotNull);
    });

    testWidgets('waits ten seconds for somebody who looks something up elsewhere, then closes and opens again later', (tester) async {
      final s = await _home(tester);
      await s.window(AppLifecycleState.paused);
      await s.run(8000, step: 1000);
      await s.window(AppLifecycleState.resumed);
      await s.run(300, step: 50);
      expect((s.fake.of<Leave>().length, s.fake.of<Open>().length), (0, 1));
      await s.window(AppLifecycleState.paused);
      await s.run(11000, step: 1000);
      expect((s.fake.of<Leave>().length, s.session), (1, null));
      await s.window(AppLifecycleState.resumed);
      await s.run(300, step: 50);
      expect(s.fake.of<Open>().map((o) => o.look), [true, true]);
    });

    testWidgets('does not cut off work that goes on while nobody looks', (tester) async {
      final s = await _home(tester);
      await s.emit(const PhaseChanged(Phase.acting));
      await s.window(AppLifecycleState.paused);
      await s.run(25000, step: 1000);
      expect(s.fake.of<Leave>(), isEmpty);
      await s.emit(const PhaseChanged(Phase.idle));
      await s.run(11000, step: 1000);
      expect(s.fake.of<Leave>(), hasLength(1));
    });

    testWidgets('never takes a computer from another device', (tester) async {
      final s = await _home(tester, there: false);
      await s.emit(const LinkChanged('home', LinkState.closed));
      await s.run(20000, step: 500);
      expect(says('In use elsewhere'), findsOneWidget);
      expect(s.fake.of<Open>(), hasLength(1));
      // Only he can do that.
      await tester.tap(find.byType(HomePicture));
      await s.run(100, step: 50);
      expect(s.fake.of<Open>().last.look, isFalse);
    });

    testWidgets('says of one that does not answer when it was used, and tries again only when it is touched', (tester) async {
      final s = await _home(tester, there: false);
      await s.emit(const LinkChanged('home', LinkState.lost));
      await s.run(500, step: 50);
      expect(says('Not reachable, used 12 minutes ago'), findsOneWidget);
      expect(find.widgetWithText(WideKey, 'Try again'), findsOneWidget);
      s.fake.sent.clear();
      await tester.tap(says('Try again'));
      await s.run(100, step: 50);
      expect(s.fake.of<Open>().single.look, isTrue);
      expect(s.outside, isTrue);
    });

    testWidgets('keeps the last picture of a computer that has gone, in the dark', (tester) async {
      final s = await _home(tester);
      await s.emit(const LinkChanged('home', LinkState.lost));
      await s.run(700, step: 50);
      expect((s.container.read(lampProvider).value, s.container.read(stillProvider).id), (null, 'home'));
      expect(s.container.read(stillProvider).image.value, isNotNull);
      expect(says('Connection lost'), findsOneWidget);
    });

    testWidgets('leaves the start alone when a computer is opened by itself', (tester) async {
      final s = await _home(tester, more: const {'start_with': 'office'}, there: false);
      expect(s.fake.of<Open>().map((o) => (o.id, o.look)), [('office', false)]);
      expect(find.byType(SessionScreen), findsOneWidget);
    });
  });

  group('a touch', () {
    testWidgets('on the picture goes into the session, and the picture does not move by a point', (tester) async {
      final s = await _home(tester);
      await tester.tap(find.byType(HomePicture));
      await s.still('in');
      expect(s.inside, isTrue);
      expect(s.fake.of<Open>().map((o) => o.look), [true, false]);
      expect(s.fake.of<Leave>(), isEmpty);
      // The microphone opens when everything was told again, as the settings want it.
      expect(s.fake.of<Listen>(), isEmpty);
      await _answers(s);
      expect(s.fake.of<Listen>().single.on, isTrue);
    });

    testWidgets('on the name goes in as well', (tester) async {
      final s = await _home(tester);
      await tester.tap(says('Home PC'));
      await s.run(900, step: 50);
      expect(s.inside, isTrue);
    });

    testWidgets('on another computer lets it grow out of its small screen', (tester) async {
      final s = await _home(tester);
      await tester.tap(says('Office'));
      await s.run(120);
      expect(s.fake.of<Open>().last.fields, {'id': 'office'});
      expect(s.session!.device.id, 'office');
      expect(find.byType(Home), findsOneWidget);
      await s.run(900);
      expect(s.inside, isTrue);
      // It comes back as the first one, because it answered.
      await _answers(s, 'office');
      await tester.binding.handlePopRoute();
      await s.run(900);
      expect(s.outside, isTrue);
      expect(tester.getTopLeft(says('Office')).dy, lessThan(tester.getTopLeft(says('Home PC')).dy));
    });

    testWidgets('on another one asks first while the open one works', (tester) async {
      final s = await _home(tester);
      await s.emit(const PhaseChanged(Phase.acting));
      await tester.tap(says('Office'));
      await s.run(500, step: 50);
      expect(tells('still working on Home PC'), findsOneWidget);
      expect(s.fake.of<Open>(), hasLength(1));
      await tester.tap(says('Stay'));
      await s.run(500, step: 50);
      expect((s.fake.of<Open>().length, s.outside), (1, true));
    });

    testWidgets('that lasts opens the page of the computer', (tester) async {
      final s = await _home(tester);
      final g = await tester.startGesture(tester.getCenter(find.byType(HomePicture)));
      await s.run(900, step: 50);
      await g.up();
      await s.run(600, step: 50);
      expect(find.byType(DeviceScreen), findsOneWidget);
      expect(s.fake.of<Open>(), hasLength(1));
    });

    testWidgets('on the sign of the keyboard goes in and writes', (tester) async {
      final s = await _home(tester);
      await tester.tap(find.byKey(const ValueKey('write')));
      await s.run(900, step: 50);
      expect((s.inside, s.session!.typing), (true, true));
    });
  });

  group('a finger on the bar', () {
    testWidgets('is heard from the first moment, and the bar stays under it until it goes', (tester) async {
      final s = await _home(tester), bar = find.byType(TalkBar).first, at = tester.getRect(bar);
      s.fake.sent.clear();
      final g = await tester.startGesture(tester.getCenter(says('Talk to Home PC')));
      await tester.pump();
      expect(s.fake.sent.map((c) => c.name), containsAllInOrder(['open', 'talk']));
      await s.run(900);
      expect(find.byType(SessionScreen), findsOneWidget);
      expect(find.byType(Home), findsOneWidget);
      expect(says('Release to send'), findsWidgets);
      expect(tester.getRect(find.byType(TalkBar).last), at);
      await g.up();
      await s.run(500);
      expect(s.fake.of<Talk>().map((t) => t.down), [true, false]);
      expect(s.inside, isTrue);
    });

    testWidgets('that goes far away throws the words away', (tester) async {
      final s = await _home(tester);
      final g = await tester.startGesture(tester.getCenter(says('Talk to Home PC')));
      await s.run(400);
      // To the side where the cross is.
      await g.moveBy(const Offset(-200, 0));
      await s.run(50);
      expect(s.fake.of<Stop>(), isEmpty);
      await g.up();
      await s.run(500);
      expect(s.fake.of<Stop>(), hasLength(1));
      expect(s.fake.of<Talk>().map((t) => t.down), [true, false]);
    });

    testWidgets('that only touches it opens the microphone for good', (tester) async {
      final s = await _home(tester);
      await tester.tap(says('Talk to Home PC'));
      await s.run(900, step: 50);
      await _answers(s);
      expect(s.inside, isTrue);
      expect(s.fake.of<Listen>().last.on, isTrue);
    });
  });

  group('back', () {
    testWidgets('leads home, where the work can be watched, and nothing listens', (tester) async {
      final s = await _home(tester);
      await tester.tap(find.byType(HomePicture));
      await s.run(900, step: 50);
      await _answers(s);
      await s.emit(const PhaseChanged(Phase.acting));
      await tester.binding.handlePopRoute();
      await s.run(900, step: 50);
      expect(s.outside, isTrue);
      expect((s.session!.glance, s.fake.of<Leave>().length, s.fake.of<Stop>().length), (true, 0, 0));
      expect(s.fake.of<Listen>().last.on, isFalse);
      expect(says('Working'), findsOneWidget);
    });

    testWidgets('leaves the picture where it is, by the point', (tester) async {
      final s = await _home(tester);
      await tester.tap(find.byType(HomePicture));
      await s.run(900, step: 50);
      await _answers(s);
      await s.still('in the session');
      await tester.binding.handlePopRoute();
      await s.still('back');
      expect(s.outside, isTrue);
    });

    testWidgets('and in again before it has gone leaves one page of each', (tester) async {
      final s = await _home(tester);
      for (var i = 0; i < 3; i++) {
        await tester.tap(find.byType(HomePicture).last, warnIfMissed: false);
        await s.run(150);
        s.container.read(sessionProvider.notifier).glance();
        await s.run(150);
      }
      await s.run(900);
      expect(s.outside, isTrue);
      expect(find.byType(Home), findsOneWidget);
    });

    testWidgets('after "Disconnect" home stays dark until somebody opens it', (tester) async {
      final s = await _home(tester);
      await tester.tap(find.byType(HomePicture));
      await s.run(900, step: 50);
      s.container.read(sessionProvider.notifier).leave();
      await s.run(900, step: 50);
      expect(s.outside, isTrue);
      s.fake.sent.clear();
      await tester.tap(find.bySemanticsLabel('Settings'));
      await s.run(700, step: 50);
      await tester.binding.handlePopRoute();
      await s.run(20000, step: 500);
      expect(s.fake.of<Open>(), isEmpty);
      expect(says('Used 12 minutes ago'), findsOneWidget);
      await tester.tap(find.byType(HomePicture));
      await s.run(100, step: 50);
      expect(s.fake.of<Open>().single.look, isFalse);
    });
  });

  group('home', () {
    testWidgets('has the last request, and the one that runs now', (tester) async {
      final s = await _home(tester);
      await s.emit(HistoryRead('home', [Past(at: film.subtract(const Duration(hours: 2)).millisecondsSinceEpoch, asked: 'Good night', said: 'Good night.')]));
      await s.run(300, step: 50);
      expect((says('Good night').evaluate().length, says('2 hours ago').evaluate().length), (1, 1));
      await s.emit(const Requested(9, 'Turn off Bluetooth'));
      await s.run(300, step: 50);
      expect((says('Turn off Bluetooth').evaluate().length, says('just now').evaluate().length), (1, 1));
    });

    testWidgets('offers to be controlled only where that is possible, and a first code when it is switched on', (tester) async {
      final s = await _home(tester, host: const HostState(possible: false));
      expect(tells('Control this'), findsNothing);
      await s.emit(const HostChanged(HostState()));
      await s.run(300, step: 50);
      await tester.tap(tells('Control this'));
      await s.run(700, step: 50);
      expect(s.fake.of<SetHost>().single.on, isTrue);
      expect(find.byType(ShowCode), findsOneWidget);
    });

    testWidgets('without a computer has a place for the first one', (tester) async {
      final s = await _home(tester, devices: const [], there: false);
      expect(find.byType(EmptyScreen), findsOneWidget);
      expect(find.byType(HomePicture), findsNothing);
      await tester.tap(find.byType(EmptyScreen));
      await s.run(700, step: 50);
      expect(find.byType(EnterCode), findsOneWidget);
    });

    testWidgets('of a computer that may only be watched has no place to talk', (tester) async {
      final s = await _home(tester, there: false);
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: true)));
      await s.emit(const PhaseChanged(Phase.idle));
      await s.run(500, step: 50);
      expect(says('On, view only'), findsOneWidget);
      expect(find.ancestor(of: says('Watch Home PC'), matching: find.byType(WideKey)), findsOneWidget);
      expect(find.byType(SideKey), findsNothing);
    });

    testWidgets('without a key for the voice writes instead', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready(states: const {'fish': KeyState.none}));
      await s.run(500, step: 50);
      await tester.tap(says('Write to Home PC'));
      await s.run(900, step: 50);
      expect((s.inside, s.session!.typing, s.fake.of<Talk>().length), (true, true, 0));
    });

    testWidgets('with calm motion fades and does not fly', (tester) async {
      final s = await _home(tester, calm: true);
      await tester.tap(says('Office'));
      await s.run(100);
      expect(find.byType(CustomPaint).evaluate().where((e) => '${(e.widget as CustomPaint).painter.runtimeType}' == '_FlightPainter'), isEmpty);
      await s.run(300);
      expect(s.inside, isTrue);
    });
  });
}
