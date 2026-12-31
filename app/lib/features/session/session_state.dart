import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/command.dart';
import '../../core/event.dart';
import '../../core/live.dart' show Voice;
import '../../core/model.dart';
import '../../core/state.dart';
import '../../words/direction.dart';
import '../../words/words.dart' show plainOutput;
import 'turns.dart';

enum Speaker { user, orion, deed, notice, hint }

/// What the one line shows.
class Said extends Same {
  const Said(this.who, this.text, {required this.key, this.settled = 0, this.ended = true, this.step, this.fault, this.id = -1});
  final Speaker who;
  final String text;

  /// Another key is another thing being said.
  final int key;

  /// How much of the user's words is certain, in UTF-16 units.
  final int settled;
  final bool ended;
  final Step? step;
  final Fault? fault;

  /// The answer's number, for the position of the voice.
  final int id;

  @override
  List<Object?> get parts => [who, text, key, settled, ended, step, fault, id];
}

class SessionState extends Same {
  const SessionState({
    required this.device,
    this.glance = false,
    this.link = LinkState.connecting,
    this.ms = 0,
    this.machine,
    this.phase = Phase.idle,
    this.sight = Sight.clear,
    this.listening = false,
    this.speech = false,
    this.said,
    this.figures = const [],
    this.job = const [],
    this.question,
    this.spending,
    this.hands = false,
    this.typing = false,
    this.asked = false,
    this.waits = false,
    this.aloud = false,
    this.stopped = false,
    this.order = '',
    this.mode = Mode.ask,
    this.wanted,
    this.finger = false,
  });
  final Device device;

  /// Home looks at it, and nobody has gone into the session: no microphone, no hands, a smaller picture.
  final bool glance;
  final LinkState link;
  final int ms;
  final Machine? machine;
  final Phase phase;
  final Sight sight;

  /// The microphone is open. `speech` while the user speaks.
  final bool listening, speech;
  final Said? said;
  final List<Figure> figures;

  /// The parts of a longer request. Empty when it is over or has none.
  final List<Part> job;
  final Question? question;
  final Spending? spending;

  /// The user's own hands are on the other computer.
  final bool hands;
  final bool typing;

  /// Something was asked since the device was opened.
  final bool asked;

  /// A request is on its way, and the computer has not begun yet.
  final bool waits;

  /// The last request was spoken, so the answer is spoken as well.
  final bool aloud;

  /// The user has ended the task.
  final bool stopped;

  /// The computer has been told to go away: `shutdown`, `restart` or `sleep`.
  final String order;

  /// How freely Orion works here now.
  final Mode mode;

  /// A freer mode that waits for a yes.
  final Mode? wanted;

  /// The question was answered aloud, but it takes a finger.
  final bool finger;

  bool get connected => link == LinkState.direct || link == LinkState.relay;

  /// Somebody is there, or will be in a moment.
  bool get there => connected || link == LinkState.connecting || link == LinkState.lost && reached;

  /// It does not come back by itself: this device is not known there any more, or the user of the computer has ended it.
  bool get over => link == LinkState.refused || link == LinkState.closed;

  /// Nothing is wrong, there is only nobody there.
  bool get away => link == LinkState.off || link == LinkState.lost && !reached;

  /// Somebody looks for the way to it at this moment.
  bool get seeks => link == LinkState.connecting || link == LinkState.lost || link == LinkState.off && order == 'restart';

  /// The task waits for a word of the user before it goes on.
  bool get halts => phase == Phase.paused && connected;

  /// This device may only watch. The computer passes over everything else without a word.
  bool get watches => machine?.viewOnly ?? false;

  /// What is said or typed here comes to somebody who carries it out.
  bool get serves => there && !watches;

  /// It has answered since it was opened here.
  bool get reached => machine != null;

  /// A voice will read the answers. Whoever types with a closed microphone reads them himself.
  bool readsAloud(AppState app) => app.speaks && (listening || aloud);
  String get name => device.name.isNotEmpty ? device.name : machine?.name ?? '';

  /// A task runs, or waits for something.
  bool get busy => waits || works(phase);
  static bool works(Phase phase) => switch (phase) {
    Phase.looking || Phase.thinking || Phase.acting || Phase.asking || Phase.paused => true,
    _ => false,
  };

  /// What stands on the screen. Between the end of a sentence and the first word from the computer Orion thinks.
  Phase get shown => waits ? Phase.thinking : phase;

  /// The answer is being written at this moment.
  bool get answers => (phase == Phase.thinking || phase == Phase.looking) && said?.who == Speaker.orion && !said!.ended;

  SessionState copy({
    Device? device,
    bool? glance,
    LinkState? link,
    int? ms,
    Machine? machine,
    Phase? phase,
    Sight? sight,
    bool? listening,
    bool? speech,
    Said? Function()? said,
    List<Figure>? figures,
    List<Part>? job,
    Question? Function()? question,
    Spending? spending,
    bool? hands,
    bool? typing,
    bool? asked,
    bool? waits,
    bool? aloud,
    bool? stopped,
    String? order,
    Mode? mode,
    Mode? Function()? wanted,
    bool? finger,
  }) => SessionState(
    device: device ?? this.device,
    glance: glance ?? this.glance,
    link: link ?? this.link,
    ms: ms ?? this.ms,
    machine: machine ?? this.machine,
    phase: phase ?? this.phase,
    sight: sight ?? this.sight,
    listening: listening ?? this.listening,
    speech: speech ?? this.speech,
    said: said == null ? this.said : said(),
    figures: figures ?? this.figures,
    job: job ?? this.job,
    question: question == null ? this.question : question(),
    spending: spending ?? this.spending,
    hands: hands ?? this.hands,
    typing: typing ?? this.typing,
    asked: asked ?? this.asked,
    waits: waits ?? this.waits,
    aloud: aloud ?? this.aloud,
    stopped: stopped ?? this.stopped,
    order: order ?? this.order,
    mode: mode ?? this.mode,
    wanted: wanted == null ? this.wanted : wanted(),
    finger: finger ?? this.finger,
  );

  @override
  List<Object?> get parts => [
    device,
    glance,
    link,
    ms,
    machine,
    phase,
    sight,
    listening,
    speech,
    said,
    figures,
    job,
    question,
    spending,
    hands,
    typing,
    asked,
    waits,
    aloud,
    stopped,
    order,
    mode,
    wanted,
    finger,
  ];
}

final sessionProvider = NotifierProvider<SessionNotifier, SessionState?>(SessionNotifier.new);

/// The open device: turns the core's events into what the session screen shows. Null when no device is open.
class SessionNotifier extends Notifier<SessionState?> {
  static const mostFigures = 4;

  /// How long "Done" stays before the screen is simply connected again.
  static const _doneFor = Duration(seconds: 4);

  /// How long a line waits for a voice that does not come: it was cut off, or its account is empty.
  static const _patience = Duration(milliseconds: 2500);

  Timer? _done, _next, _draft;
  int _key = 0;
  String _lastAsked = '';

  /// The core has not come to this device yet. What it tells until then is about the one before.
  bool _late = false;

  /// "Stop" came between the end of a sentence and its last words. They count only when the computer begins with them after all.
  bool _cut = false;
  Heard? _words;

  /// It was thrown away before the core had heard anything of it.
  bool _thrown = false;

  /// Another page lies over the session, where nothing says that the microphone is open.
  bool _covered = false;

  /// A new request has begun, the figures belong to the one before.
  bool _fresh = false;

  /// Steps and answers that wait until the voice is through with what stands on the screen.
  final _coming = <Said>[];
  Voice _voice = (id: -1, chars: 0, end: true);
  Watch? _view;
  bool _wantsPicture = true, _wantsVoice = false;

  /// The button for talking is held down, and the core knows it.
  bool _talks = false;

  /// The user has disconnected. Home opens nothing by itself then, until he does or the program starts anew.
  bool get left => _left;
  bool _left = false;

  @override
  SessionState? build() {
    final sub = ref.watch(coreProvider).events.listen(_on);
    ref.onDispose(() {
      sub.cancel();
      _still();
    });
    return null;
  }

  void _send(Command c) {
    if (ref.mounted) ref.read(coreProvider).send(c);
  }

  /// The same as a conversation, for screens with room for more than one line.
  TurnsNotifier get _turns => ref.read(turnsProvider.notifier);

  void _still() {
    for (final t in [_done, _next, _draft]) {
      t?.cancel();
    }
    _coming.clear();
  }

  void _on(CoreEvent e) {
    final s = state;
    if (s == null || _late && !_hasName(e)) return;
    switch (e) {
      case LinkChanged(:final id) when id != s.device.id:
        return;
      case LinkChanged(state: final link, :final ms):
        if (_late) ref.read(liveProvider).open();
        _late = false;
        // Nobody listens on the other side. An open microphone would be a trap.
        final over = link == LinkState.refused || link == LinkState.closed || link == LinkState.off, ends = over ? false : null;
        final next = s.copy(
          link: link,
          ms: ms,
          phase: over ? Phase.idle : null,
          waits: ends,
          question: over ? () => null : null,
          hands: ends,
          typing: ends,
          order: link == LinkState.direct || link == LinkState.relay ? '' : null,
          mode: over ? s.device.mode : null,
          wanted: over ? () => null : null,
        );
        state = next.there ? next : _quiet(next);
        if (over) {
          ref.read(liveProvider).clearMarks();
          _turns.phase(Phase.idle, works: false);
        }
        if (next.connected && !s.connected) _turns.mended();
      case MachineOpened(:final machine):
        final ends = machine.viewOnly ? false : null, next = s.copy(machine: machine, hands: ends, typing: ends);
        state = next.watches ? _quiet(next) : next;
        _greet();
      case PhaseChanged(:final phase):
        _phase(s, phase);
      case ListeningChanged(:final on, :final speech):
        // It was ordered in time and opens too late.
        if (on && (!s.serves || s.hands || s.glance || _covered)) return _send(const Listen(false));
        if (speech && !s.speech) _uncut();
        state = s.copy(listening: on, speech: speech);
        _draft?.cancel();
        // What was only a noise never gets its final words.
        if (!speech) _draft = Timer(const Duration(seconds: 4), _forgetDraft);
      case Heard():
        _heard(s, e);
      case Requested():
        _turns.sent();
        state = s.copy(waits: !SessionState.works(s.phase));
      case Say():
        _turns.say(e.id, e.text, end: e.end);
        _say(s, e);
      case Spoken():
        _spoken(e);
      case Mark():
        _turns.mark(e);
      case Did(:final step):
        _turns.did(step);
        _did(s, step);
      case ValueRead(:final figure):
        _turns.value(figure);
        final now = _fresh ? const <Figure>[] : s.figures;
        _fresh = false;
        final all = [
          for (final f in now)
            if (f.label != figure.label) f,
          figure,
        ];
        state = s.copy(figures: all.length > mostFigures ? all.sublist(all.length - mostFigures) : all);
      case JobChanged(:final parts):
        _turns.job(parts);
        state = s.copy(job: parts);
      case SightChanged(:final id, :final why):
        // It stays through a break: what is told only once still holds then.
        if (id != s.device.id) return;
        if (why != Sight.clear) ref.read(liveProvider).clearMarks();
        state = s.copy(sight: why);
      case ModeChanged(:final id, :final mode, :final wanted):
        final ends = wanted == null ? null : false;
        if (id == s.device.id) _put(s.copy(mode: mode, wanted: () => wanted, typing: ends, hands: ends));
      case Confirm(:final question):
        // The one that is open can be told again. Somebody who has said yes to it still owes his finger.
        _put(s.copy(question: () => question, typing: false, hands: false, finger: s.question == question ? null : false));
      case TouchNeeded(:final id):
        if (s.question?.id == id) state = s.copy(finger: true);
      case Settled(:final id):
        // The "yes" that has settled it is no request.
        _turns.notSent();
        if (s.question?.id == id) state = s.copy(question: () => null);
      case Cost(:final spending):
        state = s.copy(spending: spending);
      case Troubled(:final fault):
        // The others are about this device and stand on its own pages.
        if (fault.place == Place.pair || fault.place == Place.key || fault.place == Place.host && fault.what != Trouble.machine) return;
        if (fault.place == Place.link || fault.place == Place.model) state = s.copy(waits: false);
        notice(fault);
      case DevicesChanged(:final list):
        for (final d in list) {
          if (d.id == s.device.id) state = s.copy(device: d);
        }
      default:
    }
  }

  /// Names its device, or is about this side.
  static bool _hasName(CoreEvent e) => e is LinkChanged || e is ModeChanged || e is SightChanged || e is ListeningChanged || e is Troubled || e is DevicesChanged;

  /// After every connection the host knows nothing about this screen yet.
  void _greet() {
    if (_view != null) _send(_view!);
    _openVoice(state!);
  }

  /// Opens the microphone for somebody who wants to be heard, but only where he sees that it is open. What is said behind a hidden window is not
  /// meant for it either.
  void _openVoice(SessionState s) {
    if (_wantsVoice && System.hears && s.connected && s.serves && !s.hands && !_covered && !hidden) _send(const Listen(true));
  }

  SessionState _quiet(SessionState s) {
    if (s.listening) _send(const Listen(false));
    return s.copy(listening: false, speech: false);
  }

  /// The microphone rests while the own hands are on the other screen. It opens again before anything else happens, so that a question is also said.
  void _put(SessionState next) {
    final had = state!.hands;
    if (had && !next.hands) _openVoice(next);
    state = next.hands && !had ? _quiet(next) : next;
  }

  /// Nobody sees the window: it is minimised, or another program is in front of it.
  static bool get hidden => const {AppLifecycleState.hidden, AppLifecycleState.paused}.contains(WidgetsBinding.instance.lifecycleState);

  void _phase(SessionState was, Phase phase) {
    _done?.cancel();
    if (SessionState.works(phase)) {
      if (_words case final e?) {
        _uncut();
        _heard(was, e);
      }
    }
    final s = state!;
    if (phase == Phase.done || phase == Phase.failed) {
      _done = Timer(_doneFor, () {
        final now = state;
        if (now != null && now.phase == phase) state = now.copy(phase: Phase.idle, stopped: false);
      });
    }
    if (phase == Phase.done || phase == Phase.failed || phase == Phase.idle) {
      ref.read(liveProvider).clearMarks();
      if (ref.read(historyProvider(s.device.id).exists)) ref.read(historyProvider(s.device.id).notifier).refresh();
    }
    _turns.phase(phase, works: SessionState.works(phase), stopped: s.stopped);
    state = s.copy(phase: phase, waits: false, question: phase == Phase.asking || phase == Phase.paused ? null : () => null);
  }

  void _uncut() {
    _cut = _thrown = false;
    _words = null;
  }

  void _heard(SessionState s, Heard e) {
    if (_cut) {
      if (e.last) _words = e;
      // Only now does the core know the sentence that was thrown away before its first word was heard.
      if (_thrown && e.text.trim().isNotEmpty) _send(const Stop());
      _thrown = false;
      return;
    }
    final old = s.said, goesOn = old != null && old.who == Speaker.user && !old.ended;
    if (e.text.trim().isEmpty) {
      _turns.drop();
      if (goesOn) state = s.copy(said: () => null);
      return;
    }
    _coming.clear();
    _turns.heard(e.text, settled: e.last ? e.text.length : unitsOf(e.text, e.settled), ended: e.last);
    state = s.copy(
      asked: true,
      aloud: e.last ? true : null,
      stopped: e.last ? false : null,
      said: () => Said(Speaker.user, e.text, key: goesOn ? old.key : ++_key, settled: e.last ? e.text.length : unitsOf(e.text, e.settled), ended: e.last),
    );
    if (e.last) _begin(e.text);
  }

  void _forgetDraft() {
    _turns.drop();
    final said = state?.said;
    if (said != null && said.who == Speaker.user && !said.ended) state = state!.copy(said: () => null);
  }

  void _begin(String text) {
    _lastAsked = text;
    _fresh = true;
  }

  void _dropOldFigures(SessionState s) {
    if (_fresh && s.figures.isNotEmpty) state = s.copy(figures: const []);
    _fresh = false;
  }

  /// Every answer has a number of its own. One request can have several, with steps between them.
  void _say(SessionState s, Say e) {
    bool same(Said? l) => l != null && l.who == Speaker.orion && l.id == e.id;
    Said more(Said l) => Said(Speaker.orion, l.text + e.text, key: l.key, id: l.id, ended: e.end);
    final waits = _coming.indexWhere(same);
    if (same(s.said)) {
      state = s.copy(said: () => more(s.said!));
    } else if (waits >= 0) {
      _coming[waits] = more(_coming[waits]);
    } else if (e.text.isNotEmpty) {
      _dropOldFigures(s);
      _line(Said(Speaker.orion, e.text, key: ++_key, id: e.id, ended: e.end));
    }
  }

  void _did(SessionState s, Step step) {
    if (!step.counts) return;
    _dropOldFigures(s);
    if (step.deed == Deed.power && step.ok && step.name != 'lock') state = state!.copy(order: step.name);
    _line(Said(Speaker.deed, step.deed == Deed.run ? plainOutput(step.detail) : '', key: ++_key, step: step));
  }

  /// Shows a line at once, or as soon as the voice is through with the one on the screen.
  void _line(Said line) {
    if (_coming.isEmpty && !_isRead(state!.said)) {
      state = state!.copy(said: () => line);
      return;
    }
    // Of several steps only the newest is worth the wait.
    if (line.who == Speaker.deed && _coming.isNotEmpty && _coming.last.who == Speaker.deed) _coming.removeLast();
    _coming.add(line);
    _wait();
  }

  /// The voice is still at this answer, or has yet to come to it. The numbers of the answers grow.
  bool _isRead(Said? l) {
    if (l == null || l.who != Speaker.orion || !state!.readsAloud(ref.read(appProvider))) return false;
    if (_voice.id != l.id) return _voice.id < l.id;
    return !_voice.end && unitsOf(l.text, _voice.chars) < l.text.trimRight().length - 1;
  }

  void _wait() {
    _next?.cancel();
    if (_coming.isEmpty) return;
    _next = Timer(_isRead(state!.said) || _isRead(_coming.first) ? _patience : const Duration(milliseconds: 500), _advance);
  }

  void _advance() {
    if (state == null || _coming.isEmpty) return;
    final line = _coming.removeAt(0);
    state = state!.copy(said: () => line);
    _wait();
  }

  void _spoken(Spoken e) {
    _voice = (id: e.id, chars: e.chars, end: e.end);
    final reached = e.end ? -1 : _coming.indexWhere((l) => l.who == Speaker.orion && l.id == e.id);
    if (reached < 0) return _wait();
    // What stood between the two answers has been overtaken.
    _coming.removeRange(0, reached);
    _advance();
  }

  // What the user does

  void open(Device device) {
    final s = state;
    if (s == null || s.device.id != device.id) return _connect(device);
    if (s.glance) {
      _wantsVoice = _handsFree;
      _covered = false;
      state = s.copy(glance: false);
    }
    // It has let this device in again, with a new code.
    if (s.link == LinkState.refused || s.link == LinkState.closed) return openAgain();
    // The core knows now that somebody works here, and tells everything again. With that the microphone opens.
    if (s.glance) _send(Open(device.id));
  }

  /// Home shows a device, and nobody has asked for it. One that was in use elsewhere, or did not let this one in, is tried once more.
  void look(Device device) {
    final s = state;
    if (s == null) return _connect(device, glance: true);
    if (s.glance && s.device.id == device.id && (s.link == LinkState.refused || s.link == LinkState.closed)) openAgain();
  }

  /// Back on home. The device stays open and its work goes on, but nobody is heard any more.
  void glance() {
    final s = state;
    if (s == null || s.glance) return;
    talk(down: false);
    // It may have been told to open and not have done so yet.
    if (_wantsVoice && !s.listening) _send(const Listen(false));
    _wantsVoice = false;
    state = _quiet(s).copy(glance: true, hands: false, typing: false, wanted: () => null);
  }

  bool get _handsFree {
    final app = ref.read(appProvider);
    return app.settings.handsFree && app.hears;
  }

  void _connect(Device device, {bool glance = false}) {
    if (state != null) leave();
    _late = true;
    _lastAsked = '';
    _uncut();
    _wantsVoice = !glance && _handsFree;
    _left = false;
    _wantsPicture = true;
    _view = null;
    _covered = false;
    _fresh = false;
    _voice = (id: -1, chars: 0, end: true);
    _turns.begin();
    state = SessionState(device: device, glance: glance, mode: device.mode);
    _send(Open(device.id, look: glance));
  }

  /// Tries again after the connection was refused, closed or lost. A microphone that is open stays open meanwhile, and nobody tells it again.
  void openAgain() {
    final s = state;
    if (s == null) return;
    state = SessionState(device: s.device, glance: s.glance, mode: s.device.mode, listening: s.listening);
    _send(Open(s.device.id, look: s.glance));
  }

  /// Disconnects. With `soon` home may look at a device again by itself.
  void leave({bool soon = false}) {
    final s = state;
    if (s == null) return;
    _left = !soon;
    if (s.busy) _send(const Stop());
    if (s.listening) _send(const Listen(false));
    // With it the core lets go of the microphone, also when the button is still held down.
    _send(const Leave());
    _talks = false;
    _still();
    state = null;
    _turns.clear();
    ref.read(liveProvider).clear();
  }

  /// Home has let go of it by itself: nobody looks any more. Work that goes on keeps it open.
  void lookAway() {
    if (ref.mounted && state != null && state!.glance && !state!.busy) leave(soon: true);
  }

  void ask(String text) {
    final s = state, t = text.trim();
    if (s == null || t.isEmpty) return;
    _coming.clear();
    _uncut();
    _begin(t);
    _turns.asked(t);
    state = s.copy(
      asked: true,
      typing: false,
      // What is added to a spoken request is a part of it.
      aloud: s.aloud && s.busy,
      stopped: false,
      said: () => Said(Speaker.user, t, key: ++_key, settled: t.length),
    );
    _send(Ask(t));
  }

  /// Without a text it is the last request once more. Where nothing was asked there is only the connection to try again, and after its end nobody
  /// looks for it by himself.
  void askAgain([String text = '']) {
    final t = text.isNotEmpty ? text : _lastAsked, link = state?.link;
    if (t.isEmpty || link == LinkState.closed || link == LinkState.refused) openAgain();
    ask(t);
  }

  /// Ends the task, the voice and a sentence that is not certain yet. The screen shows it at once, the host confirms it.
  void stop() {
    final s = state, l = s?.said;
    if (s == null) return;
    _send(const Stop());
    _coming.clear();
    _uncut();
    _cut = l != null && l.who == Speaker.user && !l.ended && !s.speech;
    ref.read(liveProvider).clearMarks();
    if (_cut) _turns.drop();
    state = s.copy(question: () => null, waits: false, stopped: s.busy, said: _cut ? () => null : null);
  }

  /// Throws away what he is saying at this moment. The core has no word for this alone, so it is offered only while nothing runs.
  void unsay() {
    final s = state, l = s?.said;
    if (s == null) return;
    _uncut();
    _cut = true;
    final heard = l != null && l.who == Speaker.user && !l.ended;
    _thrown = !heard;
    _send(const Stop());
    talk(down: false);
    _turns.drop();
    state = state!.copy(speech: false, said: heard ? () => null : null);
  }

  void resume() => _send(const Resume());

  /// Says something that this side found out by itself.
  void notice(Fault fault) {
    if (state == null) return;
    _coming.clear();
    _turns.trouble(fault);
    state = state!.copy(
      said: () => Said(Speaker.notice, '', key: ++_key, fault: fault),
    );
  }

  /// Says a sentence of the interface. The core knows whether the user is speaking with it and wants to hear one.
  void sayAloud(String text) => _send(Speak(text));

  /// The question is the one that the user has seen. Another one may have come since. With `session` it holds for every step of this kind, until the
  /// connection ends.
  void answer(Question q, {required bool yes, bool session = false}) {
    if (state?.question != q) return;
    state = state!.copy(question: () => null);
    _send(Answer(q.id, yes: yes, session: session));
  }

  void setMode(Mode mode) {
    final s = state;
    if (s == null) return;
    state = s.copy(mode: mode, wanted: () => null);
    ref.read(appProvider.notifier).setMode(s.device.id, mode);
  }

  /// Shows what a mode means before it is given, or takes that back.
  void want(Mode? mode) {
    final s = state;
    if (s != null && (mode == null || s.connected)) state = s.copy(wanted: () => mode);
  }

  /// What cannot be now, because nobody is there or it would not be seen, happens as soon as it can.
  void listen(bool on) {
    _wantsVoice = on;
    final s = state;
    if (s == null || on && (!s.serves || s.hands || _covered || hidden)) return;
    _send(Listen(on));
    // Shown at once: a button that waits feels broken.
    state = s.copy(listening: on, speech: on ? null : false);
  }

  void talk({required bool down}) {
    if (_talks == down || down && !(state?.serves ?? false)) return;
    _talks = down;
    if (down) _uncut();
    down ? _turns.pressed() : _turns.lifted();
    _send(Talk(down: down));
  }

  /// The microphone rests for as long as another page lies over the session.
  void cover(bool on) {
    final s = state;
    if (s == null || on == _covered) return;
    _covered = on;
    on ? state = _quiet(s) : _openVoice(s);
  }

  void hush() => _send(const Hush());

  void setHands(bool on) {
    final s = state;
    if (s != null && s.hands != on && !(on && (!s.connected || s.watches))) _put(s.copy(hands: on, typing: false));
  }

  void setTyping(bool on) {
    final s = state;
    if (s == null || on && !s.serves) return;
    if (on && !s.typing && s.connected) _send(const Soon());
    state = s.copy(typing: on);
  }

  /// Without a new picture nobody sees what he does. Only what is still held down is let go.
  void hand(Hand command) {
    if (state?.sight == Sight.clear || command.fields['kind'] == 'up') _send(command);
  }

  /// Tells the host how large the picture is here, in real pixels. For a glance a small one is enough, a few times a second.
  void show(Size pixels, String kind) {
    final few = state?.glance ?? false, size = few && pixels.width > 1280 ? pixels * (1280 / pixels.width) : pixels;
    final v = Watch(on: _wantsPicture && !size.isEmpty, w: size.width.round(), h: size.height.round(), fps: few || kind == 'saving' ? 10 : 30);
    if (_view?.w == v.w && _view?.h == v.h && _view?.on == v.on && _view?.fps == v.fps) return;
    _view = v;
    if (state?.machine != null) _send(v);
  }

  /// The program went to the background or came back.
  void awake(bool on) {
    if (state == null) return;
    final v = _view;
    _wantsPicture = on;
    if (v != null) {
      _view = Watch(on: on, w: v.w, h: v.h, fps: v.fps);
      _send(_view!);
    }
    // Without a connection there is nobody to talk to. The microphone opens again with the next one.
    if (on) return _openVoice(state!);
    if (_wantsVoice) _send(const Listen(false));
  }
}
