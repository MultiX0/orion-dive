import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/event.dart';
import '../../core/model.dart';
import '../../core/state.dart';

/// What Orion has said at once, or what has gone wrong.
class Saying extends Same {
  const Saying(this.text, {this.id = -1, this.ended = true, this.fault});
  final String text;

  /// The number of the answer, for the position of the voice.
  final int id;
  final bool ended;
  final Fault? fault;
  @override
  List<Object?> get parts => [text, id, ended, fault];
}

/// The step that Orion is at, as far as its mark on the picture tells it.
class Doing extends Same {
  const Doing(this.kind, this.name);
  final MarkKind kind;

  /// The control, or what is being typed.
  final String name;
  @override
  List<Object?> get parts => [kind, name];
}

/// One request and everything that belongs to it.
class Turn extends Same {
  const Turn({
    required this.key,
    this.at,
    this.words = '',
    this.settled = 0,
    this.ended = true,
    this.loud = false,
    this.sayings = const [],
    this.before = 0,
    this.did = const [],
    this.doing,
    this.since,
    this.job = const [],
    this.figures = const [],
    this.took = 0,
    this.acts = false,
    this.over = false,
    this.end = Phase.done,
    this.stopped = false,
  });

  /// An earlier request, as it was kept.
  Turn.past(Past p)
    : this(
        key: -p.at,
        at: p.time,
        words: p.asked,
        settled: p.asked.length,
        sayings: [if (p.said.trim().isNotEmpty) Saying(p.said.trim())],
        did: [
          for (final s in p.did)
            if (s.counts) s,
        ],
        took: p.took,
        over: true,
      );

  /// Stays the same for as long as the turn is there. Those from before the session have theirs below zero.
  final int key;
  final DateTime? at;

  /// What the user said or typed, how much of it is certain, and whether he is through with it.
  final String words;
  final int settled;
  final bool ended;

  /// He is saying it at this moment, so it stands large on the screen.
  final bool loud;
  final List<Saying> sayings;

  /// How many of them came before the first step.
  final int before;

  /// The steps that are worth a line, the one after them, and since when it is that one.
  final List<Step> did;
  final Doing? doing;
  final DateTime? since;

  /// The parts of a longer request, as they stood last.
  final List<Part> job;
  final List<Figure> figures;

  /// Seconds until the end of the answer. 0 when nobody knows.
  final int took;

  /// Orion is at a step. Otherwise it tells something, or nothing more happens.
  final bool acts;

  /// How it has ended, once it is over.
  final bool over;
  final Phase end;
  final bool stopped;

  /// He has not sent it yet.
  bool get draft => !ended || loud;

  /// Nobody has asked for it here. It went on from before, or something went wrong by itself.
  bool get silent => words.isEmpty;

  /// Nothing came of it but bad news.
  bool get vain => did.isEmpty && figures.isEmpty && sayings.every((s) => s.fault != null);

  Turn copy({
    String? words,
    int? settled,
    bool? ended,
    bool? loud,
    List<Saying>? sayings,
    int? before,
    List<Step>? did,
    Doing? Function()? doing,
    DateTime? since,
    List<Part>? job,
    List<Figure>? figures,
    int? took,
    bool? acts,
    bool? over,
    Phase? end,
    bool? stopped,
  }) => Turn(
    key: key,
    at: at,
    words: words ?? this.words,
    settled: settled ?? this.settled,
    ended: ended ?? this.ended,
    loud: loud ?? this.loud,
    sayings: sayings ?? this.sayings,
    before: before ?? this.before,
    did: did ?? this.did,
    doing: doing == null ? this.doing : doing(),
    since: since ?? this.since,
    job: job ?? this.job,
    figures: figures ?? this.figures,
    took: took ?? this.took,
    acts: acts ?? this.acts,
    over: over ?? this.over,
    end: end ?? this.end,
    stopped: stopped ?? this.stopped,
  );
  @override
  List<Object?> get parts => [key, at, words, settled, ended, loud, sayings, before, did, doing, since, job, figures, took, acts, over, end, stopped];
}

/// The requests of the open session, the oldest first.
class Turns extends Same {
  const Turns({this.since, this.list = const []});

  /// When the computer was opened. What was asked before that is found among the earlier requests.
  final DateTime? since;
  final List<Turn> list;
  @override
  List<Object?> get parts => [since, list];
}

final turnsProvider = NotifierProvider<TurnsNotifier, Turns>(TurnsNotifier.new);

/// Keeps what is said and done as a conversation. The session tells it everything, after it has sorted out what does not count.
class TurnsNotifier extends Notifier<Turns> {
  static const mostFigures = 4;

  /// How long a sentence stays that did not become a request: a yes, a stop, or an order for another mode.
  static const patience = Duration(milliseconds: 1500);

  int _key = 0;
  Timer? _doubt;

  /// The words that nobody has called a request yet.
  int? _unsent;

  /// The finger has left the key, so what still comes is only written down.
  bool _lifted = false;

  /// Something is being worked on.
  bool _works = false;

  @override
  Turns build() {
    ref.onDispose(() => _doubt?.cancel());
    return const Turns();
  }

  List<Turn> get _all => state.list;
  DateTime get _now => ref.read(nowProvider)();

  void _set(List<Turn> list) => state = Turns(since: state.since, list: list);
  void _put(int i, Turn t) => _set([..._all.take(i), t, ..._all.skip(i + 1)]);

  /// The one that Orion is at. What the user is only saying comes after it.
  int get _last => _all.lastIndexWhere((t) => !t.draft && t.key != _unsent);

  void begin() {
    _doubt?.cancel();
    _unsent = null;
    _lifted = _works = false;
    state = Turns(since: _now);
  }

  void clear() {
    _doubt?.cancel();
    _unsent = null;
    state = const Turns();
  }

  // The user

  void pressed() => _lifted = false;

  /// He has let go of the key, so the words are on their way, even when some of them are still to come.
  void lifted() {
    _lifted = true;
    final i = _all.length - 1;
    if (i >= 0 && _all[i].loud) _put(i, _all[i].copy(loud: false));
  }

  void heard(String words, {required int settled, required bool ended}) {
    final i = _all.length - 1;
    if (i >= 0 && !_all[i].ended) {
      _put(i, _all[i].copy(words: words, settled: settled, ended: ended, loud: ended ? false : null));
    } else {
      _set([..._all, Turn(key: ++_key, at: _now, words: words, settled: settled, ended: ended, loud: !ended && !_lifted)]);
    }
    if (!ended) return;
    _unsent = _all.last.key;
    _doubt?.cancel();
    _doubt = Timer(patience, notSent);
  }

  /// It was only a noise, or he has thrown it away.
  void drop() {
    if (_all.isNotEmpty && !_all.last.ended) _set(_all.sublist(0, _all.length - 1));
  }

  /// What was said last has become a request, or was added to the one that runs. What comes from now on belongs to it.
  void sent() {
    if (_unsent != null) _take(over: false);
  }

  /// It was an answer, or an order that Orion does not see.
  void notSent() {
    final key = _unsent;
    _doubt?.cancel();
    _unsent = null;
    if (key != null) {
      _set([
        for (final t in _all)
          if (t.key != key) t,
      ]);
    }
  }

  void _take({required bool over}) {
    final key = _unsent;
    _doubt?.cancel();
    _unsent = null;
    _set([
      for (final t in _all)
        if (t.key == key) t.copy(over: over, acts: !over, since: _now) else if (!t.silent || !t.vain) _closed(t),
    ]);
  }

  void asked(String words) {
    drop();
    notSent();
    _set([
      for (final t in _all)
        // Bad news go when something new is asked, and the same words once more take the place of those that led to nothing.
        if (!t.vain || !t.silent && t.words != words) _closed(t),
      Turn(key: ++_key, at: _now, words: words, settled: words.length, acts: true, since: _now),
    ]);
  }

  Turn _closed(Turn t) => t.over || t.draft ? t : t.copy(over: true, acts: false, doing: () => null, took: _seconds(t));
  int _seconds(Turn t) => t.at == null ? 0 : _now.difference(t.at!).inSeconds;

  // Orion

  /// Changes the turn that is being worked on. There is none when the work went on since before this device looked.
  void _at(Turn Function(Turn t) change) {
    // Something came of words that nobody has called a request, and nothing else is there that it could belong to.
    if (_unsent != null && (_last < 0 || _all[_last].over)) _take(over: !_works);
    final i = _last;
    if (i >= 0) return _put(i, change(_all[i]));
    _set([change(Turn(key: ++_key, at: _now, over: !_works)), ..._all]);
  }

  static bool _tells(Turn t) => t.sayings.isNotEmpty && !t.sayings.last.ended;

  void phase(Phase phase, {required bool works, bool stopped = false}) {
    _works = works;
    if (works) sent();
    final i = _last;
    if (i < 0) return;
    final t = _all[i];
    if (works) {
      final rests = phase == Phase.asking || phase == Phase.paused, acts = rests ? t.acts : phase == Phase.acting || !_tells(t);
      _put(i, t.copy(over: false, acts: acts, since: acts && !t.acts ? _now : null));
    } else if (!t.over) {
      _put(i, _closed(t).copy(end: phase, stopped: stopped));
    }
  }

  /// What Orion points at says what it is about to do.
  void mark(Mark m) {
    final i = _last;
    if (i < 0 || _all[i].over || m.kind == MarkKind.move) return;
    final t = _all[i], was = t.doing;
    // The press itself has no name in some cores, and what is typed grows letter by letter.
    final now = Doing(m.kind, m.text.isEmpty && was != null && m.kind != MarkKind.scroll ? was.name : m.text);
    _put(i, t.copy(doing: () => now, acts: true, since: was == null || was.name != now.name && now.kind != MarkKind.type ? _now : null));
  }

  void did(Step step) {
    if (step.counts) _at((t) => t.copy(did: [...t.did, step], before: t.did.isEmpty ? t.sayings.length : null, doing: () => null, since: _now, acts: !t.over));
  }

  void say(int id, String text, {required bool end}) {
    for (final (i, t) in _all.indexed) {
      final at = t.sayings.indexWhere((s) => s.id == id && s.fault == null);
      if (at < 0) continue;
      final now = Saying(t.sayings[at].text + text, id: id, ended: end);
      return _put(i, t.copy(sayings: [...t.sayings.take(at), now, ...t.sayings.skip(at + 1)]));
    }
    if (text.trim().isEmpty) return;
    final first = Saying(text.trimLeft(), id: id, ended: end);
    _at((t) => t.copy(sayings: [...t.sayings, first], acts: false, doing: () => null));
  }

  void value(Figure f) => _at((t) {
    final all = [
      for (final o in t.figures)
        if (o.label != f.label) o,
      f,
    ];
    return t.copy(figures: all.length > mostFigures ? all.sublist(all.length - mostFigures) : all);
  });

  void job(List<Part> parts) {
    if (parts.isEmpty) return;
    int now(List<Part> l) => l.indexWhere((p) => p.state == PartState.doing);
    _at((t) => t.copy(job: parts, since: now(t.job) == now(parts) ? null : _now));
  }

  /// Something went wrong. Told twice in a row it stands there once.
  void trouble(Fault fault) {
    final now = Saying('', fault: fault);
    if (_unsent != null && (_last < 0 || _all[_last].over)) _take(over: !_works);
    final i = _last, t = i < 0 ? null : _all[i];
    if (t != null && t.sayings.lastOrNull == now) return;
    // What the computer and the model say is about the last request. The rest only when it runs.
    final about = fault.place == Place.model || fault.place == Place.host || fault.place == Place.link && fault.what == Trouble.network;
    if (t != null && (!t.over || t.silent && t.vain || about)) {
      final before = t.silent && t.vain ? const <Saying>[] : t.sayings;
      return _put(i, t.copy(sayings: [...before, now], acts: false, doing: () => null));
    }
    _set([
      ..._all.take(i + 1),
      Turn(key: ++_key, at: _now, sayings: [now], over: true),
      ..._all.skip(i + 1),
    ]);
  }

  /// It was put right, so it needs no words any more.
  void mended() {
    if (_all.any((t) => t.silent && t.vain)) {
      _set([
        for (final t in _all)
          if (!t.silent || !t.vain) t,
      ]);
    }
  }
}
