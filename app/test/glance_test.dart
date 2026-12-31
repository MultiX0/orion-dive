import 'dart:ui' show AppLifecycleState;

import 'package:flutter/widgets.dart' show Size;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/state.dart';
import 'package:orion_dive/demo/scripted_core.dart';
import 'package:orion_dive/features/session/session_state.dart';

import 'helpers/stage.dart';

/// Home looks at the computer that was used last, before anybody has gone into its session.
void main() {
  late FakeCore core;
  late ProviderContainer box;
  SessionState now() => box.read(sessionProvider)!;
  SessionNotifier session() => box.read(sessionProvider.notifier);

  void there([LinkState link = LinkState.direct]) => [LinkChanged('home', link, 9), const MachineOpened(machine), const PhaseChanged(Phase.idle)].forEach(core.emit);

  void run(String name, Future<void> Function(WidgetTester tester) test, {Ready? r}) => testWidgets(name, (tester) async {
    core = FakeCore();
    box = ProviderContainer(retry: (_, _) => null, overrides: [coreProvider.overrideWithValue(core)]);
    box.listen(sessionProvider, (_, _) {});
    box.listen(appProvider, (_, _) {});
    box.read(liveProvider);
    core.emit(r ?? ready());
    await test(tester);
    box.dispose();
    core.close();
  });

  run('looking opens the device, but nobody is heard', (_) async {
    session().look(home());
    expect(core.of<Open>().map((o) => o.fields), [
      {'id': 'home', 'look': true},
    ]);
    there();
    expect((now().glance, now().connected, core.of<Listen>().length), (true, true, 0));
    // One that opens all the same is closed at once.
    core.emit(const ListeningChanged(true, false));
    expect((now().listening, core.of<Listen>().single.on), (false, false));
  });

  run('a small picture is enough for it, a few times a second', (_) async {
    session().look(home());
    there();
    session().show(const Size(1746, 982), 'sharp');
    expect(core.of<Watch>().last.fields, {'on': true, 'w': 1280, 'h': 720, 'fps': 10});
    session()
      ..open(home())
      ..show(const Size(1746, 982), 'sharp');
    expect(core.of<Watch>().last.fields, {'on': true, 'w': 1746, 'h': 982, 'fps': 30});
  });

  run('going in keeps the connection, says so to the core, and the microphone opens when everything was told again', (_) async {
    session().look(home());
    there();
    core.sent.clear();
    session().open(home());
    expect((now().glance, now().connected, now().reached), (false, true, true));
    expect(core.of<Open>().map((o) => o.fields), [
      {'id': 'home'},
    ]);
    expect((core.of<Leave>().length, core.of<Listen>().length), (0, 0));
    there();
    expect(core.of<Listen>().single.on, isTrue);
  });

  run('going in with the finger on the bar talks from the first moment', (_) async {
    session().look(home());
    there();
    core.sent.clear();
    session()
      ..open(home())
      ..talk(down: true);
    expect(core.sent.map((c) => c.name), ['open', 'talk']);
  });

  run('coming back looks again: the work goes on, and nothing listens', (_) async {
    session().open(home());
    there();
    session()
      ..listen(true)
      ..talk(down: true);
    core.emit(const PhaseChanged(Phase.acting));
    core.sent.clear();
    session().glance();
    expect((now().glance, now().listening, now().busy, now().connected), (true, false, true, true));
    expect(core.sent.map((c) => (c.name, c.fields['on'] ?? c.fields['down'])), [('talk', false), ('listen', false)]);
    // Nothing opens the microphone again by itself.
    there(LinkState.relay);
    expect(core.of<Listen>(), hasLength(1));
  });

  run('coming back puts away the hands, the keyboard and a mode that waits for a yes', (_) async {
    session().open(home());
    there();
    session().setHands(true);
    session().glance();
    expect(now().hands, isFalse);
    session()
      ..open(home())
      ..setTyping(true)
      ..want(Mode.full)
      ..glance();
    expect((now().typing, now().wanted), (false, null));
  });

  run('one that is in use elsewhere is only tried again when home asks for it', (_) async {
    session().look(home());
    there();
    core.emit(const LinkChanged('home', LinkState.closed));
    core.sent.clear();
    expect(now().link, LinkState.closed);
    session().look(home());
    expect(core.of<Open>().single.look, isTrue);
    expect((now().glance, now().link), (true, LinkState.connecting));
    // It is there now, and looking twice changes nothing.
    there();
    core.sent.clear();
    session().look(home());
    expect(core.sent, isEmpty);
  });

  run('one that is in use elsewhere is taken over by going in', (_) async {
    session().look(home());
    core.emit(const LinkChanged('home', LinkState.closed));
    core.sent.clear();
    session().open(home());
    expect(core.of<Open>().single.look, isFalse);
    expect((now().glance, now().link), (false, LinkState.connecting));
  });

  run('looking never takes the place of a session', (_) async {
    session().open(home());
    there();
    core.sent.clear();
    session().look(const Device(id: 'office', name: 'Office', os: Os.windows));
    expect((core.sent.length, now().device.id, now().glance), (0, 'home', false));
  });

  run('remembers that the user has disconnected, but not that home has let go by itself', (_) async {
    session().look(home());
    session().leave(soon: true);
    expect(session().left, isFalse);
    session().look(home());
    session().leave();
    expect((session().left, box.read(sessionProvider)), (true, null));
    session().open(home());
    expect(session().left, isFalse);
  });

  run('behind a hidden window there is no picture and still no microphone', (tester) async {
    session().look(home());
    there();
    session().show(const Size(388, 243), 'auto');
    core.sent.clear();
    await setWindow(tester, AppLifecycleState.paused);
    session().awake(false);
    expect(core.of<Watch>().single.on, isFalse);
    await setWindow(tester, AppLifecycleState.resumed);
    session().awake(true);
    expect((core.of<Watch>().last.on, core.of<Listen>().length), (true, 0));
  });

  testWidgets('the computer of the demonstration tells everything again to whoever goes in', (tester) async {
    final demo = ScriptedCore();
    final told = <CoreEvent>[];
    demo.events.listen(told.add);
    await tester.pump(const Duration(seconds: 1));
    final id = told.whereType<Ready>().single.devices.first.id;
    demo.send(Open(id, look: true));
    await tester.pump(const Duration(seconds: 3));
    told.clear();
    demo.send(Open(id));
    await tester.pump();
    // Not a new connection, but the one that is there.
    expect((told.whereType<LinkChanged>().single.state, told.whereType<MachineOpened>().length), (LinkState.relay, 1));
    demo.close();
    await tester.pump(const Duration(seconds: 10));
  });
}
