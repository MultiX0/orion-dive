import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/state.dart';
import 'package:orion_dive/features/session/session_state.dart';
import 'package:orion_dive/features/session/turns.dart';

import 'helpers/stage.dart';

/// What was said and done, as the conversation keeps it.
void main() {
  late FakeCore core;
  late ProviderContainer box;
  late DateTime clock;
  List<Turn> all() => box.read(turnsProvider).list;
  Turn last() => all().last;
  SessionNotifier session() => box.read(sessionProvider.notifier);
  void on(List<CoreEvent> events) => events.forEach(core.emit);

  void run(String name, Future<void> Function(WidgetTester tester) test) => testWidgets(name, (tester) async {
    core = FakeCore();
    clock = film;
    box = ProviderContainer(retry: (_, _) => null, overrides: [coreProvider.overrideWithValue(core), nowProvider.overrideWithValue(() => clock)]);
    box.listen(sessionProvider, (_, _) {});
    box.listen(turnsProvider, (_, _) {});
    box.listen(appProvider, (_, _) {});
    box.read(liveProvider);
    core.emit(ready());
    session().open(home());
    on([const LinkChanged('home', LinkState.direct, 9), const MachineOpened(machine), const PhaseChanged(Phase.idle)]);
    await test(tester);
    box.dispose();
    core.close();
  });

  const pressed = Did(Step(Deed.press, name: 'Bluetooth')), saved = Did(Step(Deed.press, name: 'Save'));

  group('what is said', () {
    run('is large for as long as it is being said, and one turn from its first word to its answer', (_) async {
      core.emit(const Heard('Turn of', 0, false));
      final key = last().key;
      expect((last().words, last().settled, last().loud, last().draft), ('Turn of', 0, true, true));
      core.emit(const Heard('Turn off the light', 8, false));
      expect((last().key, last().settled, last().loud), (key, 8, true));
      on([const Heard('Turn off the light', 18, true), const Requested(1, 'Turn off the light'), const PhaseChanged(Phase.thinking)]);
      expect((last().key, last().settled, last().loud, last().draft, last().acts), (key, 18, false, false, true));
      on([const Say(1, 'It is ', false), const Say(1, 'off.', true), const PhaseChanged(Phase.done)]);
      expect(all(), hasLength(1));
      expect((last().sayings.single.text, last().over, last().acts), ('It is off.', true, false));
    });

    run('goes into its bubble as soon as the key is let go, also when words are still to come', (_) async {
      session().talk(down: true);
      core.emit(const Heard('Turn off', 0, false));
      expect(last().loud, isTrue);
      session().talk(down: false);
      expect((last().loud, last().draft), (false, true));
      core.emit(const Heard('Turn off the light', 9, false));
      expect((last().loud, last().words), (false, 'Turn off the light'));
      session().talk(down: true);
      on([const Heard('Turn off the light', 18, true), const Requested(1, ''), const Heard('And', 0, false)]);
      expect((all().length, last().loud), (2, true));
    });

    run('is gone when it was only a noise', (tester) async {
      on([const Heard('Hm', 0, false), const Heard('', 0, false)]);
      expect(all(), isEmpty);
      on([const ListeningChanged(true, true), const Heard('Hm', 0, false), const ListeningChanged(true, false)]);
      await tester.pump(const Duration(seconds: 5));
      expect(all(), isEmpty);
    });

    run('and is no request goes after a moment, and what runs does not notice it', (tester) async {
      session().ask('Turn off Bluetooth');
      on([const PhaseChanged(Phase.acting), const Heard('Be careful', 10, true)]);
      expect(all(), hasLength(2));
      core.emit(pressed);
      expect((all().first.did.length, all().first.over, last().did.length), (1, false, 0));
      await tester.pump(const Duration(seconds: 2));
      expect((all().single.words, all().single.over), ('Turn off Bluetooth', false));
    });

    run('and answers a question is no request either', (_) async {
      session().ask('Shut it down');
      on([const PhaseChanged(Phase.asking), const Confirm(Question(1, Deed.power, name: 'shutdown'))]);
      on([const Heard('Yes', 3, true), const Settled(1, true), const PhaseChanged(Phase.acting)]);
      expect(all().single.words, 'Shut it down');
    });

    run('while something runs is a turn of its own once it counts, and what follows belongs to it', (_) async {
      session().ask('Turn off Bluetooth');
      on([const PhaseChanged(Phase.acting), pressed, const Heard('And save', 0, false)]);
      expect((all().first.over, last().draft), (false, true));
      on([const Heard('And save it', 11, true), const Requested(2, 'And save it'), saved]);
      expect(all().map((t) => (t.words, t.did.length, t.over)), [('Turn off Bluetooth', 1, true), ('And save it', 1, false)]);
    });

    run('can be thrown away, before and after the first word is heard', (_) async {
      session().talk(down: true);
      core.emit(const ListeningChanged(true, true));
      core.emit(const Heard('Delete', 0, false));
      session().unsay();
      expect(all(), isEmpty);
      expect((core.of<Stop>().length, core.of<Talk>().last.down), (1, false));
      on([const Heard('Delete all', 0, false), const Heard('Delete all of it', 16, true)]);
      expect(all(), isEmpty);
      expect(box.read(sessionProvider)!.said, isNull);
      expect(core.of<Stop>(), hasLength(1));

      core.sent.clear();
      on([const ListeningChanged(false, false)]);
      session().talk(down: true);
      core.emit(const ListeningChanged(true, true));
      session().unsay();
      expect(core.of<Stop>(), hasLength(1));
      core.emit(const Heard('Delete', 0, false));
      expect(all(), isEmpty);
      expect(core.of<Stop>(), hasLength(2), reason: 'only now the core knows which sentence it is');
      // The next one counts again.
      on([const ListeningChanged(false, false), const ListeningChanged(true, true), const Heard('Open Files', 0, false)]);
      expect(last().words, 'Open Files');
    });
  });

  group('what is done', () {
    run('belongs to its request, without the steps that are not worth a line', (_) async {
      session().ask('Turn off Bluetooth');
      expect((last().acts, last().over), (true, false));
      on([const PhaseChanged(Phase.looking), const Did(Step(Deed.look)), const PhaseChanged(Phase.acting)]);
      core.emit(const Mark(MarkKind.target, 0.6, 0.3, w: 0.04, h: 0.03, text: 'Bluetooth'));
      expect(last().doing, const Doing(MarkKind.target, 'Bluetooth'));
      core.emit(const Mark(MarkKind.press, 0.6, 0.3));
      expect(last().doing, const Doing(MarkKind.press, 'Bluetooth'));
      core.emit(pressed);
      expect((last().doing, last().did.single.name), (null, 'Bluetooth'));
    });

    run('has the time that it took', (_) async {
      session().ask('Turn off Bluetooth');
      on([const PhaseChanged(Phase.acting), pressed]);
      clock = clock.add(const Duration(seconds: 11));
      on([const Say(1, 'Off.', true), const PhaseChanged(Phase.done), const PhaseChanged(Phase.idle)]);
      expect((last().took, last().over, last().end), (11, true, Phase.done));
    });

    run('says since when the present step runs', (_) async {
      session().ask('Turn off Bluetooth');
      core.emit(const PhaseChanged(Phase.acting));
      clock = clock.add(const Duration(seconds: 2));
      core.emit(const Mark(MarkKind.target, 0.6, 0.3, w: 0.04, h: 0.03, text: 'Bluetooth'));
      expect(last().since, clock);
      final then = clock;
      clock = clock.add(const Duration(seconds: 1));
      core.emit(const Mark(MarkKind.press, 0.6, 0.3, w: 0.04, h: 0.03, text: 'Bluetooth'));
      expect(last().since, then, reason: 'the press belongs to the same step');
      core.emit(pressed);
      expect(last().since, clock);
    });

    run('stands where it happened between the sentences', (_) async {
      session().ask('Turn off Bluetooth');
      on([const PhaseChanged(Phase.thinking), const Say(1, 'I turn it off.', true)]);
      expect(last().acts, isFalse);
      on([const PhaseChanged(Phase.acting), pressed, const Say(2, 'It is off.', true), saved]);
      expect((last().before, last().sayings.length, last().did.length), (1, 2, 2));
    });

    run('goes on under the request when there was none here', (_) async {
      on([const PhaseChanged(Phase.acting), pressed]);
      expect((last().silent, last().over, last().did.length), (true, false, 1));
    });

    run('keeps the parts of a longer request, also when it is over', (_) async {
      session().ask('Connect the headphones');
      const parts = [Part('Turn on Bluetooth', PartState.done), Part('Connect them', PartState.doing)];
      on([const PhaseChanged(Phase.acting), const JobChanged(parts), const JobChanged([]), const PhaseChanged(Phase.done)]);
      expect(last().job, parts);
    });

    run('keeps the last four figures, each once', (_) async {
      session().ask('How is it?');
      for (final (i, name) in ['a', 'b', 'c', 'a', 'd', 'e'].indexed) {
        core.emit(ValueRead(Figure(name, i.toDouble())));
      }
      expect(last().figures.map((f) => (f.label, f.number)), [('c', 2), ('a', 3), ('d', 4), ('e', 5)]);
    });

    run('that nobody called a request belongs to the last words all the same', (_) async {
      on([const Heard('How hot is it?', 14, true), const PhaseChanged(Phase.done), const ValueRead(Figure('temperature', 63.5))]);
      expect((all().single.words, all().single.figures.length, all().single.over), ('How hot is it?', 1, true));
    });
  });

  group('what goes wrong', () {
    run('stands under the request it is about', (_) async {
      session().ask('Turn off Bluetooth');
      on([const PhaseChanged(Phase.thinking), const Troubled(Fault(Place.model, Trouble.noCredit)), const PhaseChanged(Phase.failed)]);
      expect(all().single.sayings.single.fault, const Fault(Place.model, Trouble.noCredit));
      expect((last().over, last().end), (true, Phase.failed));
      core.emit(const Troubled(Fault(Place.model, Trouble.noCredit)));
      expect(all().single.sayings, hasLength(1));
    });

    run('makes room when the same is asked again, but what was done stays', (_) async {
      session().ask('Turn off Bluetooth');
      on([const PhaseChanged(Phase.thinking), const Troubled(Fault(Place.model, Trouble.busy)), const PhaseChanged(Phase.failed)]);
      session().askAgain();
      expect((all().length, all().single.sayings.length), (1, 0));
      on([const PhaseChanged(Phase.acting), pressed, const Troubled(Fault(Place.model, Trouble.busy)), const PhaseChanged(Phase.failed)]);
      session().askAgain();
      expect(all(), hasLength(2));
    });

    run('without a request is a turn without words, and goes with the next one', (_) async {
      session().ask('Turn off Bluetooth');
      on([const Say(1, 'Off.', true), const PhaseChanged(Phase.done), const Troubled(Fault(Place.microphone, Trouble.noDevice))]);
      expect((all().length, last().silent), (2, true));
      session().ask('Turn it on');
      expect(all().map((t) => t.words), ['Turn off Bluetooth', 'Turn it on']);
    });

    run('with the connection is forgotten when it is back', (_) async {
      on([const LinkChanged('home', LinkState.lost), const Troubled(Fault(Place.link, Trouble.other))]);
      expect(all(), hasLength(1));
      core.emit(const LinkChanged('home', LinkState.direct, 8));
      expect(all(), isEmpty);
    });
  });

  run('a computer that is opened begins without the words of the one before', (_) async {
    session().ask('Turn off Bluetooth');
    session().leave();
    expect(all(), isEmpty);
    clock = clock.add(const Duration(hours: 1));
    session().open(home());
    expect(box.read(turnsProvider).since, clock);
  });

  run('an earlier request looks like one from now', (_) async {
    final t = Turn.past(
      const Past(
        at: 5000,
        asked: 'Turn it off',
        said: 'Off. ',
        did: [
          Step(Deed.look),
          Step(Deed.press, name: 'Bluetooth'),
        ],
        took: 11,
      ),
    );
    expect((t.key, t.words, t.sayings.single.text, t.did.length, t.took, t.over), (-5000, 'Turn it off', 'Off.', 1, 11, true));
  });
}
