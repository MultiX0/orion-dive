/// What the core and the interface talk about. See docs/CORE.md.
library;

import 'package:flutter/foundation.dart';

typedef Json = Map<String, Object?>;

/// Reads fields without trusting them: a missing field and one of the wrong type are the same.
extension Fields on Json {
  String text(String key, [String or = '']) => switch (this[key]) {
    final String s => s,
    _ => or,
  };
  double number(String key, [double or = 0]) => switch (this[key]) {
    final num n when n.isFinite => n.toDouble(),
    _ => or,
  };
  double? numberOrNull(String key) => switch (this[key]) {
    final num n when n.isFinite => n.toDouble(),
    _ => null,
  };
  int whole(String key, [int or = 0]) => switch (this[key]) {
    final num n when n.isFinite => n.toInt(),
    _ => or,
  };
  bool flag(String key, [bool or = false]) => switch (this[key]) {
    final bool b => b,
    _ => or,
  };
  Json object(String key) => asJson(this[key]);
  List<Json> objects(String key) => switch (this[key]) {
    final List<Object?> l => [
      for (final o in l)
        if (o is Map) asJson(o),
    ],
    _ => const [],
  };
}

Json asJson(Object? o) => o is Map
    ? {
        for (final e in o.entries)
          if (e.key is String) e.key as String: e.value as Object?,
      }
    : const {};

/// The name of an enum value on the wire: `noCredit` is `no_credit`.
String wire(Enum e) => e.name.replaceAllMapped(RegExp('[A-Z]'), (m) => '_${m[0]!.toLowerCase()}');

T named<T extends Enum>(List<T> all, String name, T or) => known(all, name) ?? or;

/// Null for a word that is missing, or that this version does not know.
T? known<T extends Enum>(List<T> all, String name) {
  for (final e in all) {
    if (wire(e) == name) return e;
  }
  return null;
}

/// Compared by its parts, so that listeners are only told about real changes.
@immutable
abstract class Same {
  const Same();
  List<Object?> get parts;
  @override
  bool operator ==(Object other) => identical(this, other) || other.runtimeType == runtimeType && _equal(parts, (other as Same).parts);
  @override
  int get hashCode => Object.hashAll([for (final p in parts) p is List ? Object.hashAll(p) : p]);

  static bool _equal(List<Object?> a, List<Object?> b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      final (x, y) = (a[i], b[i]);
      if (x is List && y is List
          ? !listEquals(x, y)
          : x is Map && y is Map
          ? !mapEquals(x, y)
          : x != y) {
        return false;
      }
    }
    return true;
  }
}

enum Os { windows, linux, android, other }

enum KeyState { none, checking, good, refused, noCredit, offline }

/// `off` follows an order to shut down, restart or sleep: nothing is wrong, the computer is only not there.
enum LinkState { connecting, direct, relay, lost, off, refused, closed }

enum Phase { idle, looking, thinking, acting, asking, paused, done, failed }

/// Why the open device gives no new picture: it is locked, or it asks something that only somebody in front of it can answer. The last picture is
/// old then. `clear` when it gives one.
enum Sight { clear, locked, asks, other }

enum MarkKind { target, move, press, type, scroll }

enum Deed {
  read,
  open,
  focus,
  close,
  press,
  fill,
  run,
  power,
  sound,
  media,
  ask,
  look,
  click,
  drag,
  move,
  scroll,
  type,
  key,
  wait,
  moveFiles,
  copyFiles,
  trash,
  newFolder,
  undoFiles,
}

/// How freely Orion works on a computer, from the strictest to the freest. See docs/APPROVALS.md.
enum Mode { look, careful, ask, auto, full }

/// What a step does.
enum Effect { secret, pay, send, guard, power, install, delete, change, look }

/// Whether a step can be taken back.
enum Undo { easy, hard, never }

enum Place { model, voice, microphone, speaker, link, pair, host, key }

enum Trouble {
  noKey,
  keyRefused,
  noCredit,
  limit,
  busy,
  network,
  declined,
  tooLong,
  machine,

  /// The task has ended without a result. The detail holds the words of the request.
  brokenOff,
  other,
  wrongCode,
  expired,
  notFound,
  noPermission,
  noDevice,
  notStored,
}

/// Why this device cannot be controlled.
enum HostReason { none, noAccessibility, noScreen, noPortal, notSupported }

DateTime? _time(int ms) => ms <= 0 ? null : DateTime.fromMillisecondsSinceEpoch(ms);

/// Another device. `seen` is null when it was never connected.
class Device extends Same {
  const Device({required this.id, required this.name, this.os = Os.other, this.seen, this.viewOnly = false, this.mode = Mode.ask});
  Device.of(Json j)
    : this(
        id: j.text('id'),
        name: j.text('name'),
        os: named(Os.values, j.text('os'), Os.other),
        seen: _time(j.whole('seen')),
        viewOnly: j.flag('view_only'),
        mode: named(Mode.values, j.text('mode'), Mode.ask),
      );
  final String id, name;
  final Os os;
  final DateTime? seen;

  /// Only for devices that control this one.
  final bool viewOnly;

  /// How freely Orion works there. Full access ends with the connection, so it is never found here.
  final Mode mode;

  Device copy({String? name, DateTime? seen, bool? viewOnly, Mode? mode}) =>
      Device(id: id, name: name ?? this.name, os: os, seen: seen ?? this.seen, viewOnly: viewOnly ?? this.viewOnly, mode: mode ?? this.mode);
  @override
  List<Object?> get parts => [id, name, os, seen, viewOnly, mode];
}

class HostState extends Same {
  const HostState({this.on = false, this.awake = true, this.possible = true, this.reason = HostReason.none, this.guest});

  /// An older core calls the first field `on`, which is also the name of the event.
  HostState.of(Json j)
    : this(
        on: j.flag('active', j.flag('on')),
        awake: j.flag('awake', true),
        possible: j.flag('possible', true),
        reason: named(HostReason.values, j.text('reason'), HostReason.none),
        guest: j.text('guest') == '' ? null : j.text('guest'),
      );
  final bool on, possible;

  /// It does not fall asleep on its own while it can be controlled.
  final bool awake;
  final HostReason reason;

  /// Id of the device that controls this one now.
  final String? guest;
  @override
  List<Object?> get parts => [on, awake, possible, reason, guest];
}

class Machine extends Same {
  const Machine({required this.name, this.os = Os.other, required this.w, required this.h, this.viewOnly = false});
  Machine.of(Json j) : this(name: j.text('name'), os: named(Os.values, j.text('os'), Os.other), w: j.whole('w'), h: j.whole('h'), viewOnly: j.flag('view_only'));
  final String name;
  final Os os;
  final int w, h;
  final bool viewOnly;
  @override
  List<Object?> get parts => [name, os, w, h, viewOnly];
}

/// One finished step.
class Step extends Same {
  const Step(this.deed, {this.name = '', this.detail = '', this.ok = true, this.refused = false, this.id = 0});
  Step.of(Json j)
    : this(
        named(Deed.values, j.text('deed'), Deed.look),
        name: j.text('name'),
        detail: j.text('detail'),
        ok: j.flag('ok', true),
        refused: j.flag('refused'),
        id: j.whole('id'),
      );
  final Deed deed;
  final String name, detail;
  final bool ok;

  /// It was not allowed and did not happen. Nothing has gone wrong.
  final bool refused;
  final int id;

  /// Whether it is worth a line. Looking and waiting are not, nor a click on something without a name.
  bool get counts => switch (deed) {
    Deed.look || Deed.wait || Deed.move || Deed.ask => false,
    _ => !(ok && name.isEmpty && (deed == Deed.click || deed == Deed.press)),
  };
  @override
  List<Object?> get parts => [deed, name, detail, ok, refused, id];
}

/// A figure to show large. `part` is its share of something, from 0 to 1.
class Figure extends Same {
  const Figure(this.label, this.number, {this.unit = '', this.part});
  Figure.of(Json j) : this(j.text('label'), j.number('number'), unit: j.text('unit'), part: j.numberOrNull('part')?.clamp(0, 1).toDouble());
  final String label, unit;
  final double number;
  final double? part;
  @override
  List<Object?> get parts => [label, number, unit, part];
}

/// The files that a step touches, as the computer has counted them.
class Files extends Same {
  const Files({this.files = 0, this.folders = 0, this.bytes = 0, this.more = false, this.replaced = 0});
  Files.of(Json j) : this(files: j.whole('files'), folders: j.whole('folders'), bytes: j.whole('bytes'), more: j.flag('more'), replaced: j.whole('replaced'));
  final int files, folders, bytes;

  /// There are more, it has stopped counting.
  final bool more;

  /// How many would be overwritten.
  final int replaced;
  @override
  List<Object?> get parts => [files, folders, bytes, more, replaced];
}

/// A step that waits for a yes. With `Deed.ask` the model asks something by itself.
class Question extends Same {
  const Question(
    this.id,
    this.deed, {
    this.name = '',
    this.detail = '',
    this.at = '',
    this.effect,
    this.undo,
    this.critical = false,
    this.unasked = false,
    this.tricked = '',
    this.files,
    this.session = false,
    this.touch = false,
  });
  Question.of(Json j)
    : this(
        j.whole('id'),
        named(Deed.values, j.text('deed'), Deed.ask),
        name: j.text('name'),
        detail: j.text('detail'),
        at: j.text('at'),
        effect: known(Effect.values, j.text('effect')),
        undo: known(Undo.values, j.text('undo')),
        critical: j.flag('critical'),
        unasked: j.flag('unasked'),
        tricked: j.text('tricked'),
        files: j['files'] is Map ? Files.of(j.object('files')) : null,
        session: j.flag('session'),
        touch: j.flag('touch'),
      );
  final int id;
  final Deed deed;

  /// The thing, its exact content, and the window or folder.
  final String name, detail, at;

  /// Null when nobody could find out.
  final Effect? effect;
  final Undo? undo;

  /// The whole computer, or everything of a kind, is at stake.
  final bool critical;

  /// It goes beyond the request.
  final bool unasked;

  /// A sentence on the other computer that has tried to give Orion orders.
  final String tricked;
  final Files? files;

  /// The answer can hold for every step of this kind, until the connection ends.
  final bool session;

  /// A spoken yes is not enough.
  final bool touch;
  @override
  List<Object?> get parts => [id, deed, name, detail, at, effect, undo, critical, unasked, tricked, files, session, touch];
}

class Spending extends Same {
  const Spending({this.task = 0, this.total = 0, this.limit = 0});
  Spending.of(Json j) : this(task: j.number('usd_task'), total: j.number('usd_total'), limit: j.number('limit_usd'));
  final double task, total, limit;
  @override
  List<Object?> get parts => [task, total, limit];
}

class Fault extends Same {
  const Fault(this.place, this.what, [this.detail = '']);
  Fault.of(Json j) : this(named(Place.values, j.text('where'), Place.model), named(Trouble.values, j.text('what'), Trouble.other), j.text('detail'));
  final Place place;
  final Trouble what;
  final String detail;
  @override
  List<Object?> get parts => [place, what, detail];
}

/// An earlier request and what came of it.
class Past extends Same {
  const Past({required this.at, this.asked = '', this.said = '', this.did = const [], this.usd = 0, this.took = 0});
  Past.of(Json j)
    : this(
        at: j.whole('at'),
        asked: j.text('asked'),
        said: j.text('said'),
        did: [for (final d in j.objects('did')) Step.of(d)],
        usd: j.number('usd'),
        took: j.whole('took'),
      );

  /// Milliseconds since 1970, also the key for reading further back.
  final int at;
  final String asked, said;
  final List<Step> did;
  final double usd;

  /// Seconds from the request to the end of its answer. 0 when nobody knows, as in an older record.
  final int took;
  DateTime get time => DateTime.fromMillisecondsSinceEpoch(at);
  @override
  List<Object?> get parts => [at, asked, said, did, usd, took];
}

enum PartState { open, doing, done }

/// One part of a longer request, in the words of the model.
class Part extends Same {
  const Part(this.what, this.state);
  Part.of(Json j) : this(j.text('what'), named(PartState.values, j.text('state'), PartState.open));
  final String what;
  final PartState state;
  @override
  List<Object?> get parts => [what, state];
}

enum Writer { user, orion }

/// A sentence that is given to the model at the beginning of every conversation.
class MemoryNote extends Same {
  const MemoryNote({required this.n, required this.text, this.at = 0, this.by = Writer.orion});
  MemoryNote.of(Json j) : this(n: j.whole('n'), at: j.whole('at'), text: j.text('text'), by: named(Writer.values, j.text('by'), Writer.orion));

  /// Its number on that computer, which stays when others go.
  final int n;

  /// Milliseconds since 1970.
  final int at;
  final String text;
  final Writer by;
  DateTime get time => DateTime.fromMillisecondsSinceEpoch(at);
  @override
  List<Object?> get parts => [n, at, text, by];
}

/// Why a note was not written: it holds a password or something like it, it is too long, or there is no room for one more.
enum NoteRefusal { secret, long, full }

/// What one computer remembers.
class Memory extends Same {
  const Memory({required this.id, this.on = true, this.notes = const [], this.requests = 0, this.since = 0, this.refused});
  Memory.of(Json j)
    : this(
        id: j.text('id'),
        on: j.flag('active', true),
        notes: [for (final n in j.objects('notes')) MemoryNote.of(n)],
        requests: j.whole('requests'),
        since: j.whole('since'),
        refused: known(NoteRefusal.values, j.text('refused')),
      );
  final String id;
  final bool on;
  final List<MemoryNote> notes;

  /// How many requests are in its diary, and when the oldest was: milliseconds since 1970, 0 when there is none.
  final int requests, since;

  /// Only in the answer to a note that was not written.
  final NoteRefusal? refused;

  /// More than this it does not take, neither notes nor letters in one.
  static const most = 80, longest = 300;
  @override
  List<Object?> get parts => [id, on, notes, requests, since, refused];
}

class VoiceName extends Same {
  const VoiceName({required this.id, required this.name, this.languages = const []});
  VoiceName.of(Json j)
    : this(id: j.text('id'), name: j.text('name'), languages: j['languages'] is List ? (j['languages']! as List<Object?>).whereType<String>().toList() : const []);
  final String id, name;
  final List<String> languages;
  @override
  List<Object?> get parts => [id, name, languages];
}

class Settings extends Same {
  const Settings(this.json);
  final Json json;

  String get name => json.text('name');

  /// `system`, `en` or `ar`.
  String get language => json.text('language', 'system');
  String get model => json.text('model', 'claude-opus-5-6');
  String get effort => json.text('effort', 'low');
  double get limitUsd => json.number('limit_usd', 2);
  bool get marks => json.flag('marks', true);

  /// `auto`, `sharp` or `saving`.
  String get picture => json.text('picture', 'auto');
  String get startWith => json.text('start_with');
  bool get calm => json.flag('calm');

  Json get _voice => json.object('voice');
  String get voiceProvider => _voice.text('provider', 'fish');
  bool get speak => _voice.flag('speak', true);
  bool get handsFree => _voice.flag('hands_free', true);
  String get voiceLanguage => _voice.text('language', 'auto');
  String voiceOf(String provider) => _voice.object('ids').text(provider);

  /// This object with a part of it replaced, as the core does it.
  Settings merged(Json patch) => Settings(_merge(json, patch));
  static Json _merge(Json a, Json b) => {
    ...a,
    for (final MapEntry(:key, :value) in b.entries) key: value is Map && a[key] is Map ? _merge(a.object(key), asJson(value)) : value,
  };

  @override
  List<Object?> get parts => [
    name,
    language,
    model,
    effort,
    limitUsd,
    marks,
    picture,
    startWith,
    calm,
    voiceProvider,
    speak,
    handsFree,
    voiceLanguage,
    for (final p in voiceProviders) voiceOf(p),
  ];
}

const voiceProviders = ['fish', 'elevenlabs', 'deepgram', 'openai'];
const keyProviders = ['claude', ...voiceProviders];

String providerName(String id) => switch (id) {
  'claude' => 'Claude',
  'fish' => 'Fish Audio',
  'elevenlabs' => 'ElevenLabs',
  'deepgram' => 'Deepgram',
  'openai' => 'OpenAI',
  _ => id,
};

/// How fast and how careful the work is done. Each stands for a model and an effort.
enum Care {
  quick('claude-haiku-5-5', 'low'),
  standard('claude-opus-5-6', 'low'),
  careful('claude-opus-5-6', 'high');

  const Care(this.model, this.effort);
  final String model, effort;
  static Care? of(Settings s) {
    for (final c in values) {
      if (c.model == s.model && c.effort == s.effort) return c;
    }
    return null;
  }
}

/// `claude-opus-5-6` as people write it.
String modelName(String id) {
  final words = id.split('-');
  final digits = words.where((w) => int.tryParse(w) != null && w.length < 3).join('.');
  final names = words.where((w) => int.tryParse(w) == null).map((w) => w.isEmpty ? w : w[0].toUpperCase() + w.substring(1));
  return [...names, if (digits.isNotEmpty) digits].join(' ');
}
