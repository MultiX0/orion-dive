import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'command.dart';
import 'core.dart';
import 'event.dart';
import 'live.dart';
import 'model.dart';

/// Set at the start of the program.
final coreProvider = Provider<Core>((ref) => throw StateError('no core'));

final liveProvider = Provider<Live>((ref) {
  final live = Live(ref.watch(coreProvider));
  ref.onDispose(live.dispose);
  return live;
});

/// The time, so that tests can stop it.
final nowProvider = Provider<DateTime Function()>((ref) => DateTime.now);

class AppState extends Same {
  const AppState({
    this.ready = false,
    this.me = const Device(id: '', name: ''),
    this.settings = const Settings({}),
    this.keys = const {},
    this.devices = const [],
    this.guests = const [],
    this.host = const HostState(),
    this.voices = const {},
    this.unsaved = false,
  });
  final bool ready;
  final Device me;
  final Settings settings;
  final Map<String, KeyChanged> keys;
  final List<Device> devices, guests;
  final HostState host;
  final Map<String, List<VoiceName>> voices;

  /// The system did not take the last key into its store, so it is gone when the program ends.
  final bool unsaved;

  KeyState key(String provider) => keys[provider]?.state ?? KeyState.none;

  /// Nothing has been set up yet, so the first start is shown.
  bool get untouched => devices.isEmpty && guests.isEmpty && !host.on && keyProviders.every((p) => key(p) == KeyState.none);

  /// Whether answers will be heard.
  bool get speaks => settings.speak && hears;
  bool get hears => switch (key(settings.voiceProvider)) {
    KeyState.none || KeyState.refused || KeyState.noCredit => false,
    _ => true,
  };

  AppState copy({
    bool? ready,
    Device? me,
    Settings? settings,
    Map<String, KeyChanged>? keys,
    List<Device>? devices,
    List<Device>? guests,
    HostState? host,
    Map<String, List<VoiceName>>? voices,
    bool? unsaved,
  }) => AppState(
    ready: ready ?? this.ready,
    me: me ?? this.me,
    settings: settings ?? this.settings,
    keys: keys ?? this.keys,
    devices: devices ?? this.devices,
    guests: guests ?? this.guests,
    host: host ?? this.host,
    voices: voices ?? this.voices,
    unsaved: unsaved ?? this.unsaved,
  );

  @override
  List<Object?> get parts => [ready, me, settings, keys, devices, guests, host, voices, unsaved];
}

final appProvider = NotifierProvider<AppNotifier, AppState>(AppNotifier.new);

/// What is known about this device and the ones around it.
class AppNotifier extends Notifier<AppState> {
  @override
  AppState build() {
    final sub = ref.watch(coreProvider).events.listen(_on);
    ref.onDispose(sub.cancel);
    return const AppState();
  }

  void _on(CoreEvent e) {
    switch (e) {
      case Ready(:final me, :final settings, :final keys, :final devices, :final guests, :final host):
        state = AppState(ready: true, me: me, settings: settings, keys: keys, devices: devices, guests: guests, host: host, voices: state.voices);
      case SettingsChanged(:final settings):
        state = state.copy(settings: settings);
      case KeyChanged(:final provider):
        state = state.copy(keys: {...state.keys, provider: e});
      case VoicesListed(:final provider, :final list):
        state = state.copy(voices: {...state.voices, provider: list});
      case DevicesChanged(:final list):
        state = state.copy(devices: list);
      case GuestsChanged(:final list):
        state = state.copy(guests: list);
      case HostChanged(:final host):
        state = state.copy(host: host);
      case Troubled(fault: Fault(place: Place.key)):
        state = state.copy(unsaved: true);
      default:
    }
  }

  void _send(Command c) => ref.read(coreProvider).send(c);

  /// Shown at once, confirmed by the core a moment later.
  void change(Json patch) {
    state = state.copy(settings: state.settings.merged(patch));
    _send(ChangeSettings(patch));
  }

  void setKey(String provider, String value) {
    final v = value.trim();
    state = state.copy(keys: {...state.keys, provider: KeyChanged(provider, v.isEmpty ? KeyState.none : KeyState.checking)}, unsaved: false);
    _send(SetKey(provider, v));
  }

  void checkKey(String provider) => _send(CheckKey(provider));
  void listVoices(String provider) => _send(ListVoices(provider));

  void setHost({bool? on, bool? awake}) {
    final h = state.host, now = on ?? h.on;
    state = state.copy(
      host: HostState(on: now, awake: awake ?? h.awake, possible: h.possible, reason: h.reason, guest: now ? h.guest : null),
    );
    _send(SetHost(on: on, awake: awake));
  }

  void rename(String id, String name) {
    final n = name.trim();
    if (n.isEmpty) return;
    List<Device> over(List<Device> l) => [for (final d in l) d.id == id ? d.copy(name: n) : d];
    state = state.copy(devices: over(state.devices), guests: over(state.guests));
    _send(Rename(id, n));
  }

  void forget(String id) {
    bool other(Device d) => d.id != id;
    state = state.copy(devices: state.devices.where(other).toList(), guests: state.guests.where(other).toList());
    _send(Forget(id));
  }

  void setGuest(String id, {required bool viewOnly}) {
    state = state.copy(
      guests: [for (final g in state.guests) g.id == id ? g.copy(viewOnly: viewOnly) : g],
    );
    _send(SetGuest(id, viewOnly: viewOnly));
  }

  void setMode(String id, Mode mode) {
    if (mode != Mode.full) state = state.copy(devices: [for (final d in state.devices) d.id == id ? d.copy(mode: mode) : d]);
    _send(SetMode(id, mode));
  }
}

/// Pairing on both sides: the code that is shown here, and the one that was entered here.
class PairState extends Same {
  const PairState({
    this.code,
    this.link = '',
    this.until,
    this.whole = 120,
    this.searching = false,
    this.trouble,
    this.done,
    this.side = PairSide.controls,
    this.over = false,
    this.failed = false,
  });
  final String? code;
  final String link;
  final DateTime? until;

  /// How many seconds the code had when it came.
  final int whole;
  final bool searching;
  final Trouble? trouble;
  final Device? done;
  final PairSide side;

  /// A code was shown and its time has run out.
  final bool over;

  /// No code came, because the program in the background does not run.
  final bool failed;
  @override
  List<Object?> get parts => [code, link, until, whole, searching, trouble, done, side, over, failed];
}

final pairProvider = NotifierProvider<PairNotifier, PairState>(PairNotifier.new);

class PairNotifier extends Notifier<PairState> {
  /// The page that this belongs to. When one takes the place of another, the first one goes only after the second has begun.
  Object? _page;

  /// A code was asked for and has not come yet.
  bool _waits = false;
  Timer? _off;

  @override
  PairState build() {
    final sub = ref.watch(coreProvider).events.listen(_on);
    ref.onDispose(() {
      sub.cancel();
      _off?.cancel();
    });
    return const PairState();
  }

  void _wait(bool on) {
    _waits = on;
    _off?.cancel();
  }

  void _on(CoreEvent e) {
    switch (e) {
      // The program in the background begins with what was, and only then does what it is told. So "off" counts when it stays.
      case HostChanged(:final host) when _waits:
        _off?.cancel();
        if (!host.on) _off = Timer(const Duration(seconds: 1), _fail);
      case InviteChanged(:final code?, :final link, :final seconds):
        _wait(false);
        final same = state.code == code;
        state = PairState(
          code: code,
          link: link,
          until: ref.read(nowProvider)().add(Duration(seconds: seconds)),
          whole: same ? state.whole : seconds,
        );
      case InviteChanged():
        if (state.done == null) state = PairState(over: state.code != null);
      case Paired(:final side, :final device):
        _wait(false);
        state = PairState(done: device, side: side);
      case Troubled(fault: Fault(place: Place.pair, :final what)):
        _wait(false);
        state = PairState(trouble: what);
      default:
    }
  }

  void _fail() {
    _waits = false;
    state = const PairState(failed: true);
  }

  void show() {
    _wait(true);
    state = const PairState();
    ref.read(coreProvider).send(const Invite(true));
  }

  void enter(String code) {
    state = const PairState(searching: true);
    ref.read(coreProvider).send(Pair(code));
  }

  /// The user is typing again, so the last answer no longer counts.
  void forgetTrouble() {
    if (state.trouble != null) state = const PairState();
  }

  void begin(Object page) {
    _end();
    _page = page;
  }

  /// Called while a screen goes away, which can be the end of the whole program.
  void leave(Object page) {
    if (ref.mounted && _page == page) _end();
  }

  void _end() {
    if (state.code != null || _waits) ref.read(coreProvider).send(const Invite(false));
    _wait(false);
    state = const PairState();
  }
}

class HistoryState extends Same {
  const HistoryState({this.list, this.whole = false});

  /// Newest first. Null until the first answer.
  final List<Past>? list;

  /// There is nothing older.
  final bool whole;
  @override
  List<Object?> get parts => [list, whole];
}

/// What the open computer remembers. Null until it has said so. It is asked when somebody looks for the first time.
final memoryProvider = NotifierProvider.autoDispose<MemoryNotifier, Memory?>(MemoryNotifier.new);

class MemoryNotifier extends Notifier<Memory?> {
  @override
  Memory? build() {
    final sub = ref.watch(coreProvider).events.listen((e) {
      if (e is MemoryTold) state = e.memory;
    });
    ref.onDispose(sub.cancel);
    Future.microtask(() {
      if (ref.mounted) _send(const Remember.list());
    });
    return null;
  }

  void _send(Command c) => ref.read(coreProvider).send(c);

  /// The computer answers with everything that it remembers now, and may have refused a note.
  void write(String text, {int? n}) => _send(Remember.write(text.trim(), n: n));
  void delete(int n) => _send(Remember.delete(n));
  void turn({required bool on}) => _send(Remember.turn(on: on));
  void nothing() => _send(const Remember.nothing());
}

final historyProvider = NotifierProvider.family<HistoryNotifier, HistoryState, String>(HistoryNotifier.new);

class HistoryNotifier extends Notifier<HistoryState> {
  HistoryNotifier(this.id);
  final String id;
  static const _page = 30;
  int? _before;
  bool _asked = false;

  @override
  HistoryState build() {
    final sub = ref.watch(coreProvider).events.listen((e) {
      if (e is HistoryRead && e.id == id) _add(e.list);
    });
    ref.onDispose(sub.cancel);
    Future.microtask(() {
      if (ref.mounted) refresh();
    });
    return const HistoryState();
  }

  void _add(List<Past> got) {
    // It has forgotten everything, perhaps because somebody has asked for it aloud.
    if (got.isEmpty && _before == null) {
      _asked = false;
      state = const HistoryState(list: [], whole: true);
      return;
    }
    final all = {for (final p in state.list ?? const <Past>[]) p.at: p, for (final p in got) p.at: p}.values.toList()..sort((a, b) => b.at.compareTo(a.at));
    final wasOlder = _asked && _before != null;
    _asked = false;
    state = HistoryState(list: all, whole: state.whole || got.length < _page && (wasOlder || state.list == null));
  }

  void _read(int? before) {
    _before = before;
    _asked = true;
    ref.read(coreProvider).send(ReadHistory(id, before: before, count: _page));
  }

  /// Reads the newest entries again.
  void refresh() => _read(null);

  void older() {
    final list = state.list;
    if (_asked || state.whole || list == null || list.isEmpty) return;
    _read(list.last.at);
  }
}
