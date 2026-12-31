import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/state.dart';
import 'package:orion_dive/features/session/session_state.dart';

import 'helpers/stage.dart';

/// What the core says, and what the session screen is told to show.
void main() {
  late FakeCore core;
  late ProviderContainer box;
  SessionState now() => box.read(sessionProvider)!;
  SessionNotifier session() => box.read(sessionProvider.notifier);
  void on(List<CoreEvent> events) => events.forEach(core.emit);

  /// A device is open and connected. Inside of a widget test, because only there the time stands still.
  void run(String name, Future<void> Function(WidgetTester tester) test, {Ready? r}) => testWidgets(name, (tester) async {
    core = FakeCore();
    box = ProviderContainer(retry: (_, _) => null, overrides: [coreProvider.overrideWithValue(core)]);
    box.listen(sessionProvider, (_, _) {});
    box.listen(appProvider, (_, _) {});
    box.read(liveProvider);
    core.emit(r ?? ready());
    session().open(home());
    on([const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine), const PhaseChanged(Phase.idle)]);
    await test(tester);
    box.dispose();
    core.close();
  });

  const did = Did(Step(Deed.press, name: 'Save'));

  group('what the user says', () {
    run('is one line for as long as it goes on, and settles from its beginning', (_) async {
      core.emit(const Heard('Turn of', 0, false));
      final first = now().said!;
      expect((first.who, first.text, first.settled, first.ended), (Speaker.user, 'Turn of', 0, false));
      core.emit(const Heard('Turn off the light', 8, false));
      expect((now().said!.key, now().said!.settled), (first.key, 8));
      core.emit(const Heard('Turn off the light', 18, true));
      expect((now().said!.key, now().said!.settled, now().said!.ended), (first.key, 18, true));
      core.emit(const Heard('And', 0, false));
      expect(now().said!.key, isNot(first.key));
    });

    run('settles by characters, also when some of them take two units', (_) async {
      core.emit(const Heard('\u{1F44D} fine', 1, false));
      expect(now().said!.settled, 2);
    });

    run('goes away when the recogniser takes it back, but nothing else does', (_) async {
      on([const Heard('Hm', 0, false), const Heard('', 0, false)]);
      expect(now().said, isNull);
      on([const Say(1, 'Done.', true), const Heard('', 0, false)]);
      expect(now().said!.text, 'Done.');
    });

    run('that is written is sent once, without spaces around it, and never empty', (_) async {
      session()
        ..ask('  ')
        ..ask(' Open Files ');
      expect(core.of<Ask>().map((a) => a.text), ['Open Files']);
      expect((now().said!.who, now().said!.text), (Speaker.user, 'Open Files'));
      session().askAgain();
      expect(core.of<Ask>(), hasLength(2));
    });
  });

  group('an answer', () {
    run('is one text, however many pieces it comes in', (_) async {
      on([const Say(1, 'It is ', false), const Say(1, '63.5 degrees.', false)]);
      expect((now().said!.text, now().said!.ended), ('It is 63.5 degrees.', false));
      core.emit(const Say(1, '', true));
      expect((now().said!.text, now().said!.ended), ('It is 63.5 degrees.', true));
    });

    run('without a word is nothing', (_) async {
      core.emit(const Say(4, '', false));
      expect(now().said, isNull);
    });

    run('that follows another one waits until the voice comes to it', (tester) async {
      on([
        const Heard('Open it', 7, true),
        const Say(1, 'I open the folder.', true),
        const Spoken(1, 6),
        did,
        const Say(2, 'It is ', false),
        const Say(2, 'open.', true),
      ]);
      await tester.pump(const Duration(seconds: 2));
      expect(now().said!.text, 'I open the folder.');
      core.emit(const Spoken(1, 18, true));
      await tester.pump(const Duration(milliseconds: 100));
      core.emit(const Spoken(2, 2));
      expect((now().said!.text, now().said!.ended), ('It is open.', true));
      await tester.pump(const Duration(seconds: 5));
      // The step in between has been overtaken and does not come back.
      expect(now().said!.text, 'It is open.');
    });

    run('that follows another one is shown at once where no voice speaks', (_) async {
      session().ask('Open it');
      on([const Say(1, 'I open the folder.', true), did, const Say(2, 'It is open.', true)]);
      expect(now().said!.text, 'It is open.');
    });

    run('does not wait for ever for a voice that does not come', (tester) async {
      on([const Heard('Open it', 7, true), const Say(1, 'I open the folder.', true), did, const Say(2, 'It is open.', true)]);
      expect(now().said!.text, 'I open the folder.');
      await tester.pump(const Duration(milliseconds: 2600));
      expect(now().said!.who, Speaker.deed);
      await tester.pump(const Duration(milliseconds: 2600));
      expect(now().said!.text, 'It is open.');
    });

    run('gives way to what the user says, and what waited behind it is gone', (tester) async {
      on([const Heard('Open it', 7, true), const Say(1, 'I open the folder.', true), const Spoken(1, 3), const Say(2, 'It is open.', true)]);
      core.emit(const Heard('No, the other', 0, false));
      expect(now().said!.text, 'No, the other');
      core.emit(const Spoken(1, 3, true));
      await tester.pump(const Duration(seconds: 3));
      expect(now().said!.text, 'No, the other');
    });
  });

  group('a step', () {
    run('waits until the voice is through with its sentence', (tester) async {
      on([const Heard('Bluetooth off', 13, true), const Say(1, 'I turn Bluetooth off.', true), const Spoken(1, 6), did]);
      expect(now().said!.who, Speaker.orion);
      core.emit(const Spoken(1, 21));
      await tester.pump(const Duration(milliseconds: 600));
      expect((now().said!.who, now().said!.step!.name), (Speaker.deed, 'Save'));
    });

    run('does not wait where no voice speaks', r: ready(keys: false), (_) async {
      on([const Heard('Bluetooth off', 13, true), const Say(1, 'I turn Bluetooth off.', true), did]);
      expect(now().said!.who, Speaker.deed);
    });

    run('does not wait when the request was typed and nobody listens', (_) async {
      session().ask('Turn Bluetooth off');
      on([const Say(1, 'I turn Bluetooth off.', true), did]);
      expect(now().said!.who, Speaker.deed);
    });

    run('that is about to switch the computer off explains why it is gone', (_) async {
      on([const Did(Step(Deed.power, name: 'restart')), const LinkChanged('home', LinkState.off)]);
      expect((now().link, now().order), (LinkState.off, 'restart'));
      core.emit(const LinkChanged('home', LinkState.direct, 9));
      expect(now().order, '');
    });

    run('that changes nothing is not worth a line', (_) async {
      on([
        for (final d in [Deed.look, Deed.wait, Deed.move, Deed.ask]) Did(Step(d, name: 'x')),
        const Did(Step(Deed.click)),
      ]);
      expect(now().said, isNull);
      core.emit(const Did(Step(Deed.click, ok: false)));
      expect(now().said!.step!.ok, isFalse);
    });

    run('of a command keeps its output', (_) async {
      core.emit(const Did(Step(Deed.run, name: 'du -sh', detail: 'exit 0\n<output>\n18G\t.\n</output>')));
      expect(now().said!.text, '18G\t.');
    });
  });

  group('values', () {
    ValueRead value(String label, double n) => ValueRead(Figure(label, n));

    run('stay until the next request brings something of its own', (_) async {
      on([value('a', 1), value('b', 2), const PhaseChanged(Phase.done), const Heard('Next', 4, true), const PhaseChanged(Phase.thinking)]);
      expect(now().figures.map((f) => f.label), ['a', 'b']);
      core.emit(value('c', 3));
      expect(now().figures.map((f) => f.label), ['c']);
      on([const Heard('And now', 7, true), const Say(9, 'Nothing.', true)]);
      expect(now().figures, isEmpty);
    });

    run('of the same kind replace each other, and a fifth one takes the place of the first', (_) async {
      on([value('a', 1), value('b', 2), value('a', 3)]);
      expect(now().figures.map((f) => (f.label, f.number)), [('b', 2), ('a', 3)]);
      on([value('c', 1), value('d', 1), value('e', 1)]);
      expect(now().figures.map((f) => f.label), ['a', 'c', 'd', 'e']);
    });
  });

  group('a question', () {
    const confirm = Confirm(Question(7, Deed.power, name: 'shutdown'));

    run('is answered once, and only the one that was seen', (_) async {
      on([const PhaseChanged(Phase.asking), confirm]);
      session()
        ..answer(confirm.question, yes: true)
        ..answer(confirm.question, yes: true);
      expect(core.of<Answer>().map((a) => (a.id, a.yes)), [(7, true)]);
      expect(now().question, isNull);
      core.emit(const Confirm(Question(8, Deed.power, name: 'shutdown')));
      session().answer(confirm.question, yes: true);
      expect((core.of<Answer>().length, now().question!.id), (1, 8));
    });

    // The core tells everything again when the open device is opened, and the question last.
    run('that waits is there again after a new try to connect', (_) async {
      on([const PhaseChanged(Phase.asking), confirm, const LinkChanged('home', LinkState.closed)]);
      session().openAgain();
      on([
        const LinkChanged('home', LinkState.direct, 9),
        const ModeChanged('home', Mode.careful),
        const MachineOpened(machine),
        const PhaseChanged(Phase.asking),
        confirm,
      ]);
      expect((now().question, now().phase, now().mode), (confirm.question, Phase.asking, Mode.careful));
      session().answer(confirm.question, yes: true);
      expect(core.of<Answer>().single.id, 7);
    });

    run('goes when it was answered elsewhere, and not when another one was', (_) async {
      on([const PhaseChanged(Phase.asking), confirm, const Settled(6, true)]);
      expect(now().question, isNotNull);
      core.emit(const Settled(7, false));
      expect(now().question, isNull);
    });

    run('goes with the task that asked it, and with the connection', (_) async {
      on([const PhaseChanged(Phase.asking), confirm, const PhaseChanged(Phase.idle)]);
      expect(now().question, isNull);
      on([const PhaseChanged(Phase.asking), confirm, const LinkChanged('home', LinkState.closed)]);
      expect((now().question, now().phase, now().busy), (null, Phase.idle, false));
    });

    run('takes the place of what is being typed', (_) async {
      session().setTyping(true);
      core.emit(confirm);
      expect(now().typing, isFalse);
    });

    run('that is told again is the same one, and still waits for the finger', (_) async {
      Confirm touch(int id) => Confirm(Question(id, Deed.power, name: 'shutdown', touch: true));
      on([const PhaseChanged(Phase.asking), touch(7), const TouchNeeded(7), touch(7)]);
      expect(now().finger, isTrue);
      core.emit(touch(8));
      expect((now().question!.id, now().finger), (8, false));
    });
  });

  group('the mode', () {
    run('begins as it is kept, and full access ends with the connection', (_) async {
      expect(now().mode, Mode.ask);
      on([const ModeChanged('home', Mode.full), const ModeChanged('other', Mode.look)]);
      expect(now().mode, Mode.full);
      on([
        DevicesChanged([home().copy(mode: Mode.careful)]),
      ]);
      expect(now().mode, Mode.full);
      on([const LinkChanged('home', LinkState.lost)]);
      expect(now().mode, Mode.full);
      on([const LinkChanged('home', LinkState.closed)]);
      expect(now().mode, Mode.careful);
    });

    run('that was asked for aloud is only an offer', (_) async {
      session().setTyping(true);
      core.emit(const ModeChanged('home', Mode.ask, Mode.full));
      expect((now().mode, now().wanted, now().typing), (Mode.ask, Mode.full, false));
      core.emit(const LinkChanged('home', LinkState.off));
      expect(now().wanted, isNull);
      // The page from which it is chosen may be older than the news.
      session().want(Mode.full);
      expect(now().wanted, isNull);
    });

    run('is shown at once when it is chosen', (_) async {
      session()
        ..want(Mode.full)
        ..setMode(Mode.full);
      expect((now().mode, now().wanted), (Mode.full, null));
      expect(core.of<SetMode>().map((c) => (c.id, c.mode)), [('home', Mode.full)]);
    });
  });

  group('stop', () {
    run('is sent at once and takes the question away before the host answers', (_) async {
      on([const PhaseChanged(Phase.asking), const Confirm(Question(1, Deed.press))]);
      session().stop();
      expect(core.sent.last, isA<Stop>());
      expect(now().question, isNull);
    });

    run('shows that it was not the end of the work', (tester) async {
      on([const Heard('Open it', 7, true), const PhaseChanged(Phase.acting)]);
      session().stop();
      core.emit(const PhaseChanged(Phase.done));
      expect((now().phase, now().stopped), (Phase.done, true));
      await tester.pump(const Duration(seconds: 5));
      expect((now().phase, now().stopped), (Phase.idle, false));
    });

    run('without anything to stop leaves no trace', (_) async {
      session().stop();
      expect(now().stopped, isFalse);
    });

    run('takes back words that were not certain yet, and the task still counts as stopped', (_) async {
      on([const PhaseChanged(Phase.acting), const ListeningChanged(true, true), const Heard('And open', 0, false), const ListeningChanged(true, false)]);
      session().stop();
      expect(now().said, isNull);
      // The core still tells how the sentence has ended, but nobody carries it out.
      on([const Heard('And open Files', 14, true), const PhaseChanged(Phase.done)]);
      expect((now().said, now().stopped), (null, true));
    });

    run('does not hide words with which the computer begins after all, nor a sentence that goes on', (_) async {
      on([const ListeningChanged(true, true), const Heard('Open', 0, false), const ListeningChanged(true, false)]);
      session().stop();
      on([const Heard('Open Files', 10, true), const PhaseChanged(Phase.thinking)]);
      expect((now().said!.text, now().said!.ended, now().aloud), ('Open Files', true, true));
      on([const PhaseChanged(Phase.done), const ListeningChanged(true, true), const Heard('And', 0, false)]);
      session().stop();
      core.emit(const Heard('And then close', 0, false));
      expect(now().said!.text, 'And then close');
      // A new one has nothing to do with the stop before it.
      on([const ListeningChanged(true, false), const ListeningChanged(true, true), const Heard('And then close it', 17, true)]);
      expect((now().said!.text, now().said!.ended), ('And then close it', true));
    });

    run('does not put the words it took back in the place of what is typed next', (_) async {
      on([const ListeningChanged(true, true), const Heard('Open', 0, false), const ListeningChanged(true, false)]);
      session().stop();
      core.emit(const Heard('Open Files', 10, true));
      session().ask('Play some music');
      core.emit(const PhaseChanged(Phase.thinking));
      expect((now().said!.text, now().aloud), ('Play some music', false));
    });

    run('also stops a step that was waiting for the voice', (tester) async {
      on([const Heard('Bluetooth off', 13, true), const Say(1, 'I turn Bluetooth off.', true), const Spoken(1, 6), did]);
      session().stop();
      core.emit(const Spoken(1, 21));
      await tester.pump(const Duration(seconds: 1));
      expect(now().said!.who, Speaker.orion);
    });
  });

  group('the state', () {
    run('is "Done" for a moment, unless something new begins', (tester) async {
      core.emit(const PhaseChanged(Phase.done));
      await tester.pump(const Duration(seconds: 3));
      expect(now().phase, Phase.done);
      await tester.pump(const Duration(seconds: 2));
      expect(now().phase, Phase.idle);
      on([const PhaseChanged(Phase.done), const PhaseChanged(Phase.thinking)]);
      await tester.pump(const Duration(seconds: 5));
      expect(now().phase, Phase.thinking);
    });

    run('forgets a noise that never became words', (tester) async {
      on([const ListeningChanged(true, true), const Heard('Hm', 0, false), const ListeningChanged(true, false)]);
      expect(now().said!.text, 'Hm');
      await tester.pump(const Duration(seconds: 5));
      expect(now().said, isNull);
      on([const ListeningChanged(true, true), const Heard('Open it', 7, true), const ListeningChanged(true, false)]);
      await tester.pump(const Duration(seconds: 5));
      expect(now().said!.text, 'Open it');
    });

    run('of another device is not ours', (_) async {
      core.emit(const LinkChanged('office', LinkState.closed));
      expect(now().link, LinkState.direct);
    });

    run('keeps its work through a short break, and loses it when the connection is closed', (_) async {
      on([const PhaseChanged(Phase.acting), const LinkChanged('home', LinkState.lost)]);
      expect((now().busy, now().connected), (true, false));
      core.emit(const LinkChanged('home', LinkState.refused));
      expect((now().busy, now().listening), (false, false));
    });

    run('shows the troubles of this session and leaves the others to their own pages', (_) async {
      on([const Troubled(Fault(Place.pair, Trouble.wrongCode)), const Troubled(Fault(Place.host, Trouble.other)), const Troubled(Fault(Place.key, Trouble.notStored))]);
      expect(now().said, isNull);
      expect(box.read(appProvider).unsaved, isTrue);
      core.emit(const Troubled(Fault(Place.host, Trouble.machine)));
      expect(now().said!.fault!.place, Place.host);
      core.emit(const Troubled(Fault(Place.model, Trouble.noCredit)));
      expect(now().said!.fault!.what, Trouble.noCredit);
    });
  });

  group('the session', () {
    run('takes the hands and the field with it when it ends, and a short break does not', (_) async {
      for (final link in [LinkState.lost, LinkState.off, LinkState.refused, LinkState.closed]) {
        final stays = link == LinkState.lost;
        for (final hands in [true, false]) {
          hands ? session().setHands(true) : session().setTyping(true);
          core.emit(LinkChanged('home', link));
          expect((now().hands, now().typing), (hands && stays, !hands && stays), reason: '$link');
          core.emit(const LinkChanged('home', LinkState.direct, 9));
          session().setHands(false);
        }
      }
    });

    run('knows for how long the picture is old', (_) async {
      const locked = SightChanged('home', Sight.locked);
      core.emit(const SightChanged('office', Sight.asks));
      expect(now().sight, Sight.clear);
      core.emit(locked);
      // The core says it once. After a break it still holds, and also when the computer wakes up again.
      for (final link in [LinkState.lost, LinkState.off, LinkState.direct]) {
        core.emit(LinkChanged('home', link));
        expect(now().sight, Sight.locked, reason: '$link');
      }
      core.emit(const SightChanged('home', Sight.clear));
      expect(now().sight, Sight.clear);
      // A new connection and another device begin without it.
      on([locked, const LinkChanged('home', LinkState.closed)]);
      session().openAgain();
      expect(now().sight, Sight.clear);
      on([const LinkChanged('home', LinkState.direct, 9), locked]);
      session().open(const Device(id: 'office', name: 'Office', os: Os.windows));
      core.emit(locked);
      expect(now().sight, Sight.clear);
    });

    run('takes nothing from the hands while the picture is old but the end of what they hold', (_) async {
      session().setHands(true);
      core.emit(const SightChanged('home', Sight.asks));
      core.sent.clear();
      for (final h in [Hand.move(0.5, 0.5), Hand.down(0.5, 0.5), Hand.scroll(0.5, 0.5, 0, 1), Hand.text('a'), Hand.key('enter'), Hand.up(0.5, 0.5)]) {
        session().hand(h);
      }
      expect(core.hands.map((h) => h['kind']), ['up']);
      core.emit(const SightChanged('home', Sight.clear));
      session().hand(Hand.text('a'));
      expect(core.hands.last['kind'], 'text');
    });

    run('with somebody who may only watch from now on takes the hands away', (_) async {
      session().setHands(true);
      core.emit(const MachineOpened(Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: true)));
      expect(now().hands, isFalse);
    });

    run('with another device begins with nothing of the one before', (_) async {
      const office = Device(id: 'office', name: 'Office', os: Os.windows), question = Question(7, Deed.power, name: 'shutdown');
      session().open(office);
      final live = box.read(liveProvider),
          all = [
            const MachineOpened(machine),
            const PhaseChanged(Phase.asking),
            const Say(3, 'It is open.', true),
            const Did(Step(Deed.open, name: 'Files')),
            const ValueRead(Figure('memory', 11)),
            const Confirm(question),
            const PointerMoved(0.5, 0.5),
          ];
      // On its way when the change was ordered.
      on(all);
      expect(now(), const SessionState(device: office));
      expect(live.pointer.value, isNull);
      on([const LinkChanged('office', LinkState.direct, 9), ...all]);
      expect((now().question, now().phase, now().machine, now().figures.length), (question, Phase.asking, machine, 1));
      expect(live.pointer.value, const Offset(0.5, 0.5));
    });
  });

  group('the microphone', () {
    run('opens for nobody once the session has ended, and with the next connection', (_) async {
      for (final link in [LinkState.off, LinkState.refused, LinkState.closed]) {
        core.emit(LinkChanged('home', link));
        core.sent.clear();
        session().listen(true);
        expect((core.of<Listen>().where((l) => l.on).length, now().listening), (0, false), reason: '$link');
        on([const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine)]);
        expect(core.of<Listen>().last.on, isTrue, reason: '$link');
      }
    });

    run('that is open only after the last one who could hear it has gone is closed again', (_) async {
      // It was ordered with the connection, and takes a moment.
      core.emit(const LinkChanged('home', LinkState.closed));
      core.sent.clear();
      core.emit(const ListeningChanged(true, false));
      expect((core.of<Listen>().single.on, now().listening), (false, false));
    });

    run('closes when this device may only watch from now on', (_) async {
      core.emit(const ListeningChanged(true, false));
      core.sent.clear();
      core.emit(const MachineOpened(Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: true)));
      expect((core.of<Listen>().single.on, now().listening), (false, false));
    });

    run('rests while the own hands are on the other screen, where nothing shows that it is open', (_) async {
      core.emit(const ListeningChanged(true, false));
      for (final end in <void Function()>[
        () => session().setHands(false),
        () => core.emit(const Confirm(Question(7, Deed.press, name: 'Save'))),
        () => core.emit(const ModeChanged('home', Mode.ask, Mode.auto)),
      ]) {
        core.sent.clear();
        session().setHands(true);
        expect((core.of<Listen>().single.on, now().listening), (false, false));
        core.emit(const ListeningChanged(false, false));
        // Not with a new connection either, nor when the window is seen again.
        on([const LinkChanged('home', LinkState.lost), const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine)]);
        session()
          ..awake(false)
          ..awake(true);
        expect(core.of<Listen>().where((l) => l.on), isEmpty);
        end();
        expect((core.of<Listen>().last.on, now().hands), (true, false));
        core.emit(const ListeningChanged(true, false));
      }
      // It stays closed for somebody who has closed it himself.
      session().listen(false);
      core.sent.clear();
      session()
        ..setHands(true)
        ..setHands(false);
      expect(core.of<Listen>().where((l) => l.on), isEmpty);
    });

    run('follows directly from one device to the next', (_) async {
      core.emit(const ListeningChanged(true, false));
      core.sent.clear();
      session().open(const Device(id: 'office', name: 'Office', os: Os.windows));
      expect(core.sent.map((c) => c.name), ['listen', 'leave', 'open']);
      on([
        const ListeningChanged(false, false),
        const LinkChanged('home', LinkState.closed),
        const LinkChanged('office', LinkState.connecting),
        const LinkChanged('office', LinkState.direct, 9),
        const MachineOpened(machine),
      ]);
      expect(core.of<Listen>().last.on, isTrue);
    });
  });

  group('a request on its way', () {
    run('is thought about from its last word on, until the computer says something', (_) async {
      core.emit(const Heard('Open it', 7, true));
      expect((now().busy, now().shown), (false, Phase.idle));
      core.emit(const Requested(1, 'Open it'));
      expect((now().busy, now().shown), (true, Phase.thinking));
      core.emit(const PhaseChanged(Phase.looking));
      expect((now().waits, now().shown), (false, Phase.looking));
    });

    run('is nothing to wait for while the one before is worked on', (_) async {
      on([const PhaseChanged(Phase.asking), const Requested(2, 'And save it')]);
      expect((now().waits, now().shown), (false, Phase.asking));
    });

    run('can be stopped, and is over when it is lost or the computer is gone', (_) async {
      core.emit(const Requested(1, 'Open it'));
      session().stop();
      expect((core.of<Stop>().length, now().busy), (1, false));
      for (final e in const [
        Troubled(Fault(Place.link, Trouble.network, 'Open it')),
        Troubled(Fault(Place.model, Trouble.noKey)),
        LinkChanged('home', LinkState.closed),
      ]) {
        core.emit(const Requested(2, 'Open it'));
        expect(now().busy, isTrue);
        core.emit(e);
        expect(now().busy, isFalse, reason: '$e');
      }
    });
  });

  group('a request that got lost', () {
    Troubled lost(String words) => Troubled(Fault(Place.link, Trouble.network, words));

    run('is asked again in its own words, and not one that still waits', (_) async {
      core.emit(const LinkChanged('home', LinkState.lost));
      session()
        ..ask('Turn it off')
        ..ask('Open Files');
      core.emit(lost('Turn it off'));
      session().askAgain(now().said!.fault!.detail);
      expect(core.of<Ask>().map((a) => a.text), ['Turn it off', 'Open Files', 'Turn it off']);
    });

    run('together with others is asked again together with them', (_) async {
      core.emit(lost('Turn it off\nOpen Files'));
      session().askAgain(now().said!.fault!.detail);
      expect(core.of<Ask>().single.text, 'Turn it off\nOpen Files');
    });

    run('is asked again only after a new try to connect when nobody tries any more', (_) async {
      for (final link in [LinkState.closed, LinkState.refused]) {
        core.emit(const LinkChanged('home', LinkState.lost));
        session().ask('Turn it off');
        core.emit(LinkChanged('home', link));
        core.emit(lost('Turn it off'));
        core.sent.clear();
        session().askAgain(now().said!.fault!.detail);
        expect(core.sent.map((c) => c.name), ['open', 'ask'], reason: '$link');
        expect((now().link, now().said!.text), (LinkState.connecting, 'Turn it off'));
        core.emit(const LinkChanged('home', LinkState.direct, 9));
      }
    });

    run('with a task that was broken off is asked in its lines', (_) async {
      core.emit(const Troubled(Fault(Place.model, Trouble.brokenOff, 'Tidy up my documents\nand open Files')));
      session().askAgain(now().said!.fault!.detail);
      expect(core.of<Ask>().single.text, 'Tidy up my documents\nand open Files');
    });
  });

  group('the host is told', () {
    run('after every connection how large the picture is, and that somebody listens', (_) async {
      session().show(const Size(832, 520), 'auto');
      expect(core.of<Watch>().map((v) => (v.on, v.w, v.h, v.fps)), [(true, 832, 520, 30)]);
      core.sent.clear();
      on([const LinkChanged('home', LinkState.lost), const LinkChanged('home', LinkState.relay, 40), const MachineOpened(machine)]);
      expect(core.sent.map((c) => c.name), ['view', 'listen']);
    });

    run('to stop listening when there is nobody left to hear it', (_) async {
      on([const ListeningChanged(true, false)]);
      core.sent.clear();
      core.emit(const LinkChanged('home', LinkState.off));
      expect((core.of<Listen>().single.on, now().listening), (false, false));
      core.sent.clear();
      // The computer is back, and so is the microphone.
      on([const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine)]);
      expect(core.of<Listen>().single.on, isTrue);
    });

    run('to stop listening when the computer has never answered', (_) async {
      session()
        ..leave()
        ..open(home());
      core.sent.clear();
      on([const ListeningChanged(true, false), const LinkChanged('home', LinkState.lost)]);
      expect((core.of<Listen>().single.on, now().listening), (false, false));
    });

    run('nothing of the microphone while nobody is there, also when the window comes back', (_) async {
      for (final link in [LinkState.off, LinkState.refused, LinkState.closed]) {
        core.emit(LinkChanged('home', link));
        core.sent.clear();
        session()
          ..awake(false)
          ..awake(true);
        expect(core.of<Listen>().where((l) => l.on), isEmpty, reason: '$link');
        on([const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine)]);
        expect(core.of<Listen>().last.on, isTrue, reason: '$link');
      }
    });

    run('nothing of the microphone when the connection comes back behind a window that nobody sees', (tester) async {
      await setWindow(tester, AppLifecycleState.hidden);
      session().awake(false);
      core.sent.clear();
      on([const LinkChanged('home', LinkState.lost), const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine)]);
      expect(core.of<Listen>(), isEmpty);
      await setWindow(tester, AppLifecycleState.resumed);
      session().awake(true);
      expect(core.of<Listen>().single.on, isTrue);
    });

    run('nothing of the microphone while another page lies over the session', (_) async {
      core.emit(const ListeningChanged(true, false));
      core.sent.clear();
      session().cover(true);
      expect((core.of<Listen>().single.on, now().listening), (false, false));
      on([const ListeningChanged(false, false), const LinkChanged('home', LinkState.lost), const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine)]);
      session()
        ..awake(false)
        ..awake(true)
        ..listen(true);
      expect(core.of<Listen>().where((l) => l.on), isEmpty);
      // It was ordered before and opens too late.
      core.sent.clear();
      core.emit(const ListeningChanged(true, false));
      expect((core.of<Listen>().single.on, now().listening), (false, false));
      core.sent.clear();
      session().cover(false);
      expect(core.of<Listen>().single.on, isTrue);
      // Nor when the page goes, for somebody who has closed it himself.
      session().listen(false);
      core.sent.clear();
      session()
        ..cover(true)
        ..cover(false);
      expect(core.of<Listen>(), isEmpty);
    });

    run('of every down of the button once, and of its up once', (_) async {
      session()
        ..talk(down: false)
        ..talk(down: true)
        ..talk(down: true)
        ..talk(down: false)
        ..talk(down: false);
      expect(core.of<Talk>().map((t) => t.down), [true, false]);
    });

    run('to get ready as soon as somebody begins to type', (_) async {
      session()
        ..setTyping(true)
        ..setTyping(true);
      expect(core.of<Soon>(), hasLength(1));
    });

    run('the same size only once, and fewer pictures when they are to be saved', (_) async {
      session()
        ..show(const Size(832, 520), 'auto')
        ..show(const Size(832, 520), 'auto')
        ..show(const Size(832, 520), 'saving');
      expect(core.of<Watch>().map((v) => v.fps), [30, 10]);
    });

    run(
      'nothing about a microphone that is not wanted',
      r: ready(
        more: const {
          'voice': {'hands_free': false},
        },
      ),
      (_) async {
        expect(core.of<Listen>(), isEmpty);
      },
    );

    run('when the program goes to the background, and when it is back', (_) async {
      session()
        ..show(const Size(832, 520), 'auto')
        ..awake(false);
      expect((core.of<Watch>().last.on, core.of<Listen>().last.on), (false, false));
      session().awake(true);
      expect((core.of<Watch>().last.on, core.of<Listen>().last.on), (true, true));
    });

    run('to connect again when a device is opened that did not let this one in, and not otherwise', (_) async {
      session().open(home());
      expect(core.of<Open>(), hasLength(1));
      for (final link in [LinkState.refused, LinkState.closed]) {
        core.sent.clear();
        core.emit(LinkChanged('home', link));
        session().open(home());
        expect((core.of<Open>().single.id, now().link), ('home', LinkState.connecting), reason: '$link');
      }
    });

    run('to try a lost connection again, and an open microphone is still seen', (_) async {
      on([const ListeningChanged(true, false), const LinkChanged('home', LinkState.lost)]);
      session().openAgain();
      expect((core.of<Open>().length, now().link, now().listening), (2, LinkState.connecting, true));
    });

    run('a request once more only where it was asked', (_) async {
      session()
        ..ask('Turn it off')
        ..open(const Device(id: 'office', name: 'Office', os: Os.windows));
      core.sent.clear();
      session().askAgain();
      expect(core.sent.map((c) => c.name), ['open']);
      session().askAgain('Open Files');
      expect(core.of<Ask>().single.text, 'Open Files');
    });

    run('to stop, to stop listening and to leave, in this order, when the user leaves', (_) async {
      on([const ListeningChanged(true, false), const PhaseChanged(Phase.acting)]);
      core.sent.clear();
      session().leave();
      expect(core.sent.map((c) => c.name), ['stop', 'listen', 'leave']);
      expect(box.read(sessionProvider), isNull);
      on([const Say(3, 'Too late.', true), const PhaseChanged(Phase.done)]);
      expect(box.read(sessionProvider), isNull);
    });
  });
}
