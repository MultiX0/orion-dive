import 'dart:async';
import 'dart:math';
import 'dart:ui' show PlatformDispatcher;

import '../core/command.dart';
import '../core/core.dart';
import '../core/event.dart';
import '../core/model.dart';
import 'painted_screen.dart';
import 'scenes.dart';

/// Which device the demo pretends to be running on: one with a few computers, one that was never used, one with many long names.
enum Setup { used, fresh, crowded }

typedef Screens = Future<Pixels?> Function(String name, int n);

/// Plays invented sessions with realistic timing, for the demo mode and for tests. It answers every command as the real core does.
class ScriptedCore implements Core {
  ScriptedCore({Setup setup = Setup.used, Json settings = const {}, Screens? screens, this.clock = DateTime.now, this.plays = true, this.microphone = true})
    : _screens = screens ?? paintedScreen {
    _settings = Settings({..._first, ...settings});
    if (setup != Setup.fresh) {
      _keys.addAll({'claude': KeyState.good, 'fish': KeyState.good});
      _devices = [...devicesOf(this), if (setup == Setup.crowded) ...longNames(this)];
      _guests = [Device(id: 'phone', name: words('My phone', 'هاتفي'), os: Os.android, seen: clock().subtract(const Duration(days: 1)))];
    }
    scheduleMicrotask(_ready);
  }

  static const Json _first = {
    'name': 'Orion Deck',
    'language': 'system',
    'model': 'claude-opus-5-6',
    'effort': 'low',
    'limit_usd': 2.0,
    'voice': {
      'provider': 'fish',
      'speak': true,
      'hands_free': true,
      'language': 'auto',
      'ids': {'fish': ''},
    },
    'marks': true,
    'picture': 'auto',
    'start_with': '',
    'calm': false,
  };

  final Screens _screens;
  final DateTime Function() clock;

  /// Somebody speaks by himself as soon as the microphone is open.
  final bool plays;

  /// There is one.
  final bool microphone;

  final _events = Outbox();
  late Settings _settings;
  final _keys = <String, KeyState>{};
  List<Device> _devices = const [], _guests = const [];
  HostState _host = const HostState();
  Pixels? _picture;
  int _pictureNumber = 0, _nextScene = 0, _answers = 0, _inviteNumber = 0;
  String? _open;
  bool _watching = true, _listening = false, _closed = false;
  Stage? _stage;
  Timer? _invite, _levels;
  double _spent = 0;
  double _micAim = 0, _voiceAim = 0;

  bool get arabic => _settings.language == 'ar' || _settings.language == 'system' && PlatformDispatcher.instance.locale.languageCode == 'ar';
  String words(String en, String ar) => arabic ? ar : en;

  @override
  Stream<CoreEvent> get events => _events.stream;
  @override
  Pixels? picture() => _picture;

  void emit(CoreEvent e) {
    if (_closed) return;
    switch (e) {
      case LinkChanged():
        _link = e;
      case MachineOpened():
        _machine = e;
      case PhaseChanged():
        _phase = e;
      default:
    }
    _events.add(e);
  }

  /// What was told last about the open device. Whoever opens it once more hears it again.
  LinkChanged? _link;
  MachineOpened? _machine;
  PhaseChanged? _phase;

  void _tellAgain() {
    for (final e in [_link, ModeChanged(_open!, _mode), _machine, SightChanged(_open!, _sight), _phase]) {
      if (e != null) emit(e);
    }
  }

  void _later(int ms, void Function() then) => Timer(Duration(milliseconds: ms), () {
    if (!_closed) then();
  });

  void _ready() => emit(
    Ready(
      me: Device(id: 'me', name: _settings.name, os: Os.linux),
      settings: _settings,
      keys: {for (final p in keyProviders) p: KeyChanged(p, _keys[p] ?? KeyState.none)},
      devices: _devices,
      guests: _guests,
      host: _host,
    ),
  );

  @override
  void send(Command c) {
    switch (c) {
      case Start():
        _ready();
      case ChangeSettings(:final patch):
        _settings = _settings.merged(patch);
        _later(20, () => emit(SettingsChanged(_settings)));
      case SetKey(:final provider, :final value):
        _keys[provider] = value.isEmpty ? KeyState.none : KeyState.checking;
        emit(KeyChanged(provider, _keys[provider]!));
        if (value.isNotEmpty) _check(provider, value.contains('empty') ? KeyState.noCredit : (value.length < 8 ? KeyState.refused : KeyState.good));
      case CheckKey(:final provider):
        final was = _keys[provider] ?? KeyState.none;
        if (was != KeyState.none) {
          emit(KeyChanged(provider, KeyState.checking));
          _check(provider, was);
        }
      case ListVoices(:final provider):
        _later(500, () => emit(VoicesListed(provider, demoVoices)));
      case SetHost(:final on, :final awake):
        _host = HostState(on: on ?? _host.on, awake: awake ?? _host.awake);
        _later(30, () => emit(HostChanged(_host)));
      case Invite(:final on):
        _invite?.cancel();
        if (on) {
          final code = const ['K7QF2MXD', 'R4WT9HCP', 'M3ZB7VKE'][_inviteNumber++ % 3];
          _later(120, () => emit(InviteChanged(code, 'orion-dive://pair/$code', 120)));
          if (plays) _invite = Timer(const Duration(seconds: 12), _guestCame);
        } else {
          emit(const InviteChanged(null, '', 0));
        }
      case Pair(:final code):
        _later(1500, () => _paired(code));
      case Rename(:final id, :final to):
        List<Device> over(List<Device> l) => [for (final d in l) d.id == id ? d.copy(name: to) : d];
        _devices = over(_devices);
        _guests = over(_guests);
        _lists();
      case Forget(:final id):
        _devices = [
          for (final d in _devices)
            if (d.id != id) d,
        ];
        _guests = [
          for (final d in _guests)
            if (d.id != id) d,
        ];
        _lists();
      case SetGuest(:final id, :final viewOnly):
        _guests = [for (final d in _guests) d.id == id ? d.copy(viewOnly: viewOnly) : d];
        _lists();
      case SetMode(:final id, :final mode):
        _setMode(id, mode);
      case Open(:final id) when id == _open && _link?.state != LinkState.closed && _link?.state != LinkState.refused:
        _tellAgain();
      case Open(:final id):
        _connect(id);
      case Leave():
        _end();
        if (_open != null) emit(LinkChanged(_open!, LinkState.closed));
        _open = null;
        _picture = null;
        _sight = Sight.clear;
      case Watch(:final on):
        _watching = on;
      case Ask(:final text):
        _play(sceneFor(text), typed: true);
      case Stop():
        final ran = _stage != null;
        _end();
        if (ran) emit(const PhaseChanged(Phase.done));
      case Resume():
        _stage?.resume();
      case Answer(:final id, :final yes, :final session):
        _stage?.answer(id, yes);
        if (yes && session) _allowed = true;
      case Listen(on: true) || Talk(down: true) when !microphone:
        emit(const Troubled(Fault(Place.microphone, Trouble.noDevice)));
        emit(const ListeningChanged(false, false));
      case Listen(:final on):
        _listening = on;
        emit(ListeningChanged(on, false));
        if (on && plays) _next();
      case Talk(:final down) when microphone || down:
        emit(ListeningChanged(down, down));
        _micAim = down ? 0.6 : 0;
        _wave();
        if (!down) _play(spoken[_nextScene++ % spoken.length]);
      case Talk():
        break;
      case Soon():
        break;
      case Speak(:final text):
        if (!speaks || !_listening) break;
        loud(voice: 0.8);
        _later(300 + text.length * 55, () => loud(voice: 0));
      case Hush():
        _stage?.hushed = true;
        _voiceAim = 0;
      case ReadHistory(:final id, :final before):
        _later(60, () => emit(HistoryRead(id, before == null ? historyOf(this) : const [])));
      case Remember():
        _remember(c.fields);
      case Hand():
        final (x, y) = (c.fields['x'], c.fields['y']);
        if (x is double && y is double) emit(PointerMoved(x, y));
    }
  }

  Memory? _memory;

  /// Like the real one, it answers with everything that it remembers now.
  void _remember(Json c) {
    final id = _open;
    if (id == null) return;
    final now = _memory ?? memoryOf(this, id), n = c['n'];
    var notes = [
      for (final m in now.notes)
        if (m.n != n) m,
    ];
    var kept = now.on;
    switch (c['what']) {
      case 'write':
        notes = [
          ...notes,
          MemoryNote(n: n is int ? n : now.notes.fold(0, (a, m) => max(a, m.n)) + 1, text: c.text('text'), at: clock().millisecondsSinceEpoch, by: Writer.user),
        ]..sort((a, b) => a.n.compareTo(b.n));
      case 'delete':
        break;
      case 'switch':
        notes = now.notes;
        kept = c.flag('on');
      case 'clear':
        notes = const [];
      default:
        notes = now.notes;
    }
    final gone = c['what'] == 'clear';
    _memory = Memory(id: id, on: kept, notes: notes, requests: gone ? 0 : now.requests, since: gone ? 0 : now.since);
    _later(60, () => emit(MemoryTold(_memory!)));
  }

  void _check(String provider, KeyState to) => _later(900, () {
    _keys[provider] = to;
    emit(KeyChanged(provider, to));
  });

  /// The answers hold for all steps of the kind until the connection ends.
  bool _allowed = false;
  Mode _mode = Mode.ask;
  Mode get mode => _mode;
  bool get allowed => _allowed;

  void _setMode(String id, Mode mode) {
    if (mode != Mode.full) {
      _devices = [for (final d in _devices) d.id == id ? d.copy(mode: mode) : d];
      emit(DevicesChanged(_devices));
    }
    if (id != _open) return;
    _mode = mode;
    emit(ModeChanged(id, mode));
  }

  /// Somebody asks for a mode aloud. A freer one waits for a finger.
  void askForMode(Mode mode) {
    final id = _open;
    if (id == null) return;
    mode.index > _mode.index ? emit(ModeChanged(id, _mode, mode)) : _setMode(id, mode);
  }

  void _lists() {
    emit(DevicesChanged(_devices));
    emit(GuestsChanged(_guests));
  }

  void _guestCame() {
    final d = Device(id: 'deck${_guests.length}', name: 'Orion Deck', os: Os.linux, seen: clock());
    _guests = [..._guests, d];
    emit(Paired(PairSide.guest, d));
    emit(GuestsChanged(_guests));
  }

  void _paired(String code) {
    // Three kinds of wrong codes, so that every answer can be seen.
    final wrong = switch (code[0]) {
      'X' => Trouble.wrongCode,
      'Y' => Trouble.expired,
      'Z' => Trouble.notFound,
      _ => null,
    };
    if (wrong != null) return emit(Troubled(Fault(Place.pair, wrong)));
    final d = Device(id: 'new${_devices.length}', name: words('Studio PC', 'جهاز الاستوديو'), os: Os.windows);
    _devices = [..._devices, d];
    emit(Paired(PairSide.controls, d));
    emit(DevicesChanged(_devices));
  }

  Future<void> _connect(String id) async {
    _end();
    _open = id;
    _machine = null;
    final stage = _stage = Stage(this);
    await stage.run(() async {
      emit(LinkChanged(id, LinkState.connecting));
      await stage.wait(900);
      final device = _devices.where((d) => d.id == id).firstOrNull, name = device?.name ?? '';
      _mode = device?.mode ?? Mode.ask;
      _allowed = false;
      emit(LinkChanged(id, LinkState.relay, 48));
      emit(MachineOpened(Machine(name: name, os: Os.linux, w: 1280, h: 800)));
      emit(ModeChanged(id, _mode));
      emit(const PhaseChanged(Phase.idle));
      await show('desk');
      emit(const PointerMoved(0.42, 0.55));
      _devices = [for (final d in _devices) d.id == id ? d.copy(seen: clock()) : d];
      emit(DevicesChanged(_devices));
      await stage.wait(1300);
      emit(LinkChanged(id, LinkState.direct, 9));
    });
    if (_stage == stage) _stage = null;
    if (_listening && plays && _open == id) _next();
  }

  Timer? _soon;
  void _next() {
    _soon?.cancel();
    _soon = Timer(const Duration(milliseconds: 1700), () {
      if (_closed || !_listening || _stage != null || _open == null) return;
      _play(spoken[_nextScene++ % spoken.length]);
    });
  }

  Future<void> _play(Scene scene, {bool typed = false}) async {
    if (_open == null) return;
    _end();
    // The scene before was stopped while there was no picture.
    if (_sight != Sight.clear) sight(Sight.clear);
    final stage = _stage = Stage(this, typed: typed);
    await stage.run(() => scene(stage));
    if (_stage != stage) return;
    _stage = null;
    if (_listening && plays) _next();
  }

  /// Plays one scene to its end. For tests.
  Future<void> play(Scene scene, {bool typed = false}) => _play(scene, typed: typed);

  void _end() {
    _stage?.cancel();
    _stage = null;
    _soon?.cancel();
    _micAim = _voiceAim = 0;
  }

  Future<void> show(String screen) async {
    final p = await _screens(screen, ++_pictureNumber);
    if (p == null || _closed || !_watching || _open == null) return;
    _picture = p;
    emit(PictureReady(p.n, p.w, p.h));
  }

  void cost(double usd) {
    _spent += usd;
    emit(Cost(Spending(task: usd, total: _spent, limit: _settings.limitUsd)));
  }

  Sight _sight = Sight.clear;

  /// The computer gives no new picture any more, or one again.
  void sight(Sight why) {
    if (_open != null) emit(SightChanged(_open!, _sight = why));
  }

  int nextAnswer() => ++_answers;
  void link(LinkState state, [int ms = 0]) {
    if (_open != null) emit(LinkChanged(_open!, state, ms));
  }

  bool get speaks => _settings.speak && (_keys[_settings.voiceProvider] ?? KeyState.none) == KeyState.good;
  bool get listening => _listening;

  void loud({double? mic, double? voice}) {
    _micAim = mic ?? _micAim;
    _voiceAim = voice ?? _voiceAim;
    _wave();
  }

  /// How loud a real voice is while it speaks for eight seconds, 30 times a second and from 0 to z, measured with the meter of dive-voice.
  static const _speech =
      'bfrvrnmvxyzyvwyzwtwyzzzxyywvyzytqonmvxvtsntwxsqosxyywrpuxwwvsolmvxyzzwtxywuvwyxwvtpnmjfb975alrssvwrokkuxyzzyxwvwvusrwyyxwwvtrpmjfc97643322'
      '11112nvxtpomsxyzzyvqqwussxyzzzzxwwwwvsuxsqwyvvxwrppvyzywrqniedrwyzzzxutxywyzwyzzzyustwtstuxxwwvutsrpmkfc9';
  static double speech(int i) => int.parse(_speech[i % _speech.length], radix: 36) / 35;

  void _wave() {
    if (_levels != null) return;
    var place = 0, quiet = 0;
    double mic = 0, voice = 0;
    _levels = Timer.periodic(const Duration(milliseconds: 33), (t) {
      place++;
      double next(double now, double aim) => aim > 0 ? max(0, speech(place) - 0.4 * (1 - aim)) : (now < 0.01 ? 0 : now * 0.78);
      emit(Level(mic = next(mic, _micAim), voice = next(voice, _voiceAim)));
      quiet = mic == 0 && voice == 0 ? quiet + 1 : 0;
      if (quiet > 12 || _closed) {
        t.cancel();
        _levels = null;
      }
    });
  }

  @override
  void close() {
    _end();
    _closed = true;
    _invite?.cancel();
    _levels?.cancel();
    _events.close();
  }
}

class _Stopped implements Exception {
  const _Stopped();
}

typedef Scene = Future<void> Function(Stage s);

/// What a scene can do. Every wait ends the scene when it was cancelled in the meantime.
class Stage {
  Stage(this.core, {this.typed = false});
  final ScriptedCore core;

  /// The request was written, so nobody has to say it.
  final bool typed;
  bool hushed = false, _over = false;
  final _waits = <Timer, Completer<void>>{};
  Completer<bool>? _yes;
  Completer<void>? _resumed;
  int _question = 0;

  Future<void> run(Future<void> Function() scene) async {
    try {
      await scene();
    } on _Stopped {
      return;
    }
  }

  void cancel() {
    _over = true;
    for (final MapEntry(key: timer, value: done) in _waits.entries) {
      timer.cancel();
      done.completeError(const _Stopped());
    }
    _waits.clear();
    _yes?.completeError(const _Stopped());
    _yes = null;
    _resumed?.completeError(const _Stopped());
    _resumed = null;
  }

  Future<void> wait(int ms) {
    if (_over) throw const _Stopped();
    final done = Completer<void>();
    late final Timer t;
    t = Timer(Duration(milliseconds: ms), () {
      _waits.remove(t);
      done.complete();
    });
    _waits[t] = done;
    return done.future;
  }

  void emit(CoreEvent e) => core.emit(e);
  void phase(Phase p) => emit(PhaseChanged(p));
  Future<void> show(String screen) => core.show(screen);

  /// The user says something. The newest words are not certain, and those in `slips` are heard wrongly at first. An `order` to the app itself
  /// does not become a request.
  Future<void> hear(String text, {Map<int, String> slips = const {}, bool order = false}) async {
    if (typed) return;
    final words = text.split(' ');
    emit(const ListeningChanged(true, true));
    core.loud(mic: 0.8);
    await wait(260);
    for (var i = 0; i < words.length; i++) {
      final now = [for (var j = 0; j <= i; j++) j > i - 2 && slips.containsKey(j) ? slips[j]! : words[j]];
      emit(Heard(now.join(' '), now.take(max(0, i - 1)).join(' ').runes.length, false));
      await wait(130 + words[i].length * 34);
    }
    core.loud(mic: 0);
    emit(Heard(text, text.runes.length, false));
    emit(ListeningChanged(core.listening, false));
    await wait(420);
    emit(Heard(text, text.runes.length, true));
    if (!order) emit(Requested(core.nextAnswer(), text));
  }

  int? _answer;
  String _said = '';

  /// A part of the answer: it is written faster than it is spoken.
  Future<void> say(String text, {bool end = true}) async {
    final id = _answer ??= core.nextAnswer(), before = _said.runes.length;
    final words = RegExp(r'\S+\s*').allMatches(text).map((m) => m[0]!).toList();
    _said += text;
    Future<void> write() async {
      for (var i = 0; i < words.length; i += 3) {
        final last = i + 3 >= words.length;
        emit(Say(id, words.skip(i).take(3).join(), end && last));
        if (!last) await wait(90);
      }
    }

    Future<void> speak() async {
      if (!core.speaks) return;
      await wait(340);
      var chars = before;
      for (final w in words) {
        if (hushed) break;
        core.loud(voice: 0.85);
        chars += w.runes.length;
        emit(Spoken(id, chars));
        final pause = RegExp(r'[.!?؟،,:]\s*$').hasMatch(w);
        await wait(150 + w.trim().length * 42);
        if (pause) {
          core.loud(voice: 0);
          await wait(190);
        }
      }
      core.loud(voice: 0);
      if (end) emit(Spoken(id, 0, true));
    }

    await Future.wait([write(), speak()], eagerError: true);
    if (end) {
      _answer = null;
      _said = '';
    }
  }

  void did(Deed deed, String name, {String detail = '', bool ok = true, bool refused = false}) =>
      emit(Did(Step(deed, name: name, detail: detail, ok: ok && !refused, refused: refused)));
  void value(String label, double number, String unit, [double? part]) => emit(ValueRead(Figure(label, number, unit: unit, part: part)));

  /// Lets a step through as the mode says, or waits for the user's answer.
  Future<bool> confirm(
    Deed deed, {
    String name = '',
    String detail = '',
    String at = '',
    Effect? effect,
    Undo? undo,
    bool critical = false,
    bool unasked = false,
    String tricked = '',
    Files? files,
    bool session = false,
  }) async {
    if (_over) throw const _Stopped();
    if (core.mode == Mode.look) return false;
    if (core.mode == Mode.full && !critical && tricked.isEmpty || session && core.allowed) return true;
    phase(Phase.asking);
    final id = ++_question, waits = _yes = Completer();
    emit(
      Confirm(
        Question(
          id,
          deed,
          name: name,
          detail: detail,
          at: at,
          effect: effect,
          undo: undo,
          critical: critical,
          unasked: unasked,
          tricked: tricked,
          files: files,
          session: session,
          touch: critical || tricked.isNotEmpty || effect == Effect.pay,
        ),
      ),
    );
    final yes = await waits.future;
    emit(Settled(id, yes));
    phase(Phase.acting);
    return yes;
  }

  void answer(int id, bool yes) {
    if (id != _question) return;
    final waits = _yes;
    _yes = null;
    waits?.complete(yes);
  }

  Future<void> pause() {
    final waits = _resumed = Completer();
    phase(Phase.paused);
    return waits.future;
  }

  void resume() {
    final waits = _resumed;
    _resumed = null;
    waits?.complete();
  }

  Offset2 _at = const (x: 0.42, y: 0.55);

  /// Points at a control and presses it, as the marks of the real core come.
  Future<void> press(double x, double y, double w, double h, String name) async {
    emit(Mark(MarkKind.target, x, y, w: w, h: h, text: name));
    await wait(620);
    emit(Mark(MarkKind.press, x + w / 2, y + h / 2));
    await travel(x + w / 2, y + h / 2, 160);
  }

  /// The real pointer goes somewhere.
  Future<void> travel(double x, double y, int ms) async {
    final from = _at, n = max(1, ms ~/ 33);
    for (var i = 1; i <= n; i++) {
      final k = i / n;
      emit(PointerMoved(from.x + (x - from.x) * k, from.y + (y - from.y) * k));
      await wait(33);
    }
    _at = (x: x, y: y);
  }

  /// Types into a field, a few letters at a time.
  Future<void> write(double x, double y, double w, double h, String text) async {
    for (var i = 4; i < text.length + 4; i += 4) {
      emit(Mark(MarkKind.type, x, y, w: w, h: h, text: text.substring(0, min(i, text.length))));
      await wait(90);
    }
  }

  void done(double usd, {bool ok = true}) {
    core.cost(usd);
    phase(ok ? Phase.done : Phase.failed);
  }

  String t(String en, String ar) => core.words(en, ar);
}

typedef Offset2 = ({double x, double y});
