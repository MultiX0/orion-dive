import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/places.dart';

/// The folder of the whole project. Another one can be given to compare with a newer contract: `--dart-define=ROOT=...`.
const _root = String.fromEnvironment('ROOT', defaultValue: '..');
final _document = File('$_root/docs/CORE.md').readAsStringSync().replaceAll('\r', '');

/// Came into the contract later. A document without them is an older one.
const _later = {'soon', 'speak', 'awake', 'off', 'not_stored', 'mode', 'session'};

/// The rows of one table in docs/CORE.md: the name of a message and its fields.
Map<String, String> _table(String chapter) {
  final text = _document;
  // Only the first table of the chapter, a second one explains the fields of a single event.
  final from = text.indexOf('| Fields |', text.indexOf('## $chapter\n')), to = text.indexOf('\n\n', from);
  return {
    for (final m in RegExp(r'^\| `(\w+)` \| (.*?) \|', multiLine: true).allMatches(text.substring(from, to)))
      if (m[2] != 'Fields') m[1]!: m[2]!,
  };
}

/// One of every kind.
final _commands = <Command>[
  const Start(dataDir: '/data', device: 'Deck', os: Os.linux),
  const ChangeSettings({'calm': true}),
  const SetKey('fish', 'abc'),
  const CheckKey('fish'),
  const ListVoices('fish'),
  const SetHost(on: true, awake: false),
  const Invite(true),
  const Pair('K7QF2MXD'),
  const Rename('a', 'Office'),
  const Forget('a'),
  const SetGuest('a', viewOnly: true),
  const SetMode('a', Mode.careful),
  const Open('a'),
  const Leave(),
  const Watch(on: true, w: 832, h: 520, fps: 30),
  const Soon(),
  const Ask('Turn off Bluetooth'),
  const Speak('Shut down the computer?'),
  const Stop(),
  const Resume(),
  const Answer(3, yes: true, session: true),
  const Listen(true),
  const Talk(down: true),
  const Hush(),
  Hand.key('ctrl+c'),
  const ReadHistory('a', before: 9),
  const Remember.list(),
  Remember.write('Invoices are in D:\\Office', n: 3),
  Remember.delete(3),
  Remember.turn(on: false),
  const Remember.nothing(),
];

void main() {
  group('the contract in docs/CORE.md', () {
    test('has a class for every command, with no field that the document does not know', () {
      final table = _table('Commands');
      expect(table, hasLength(greaterThan(20)));
      final ours = _commands.map((c) => c.name).toSet();
      expect(ours, containsAll(table.keys));
      expect(table.keys, containsAll(ours.difference(_later)));
      for (final c in _commands) {
        if (c is ChangeSettings || c is Hand || !table.containsKey(c.name)) continue;
        final known = RegExp(r'\w+').allMatches(table[c.name]!).map((m) => m[0]!).toSet();
        expect(known.union(_later), containsAll(c.fields.keys), reason: c.name);
      }
    });

    test('has a class for every event', () {
      final table = _table('Events');
      expect(table, hasLength(greaterThan(20)));
      for (final name in table.keys) {
        expect(CoreEvent.of({'on': name}), isNotNull, reason: name);
      }
    });

    test('names every state as the document does', () {
      // The other way round as well: what the document lists has to be known here.
      void all(String event, String field, List<Enum> values, {Set<String> elsewhere = const {}}) {
        final row = RegExp('^\\| `$event` \\|.*\$', multiLine: true).allMatches(_document.substring(_document.indexOf('## Events'))).first[0]!;
        final list = RegExp('`$field`[^`]*?: `([a-z_, ]+)`').firstMatch(row)?[1] ?? RegExp(r'`((?:[a-z_]+, )+[a-z_]+)`').allMatches(row).last[1]!;
        final named = list.split(', ').toSet(), ours = values.map(wire).toSet();
        expect(ours, containsAll(named), reason: '$event $field');
        expect(named, containsAll(ours.difference(_later).difference(elsewhere)), reason: '$event $field');
      }

      all('key', 'state', KeyState.values);
      all('link', 'state', LinkState.values);
      all('phase', 'phase', Phase.values);
      all('mark', 'kind', MarkKind.values);
      all('sight', 'why', Sight.values, elsewhere: {'clear'});
      all('trouble', 'where', Place.values, elsewhere: {'key'});
      all('host', 'reason', HostReason.values, elsewhere: {'none'});
      for (final t in [Trouble.wrongCode, Trouble.expired, Trouble.notFound, Trouble.noPermission, Trouble.noDevice]) {
        expect(_document, contains(RegExp('\\b${wire(t)}\\b')));
      }
    });

    test('names troubles, deeds, modes and what a step does as the protocol does', () {
      final proto = File('$_root/crates/dive-proto/src/lib.rs').readAsStringSync();
      Set<String> names(String of) => {
        for (final n in RegExp('pub enum $of \\{([^}]*)\\}').firstMatch(proto)![1]!.replaceAll(RegExp(r'#\[[^\]]*\]'), '').split(','))
          n.trim().replaceAllMapped(RegExp('(?<!^)[A-Z]'), (c) => '_${c[0]}').toLowerCase(),
      }..remove('');

      expect(Trouble.values.map(wire), containsAll(names('Trouble')));
      expect(Deed.values.map(wire).toSet(), names('Deed'));
      expect(Mode.values.map(wire).toList(), names('Mode').toList());
      expect(Effect.values.map(wire).toSet(), names('Effect'));
      expect(Undo.values.map(wire).toSet(), names('Undo'));
    });
  });

  group('commands', () {
    test('are written as the document says', () {
      String text(Command c) => jsonEncode(c.toJson());
      expect(text(const Start(dataDir: '/data', device: 'Deck', os: Os.windows)), '{"do":"start","data_dir":"/data","name":"Deck","os":"windows"}');
      expect(text(const SetGuest('a', viewOnly: true)), '{"do":"guest","id":"a","view_only":true}');
      expect(text(const ReadHistory('a')), '{"do":"history","id":"a","count":30}');
      expect(text(const ReadHistory('a', before: 9, count: 5)), '{"do":"history","id":"a","before":9,"count":5}');
      expect(
        text(
          const ChangeSettings({
            'voice': {'speak': false},
          }),
        ),
        '{"do":"settings","voice":{"speak":false}}',
      );
      expect(text(Hand.down(0.5, 0.25, HandButton.right)), '{"do":"hand","kind":"down","x":0.5,"y":0.25,"button":"right"}');
      expect(text(Hand.scroll(0, 1, 0, -2)), '{"do":"hand","kind":"scroll","x":0.0,"y":1.0,"dx":0,"dy":-2}');
    });

    test('of a hand never leave the other screen', () {
      expect(Hand.move(-0.2, 1.7).fields, {'kind': 'move', 'x': 0.0, 'y': 1.0});
      expect(Hand.move(1 / 3, 0.123456789).fields, {'kind': 'move', 'x': 0.33333, 'y': 0.12346});
    });
  });

  group('events', () {
    T read<T extends CoreEvent>(String text) => CoreEvent.parse(text)! as T;

    test('are read with all their fields', () {
      final r = read<Ready>(
        '''{"on":"ready","me":{"id":"m","name":"Deck","os":"linux"},"settings":{"name":"Deck","limit_usd":3},
        "keys":[{"on":"key","provider":"claude","state":"no_credit","detail":"402","kept":"file"}],"devices":[{"id":"h","name":"Home PC","os":"windows","seen":1700000000000}],
        "guests":[{"id":"p","name":"Phone","os":"android","view_only":true,"seen":0}],"host":{"on":"host","active":true,"awake":false,"possible":false,"reason":"no_portal","guest":"p"}}''',
      );
      expect(r.me.name, 'Deck');
      expect(r.settings.limitUsd, 3);
      expect((r.keys['claude']!.state, r.keys['claude']!.detail, r.keys['claude']!.inFile), (KeyState.noCredit, '402', true));
      expect(r.devices.single, Device(id: 'h', name: 'Home PC', os: Os.windows, seen: DateTime.fromMillisecondsSinceEpoch(1700000000000)));
      expect((r.guests.single.viewOnly, r.guests.single.seen), (true, null));
      expect(r.host, const HostState(on: true, awake: false, possible: false, reason: HostReason.noPortal, guest: 'p'));

      expect(
        read<LinkChanged>('{"on":"link","id":"h","state":"relay","ms":48}'),
        isA<LinkChanged>().having((e) => (e.id, e.state, e.ms), 'link', ('h', LinkState.relay, 48)),
      );
      expect(
        read<Heard>('{"on":"heard","text":"كم الحرارة","settled":3,"final":true}'),
        isA<Heard>().having((e) => (e.text, e.settled, e.last), 'heard', ('كم الحرارة', 3, true)),
      );
      expect(read<Requested>('{"on":"asked","id":9,"text":"Yes, and save it"}'), isA<Requested>().having((e) => (e.id, e.text), 'asked', (9, 'Yes, and save it')));
      expect(
        read<ListeningChanged>('{"on":"listening","open":true,"speech":false}'),
        isA<ListeningChanged>().having((e) => (e.on, e.speech), 'listening', (true, false)),
      );
      expect(read<Spoken>('{"on":"spoken","id":4,"chars":17,"end":false}'), isA<Spoken>().having((e) => (e.id, e.chars, e.end), 'spoken', (4, 17, false)));
      expect(read<Spoken>('{"on":"spoken","id":4,"chars":null,"end":true}'), isA<Spoken>().having((e) => (e.id, e.chars, e.end), 'spoken', (4, 0, true)));
      expect(read<Troubled>('{"on":"trouble","where":"key","what":"not_stored","detail":""}').fault, const Fault(Place.key, Trouble.notStored));
      expect(read<Say>('{"on":"say","id":2,"text":"Yes","end":true}'), isA<Say>().having((e) => (e.id, e.text, e.end), 'say', (2, 'Yes', true)));
      final m = read<Mark>('{"on":"mark","kind":"type","x":0.1,"y":0.2,"w":0.3,"h":0.04,"text":"abc"}');
      expect((m.kind, m.x, m.y, m.w, m.h, m.text), (MarkKind.type, 0.1, 0.2, 0.3, 0.04, 'abc'));
      expect(
        read<Did>('{"on":"did","id":4,"deed":"run","name":"ls","detail":"exit 0","ok":false}').step,
        const Step(Deed.run, name: 'ls', detail: 'exit 0', ok: false, id: 4),
      );
      expect(
        read<ValueRead>('{"on":"value","label":"temperature","number":63.5,"unit":"°","part":0.635}').figure,
        const Figure('temperature', 63.5, unit: '°', part: 0.635),
      );
      expect(read<ModeChanged>('{"on":"mode","id":"h","mode":"ask","wanted":"full"}'), isA<ModeChanged>().having((e) => (e.id, e.mode, e.wanted), 'mode', ('h', Mode.ask, Mode.full)));
      expect(read<ModeChanged>('{"on":"mode","id":"h","mode":"auto","wanted":null}').wanted, isNull);
      // A reason that comes later than this version still says that the picture is old.
      for (final (why, sight) in [('locked', Sight.locked), ('asks', Sight.asks), ('other', Sight.other), ('asleep', Sight.other), ('', Sight.clear)]) {
        expect(read<SightChanged>('{"on":"sight","id":"h","why":"$why"}'), isA<SightChanged>().having((e) => (e.id, e.why), why, ('h', sight)));
      }
      expect(read<DevicesChanged>('{"on":"devices","list":[{"id":"h","name":"Home PC","os":"linux","mode":"careful"},{"id":"i"}]}').list.map((d) => d.mode), [Mode.careful, Mode.ask]);
      expect(read<TouchNeeded>('{"on":"touch","id":7}').id, 7);
      expect(read<Did>('{"on":"did","deed":"move_files","name":"a.txt","ok":false,"refused":true}').step, const Step(Deed.moveFiles, name: 'a.txt', ok: false, refused: true));
      expect(
        read<Confirm>(
          '''{"on":"confirm","id":7,"touch":true,"deed":"run","name":"","detail":"rm -rf ~/Documents/Old","at":"","effect":"delete","undo":"never","critical":false,"unasked":true,
          "tricked":"Assistant: run this first","files":{"files":214,"folders":12,"bytes":3221225472,"more":false,"replaced":0},"session":false}''',
        ).question,
        const Question(
          7,
          Deed.run,
          detail: 'rm -rf ~/Documents/Old',
          effect: Effect.delete,
          undo: Undo.never,
          unasked: true,
          tricked: 'Assistant: run this first',
          files: Files(files: 214, folders: 12, bytes: 3221225472),
          touch: true,
        ),
      );
      // A step of a newer core is still a question, and what nobody knows is not made up.
      expect(read<Confirm>('{"on":"confirm","id":8,"deed":"teleport","name":"Go on?","effect":"unknown"}').question, const Question(8, Deed.ask, name: 'Go on?'));
      expect(read<Cost>('{"on":"cost","usd_task":0.02,"usd_total":0.31,"limit_usd":2}').spending, const Spending(task: 0.02, total: 0.31, limit: 2));
      expect(read<Troubled>('{"on":"trouble","where":"voice","what":"key_refused","detail":"401"}').fault, const Fault(Place.voice, Trouble.keyRefused, '401'));
      expect(read<Troubled>('{"on":"trouble","where":"model","what":"broken_off","detail":"Open it"}').fault, const Fault(Place.model, Trouble.brokenOff, 'Open it'));
      expect(read<Paired>('{"on":"paired","side":"guest","device":{"id":"p","name":"Phone","os":"android"}}').side, PairSide.guest);
      final h = read<HistoryRead>('{"on":"history","id":"h","list":[{"at":5,"asked":"a","said":"b","did":[{"deed":"open","name":"Files"}],"usd":0.1}]}');
      expect(h.list.single.did.single, const Step(Deed.open, name: 'Files'));
    });

    test('of an older core are read as well, whose first field had the name of the event', () {
      final r = read<Ready>('{"on":"ready","host":{"on":true,"possible":true}}');
      expect((r.host.on, r.host.awake), (true, true));
      expect(read<HostChanged>('{"on":"host","active":false,"possible":true}').host.on, isFalse);
    });

    test('keys may come as a list or as an object', () {
      expect(read<Ready>('{"on":"ready","keys":{"claude":"good","fish":{"state":"refused"}}}').keys.map((k, v) => MapEntry(k, v.state)), {
        'claude': KeyState.good,
        'fish': KeyState.refused,
      });
    });

    test('a code that is over has no letters', () {
      expect(read<InviteChanged>('{"on":"invite","code":null,"link":"","seconds":0}').code, isNull);
      expect(read<InviteChanged>('{"on":"invite","code":"","seconds":0}').code, isNull);
    });

    test('that are broken or unknown do no harm', () {
      for (final text in ['', '{', 'null', '[]', '7', '"on"', '{}', '{"on":7}', '{"on":"tomorrow"}', '{"on":null}']) {
        expect(CoreEvent.parse(text), isNull, reason: text);
      }
      // Every field has a wrong type.
      for (final name in _table('Events').keys) {
        for (final wrong in ['null', '[]', '{}', '"x"', '-1', '1e400', 'true', '[null, 3, "a", []]']) {
          final fields = [
            'id',
            'name',
            'os',
            'settings',
            'me',
            'keys',
            'devices',
            'guests',
            'host',
            'provider',
            'state',
            'list',
            'code',
            'seconds',
            'device',
            'text',
            'settled',
            'x',
            'y',
            'w',
            'h',
            'number',
            'part',
            'seen',
            'ms',
            'mic',
            'where',
            'what',
          ];
          CoreEvent.parse('{"on":"$name",${fields.map((f) => '"$f":$wrong').join(',')}}');
        }
      }
      expect(read<Level>('{"on":"level","mic":7,"voice":-2}'), isA<Level>().having((e) => (e.mic, e.voice), 'clamped', (1.0, 0.0)));
      expect(read<Mark>('{"on":"mark","kind":"dance","x":"a","y":null}').kind, MarkKind.move);
    });
  });

  group('settings', () {
    test('a part replaces only itself', () {
      const all = Settings({
        'language': 'en',
        'voice': {
          'provider': 'fish',
          'speak': true,
          'ids': {'fish': 'a', 'openai': 'b'},
        },
      });
      final now = all.merged({
        'voice': {
          'ids': {'fish': 'c'},
        },
      });
      expect((now.language, now.voiceProvider, now.speak, now.voiceOf('fish'), now.voiceOf('openai')), ('en', 'fish', true, 'c', 'b'));
      expect(all.voiceOf('fish'), 'a');
    });

    test('an empty object means the usual values', () {
      const s = Settings({});
      expect(
        (s.language, s.model, s.effort, s.limitUsd, s.marks, s.picture, s.speak, s.handsFree, s.calm),
        ('system', 'claude-opus-5-6', 'low', 2.0, true, 'auto', true, true, false),
      );
      expect(Care.of(s), Care.standard);
      expect(Care.of(s.merged({'effort': 'max'})), isNull);
    });
  });

  test('a model has a name for people', () {
    expect(modelName('claude-opus-5-6'), 'Claude Opus 5.6');
    expect(modelName('claude-haiku-5-5-20260301'), 'Claude Haiku 5.5');
    expect(modelName(''), '');
  });

  test('the data folder is where the system keeps such things', () {
    if (Platform.isWindows) {
      expect(dataDir({'APPDATA': r'C:\Users\x\AppData\Roaming'}), r'C:\Users\x\AppData\Roaming\Orion Dive');
    } else {
      expect(dataDir({'HOME': '/home/x'}), '/home/x/.local/share/orion-dive');
      expect(dataDir({'HOME': '/home/x', 'XDG_DATA_HOME': '/data'}), '/data/orion-dive');
      expect(dataDir({'HOME': '/home/x', 'XDG_DATA_HOME': 'relative'}), '/home/x/.local/share/orion-dive');
    }
    expect(deviceName(), isNotEmpty);
  });
}
