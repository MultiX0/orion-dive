import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/live.dart';
import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/bar.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/light.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../design/waves.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import '../devices/home_picture.dart';
import '../devices/news.dart';
import '../hands/hands.dart';
import '../pairing/enter_code.dart';
import 'camera.dart';
import 'layout.dart' show Aside;
import 'phone_sheets.dart';
import 'places.dart';
import 'pointing.dart';
import 'session_screen.dart';
import 'session_state.dart';
import 'talk.dart';
import 'turn_view.dart';
import 'turns.dart';
import 'window.dart';

/// The session on a phone that stands upright: the computer as a picture that comes as close as it has to, and under it a conversation.
class PhoneView extends ConsumerStatefulWidget {
  const PhoneView(this.page, this.session, {super.key});
  final SessionScreenState page;
  final SessionState session;
  @override
  ConsumerState<PhoneView> createState() => _PhoneViewState();
}

class _PhoneViewState extends ConsumerState<PhoneView> {
  SessionScreenState get page => widget.page;

  /// The conversation begins this far over the lower edge of the picture, so that it goes behind its round corners.
  static const _under = 10.0;

  /// How much of the computer is left to see while words need the room.
  static const _little = 120.0;

  late final Live _live = ref.read(liveProvider);
  late final Camera _camera = Camera(_live);
  final _scroll = ScrollController();

  /// Where the picture ends, from the upper edge of the conversation.
  final _edge = ValueNotifier<double>(0);
  double _k = 1, _restHigh = 218;

  /// How high the sheet is that lies over the page. The picture keeps out of its way.
  double _sheet = 0;

  /// The user looks through what was said before.
  bool _up = false;

  /// A voice reads the answer.
  bool _aloud = false;

  /// The small key beside "Stop" is held, and not the wide one.
  bool _beside = false;

  /// A sheet lay over the page, and "Stop" stood beside the name. What comes to light under them takes no finger for a moment: whoever touches
  /// twice means what was there before.
  bool _sheeted = false, _stopping = false;
  Timer? _rests;
  int? _newest;
  int _did = 0;
  double _hands = 0;

  /// The last times that a word took to the computer and back.
  final _ms = <int>[];

  @override
  void initState() {
    super.initState();
    _camera.high.addListener(_low);
    _camera.near.addListener(_again);
    _live.spoken.addListener(_voice);
    _scroll.addListener(_scrolled);
    page.lens.addListener(_pinched);
    _aloud = !_live.spoken.value.end;
  }

  @override
  void dispose() {
    _live.spoken.removeListener(_voice);
    page.lens.removeListener(_pinched);
    _rests?.cancel();
    _camera.dispose();
    _scroll.dispose();
    _edge.dispose();
    super.dispose();
  }

  void _low() => _edge.value = (_camera.high.value - _under) * _k;

  /// Draws the page again, also when it was told so while a frame was being made.
  void _again() {
    if (!mounted) return;
    if (SchedulerBinding.instance.schedulerPhase == SchedulerPhase.persistentCallbacks) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _again());
    } else {
      setState(() {});
    }
  }

  void _voice() {
    final on = !_live.spoken.value.end;
    if (on == _aloud) return;
    _aloud = on;
    _again();
  }

  void _scrolled() {
    final at = _scroll.position, up = at.pixels < (_up ? -6 : -44) * _k;
    if (up != _up) {
      _up = up;
      _again();
    }
    if (at.hasContentDimensions && at.pixels - at.minScrollExtent < 500 * _k && !widget.session.watches) {
      ref.read(historyProvider(widget.session.device.id).notifier).older();
    }
  }

  /// Under the user's hands the picture becomes higher the closer it comes, until it has all the room there is.
  double _high() => min(pictureMost, _restHigh * page.lens.zoom);

  void _pinched() {
    if (widget.session.hands && (_high() - _hands).abs() > 0.5) _again();
  }

  /// Back to what is said now.
  void _settle() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (!mounted || !_scroll.hasClients || _scroll.offset == 0) return;
    Calm.of(context) ? _scroll.jumpTo(0) : _scroll.animateTo(0, duration: Motion.short, curve: Motion.enter);
  });

  void _hold(bool down) {
    // The phone was turned under the finger, and the other page has another key. Whoever still speaks presses again.
    if (!mounted) return page.letGo();
    // Without a voice the key only says what is missing.
    if (!ref.read(appProvider).hears) {
      if (down) page.microphone();
      return;
    }
    page.hold(down);
    setState(() {});
  }

  void _rest({required bool sheet, required bool stop}) {
    if (_sheeted && !sheet || _stopping && !stop) {
      _rests?.cancel();
      _rests = Timer(const Duration(milliseconds: 250), () {
        _rests = null;
        _again();
      });
    }
    _sheeted = sheet;
    _stopping = stop;
  }

  /// The finger went to the cross at the side.
  void _throwAway() {
    page.session.unsay();
    page.letGo();
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.session, w = Words.of(context), app = ref.watch(appProvider), calm = Calm.of(context), m = s.machine;
    final size = MediaQuery.sizeOf(context), safe = MediaQuery.viewPaddingOf(context), k = _k = Room.of(context).k;
    final still = ref.watch(stillProvider), old = still.id == s.device.id ? still.image.value : null;
    final aspect = m != null && m.w > 0 && m.h > 0
        ? m.w / m.h
        : old != null
        ? old.width / old.height
        : 16 / 9;
    final rest = pictureAtRest(size, safe, k, aspect);
    _restHigh = rest.height / k;

    final asked = page.question(s), topic = page.topic, q = topic is Question ? topic : null;
    final menu = asked == null && page.aside == Aside.menu, sheet = asked != null || menu;
    // Stop is never further away than one touch, also when something else has the place of the bar.
    final stop = s.busy && (sheet || s.typing || s.hands);
    _rest(sheet: sheet, stop: stop);
    final keyboard = s.typing || s.hands ? MediaQuery.viewInsetsOf(context).bottom : 0.0;
    final low = keyboard > 0 ? keyboard + 8 * k : barLow(safe, k), bar = low + 64 * k;

    final turns = ref.watch(turnsProvider), since = turns.since, past = s.watches ? null : ref.watch(historyProvider(s.device.id)).list;
    final all = [
      for (final p in (past ?? const <Past>[]).reversed)
        if (since == null || p.time.isBefore(since)) Turn.past(p),
      ...turns.list,
    ];
    final now = turns.list.lastOrNull, loud = now?.loud ?? false, talks = loud || page.talking || s.listening && s.connected && !s.busy, reads = _aloud && app.speaks;
    if (now?.key != _newest) {
      _newest = now?.key;
      _did = 0;
      _settle();
    }
    if (now != null && now.did.length > _did) {
      _did = now.did.length;
      _camera.did();
    }
    if (s.ms > 0 && s.ms != _ms.lastOrNull) {
      _ms.add(s.ms);
      if (_ms.length > 24) _ms.removeAt(0);
    }

    // What the picture may have. A sheet begins a little under it, and otherwise there is always room for some words.
    final free = (size.height - rest.top - (sheet ? _sheet + 16 * k : bar + 150 * k)) / k;
    final most = free.clamp(sheet ? 96.0 : 160.0, pictureMost);
    _hands = _high();
    final whole = min(sheet || s.hands ? most : pictureMost, s.typing && keyboard > 0 || _up && !sheet ? min(_little, _restHigh) : _restHigh);
    final close = s.hands ? min(_hands, max(160.0, (size.height - rest.top - bar - 70 * k) / k)) : most;
    final warm = q != null && (q.undo == Undo.never || q.touch || q.effect == Effect.pay) || topic == Mode.full;
    _camera.place(
      screen: m != null && m.w > 0 && m.h > 0 ? Size(m.w.toDouble(), m.h.toDouble()) : Size(1080 * aspect, 1080),
      whole: Size(rest.width / k, whole),
      close: Size(pictureWide, close),
      runs: s.busy,
      asks: asked != null,
      warms: warm,
      calm: calm,
      jumps: page.resized,
      lens: s.hands ? page.lens : null,
      k: k,
    );
    _low();
    final near = _camera.near.value, ratio = MediaQuery.devicePixelRatioOf(context);
    final sharp = (s.busy || s.hands) && m != null && m.w > 0 ? Size(m.w / ratio, m.h / ratio) : rest.size;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) page.sees(sharp, app.settings.picture);
    });

    final light = Rect.fromLTWH(near ? (size.width - pictureWide * k) / 2 : rest.left, rest.top, near ? pictureWide * k : rest.width, (near ? close : whole) * k);
    return LampHere(
      Lamp(
        hues: _live.hues,
        at: light,
        tint: warm ? WallLight.warm : WallLight.cool,
        strength: talks
            ? 0.34
            : warm
            ? 0.92
            : 1,
      ),
      child: TideHere(
        Tide(
          scale: 1.15 * k,
          lift: talks || reads ? barLow(safe, k) + keyboard + 4 * k : -60 * k,
          strength: !sheet && !s.hands && (talks || reads) ? 1 : 0,
          most: (talks ? 312 : 190) * k + keyboard,
          awake: talks || reads,
        ),
        child: Stack(
          children: [
            Positioned.fill(
              top: rest.top + _under * k,
              child: IgnorePointer(
                ignoring: sheet || s.hands,
                child: ExcludeFocus(
                  excluding: sheet || s.hands,
                  child: ExcludeSemantics(
                    excluding: sheet || s.hands,
                    child: AnimatedOpacity(
                      // Over a question it still stands what was asked for, as far as there is room.
                      opacity: s.hands ? 0 : (sheet ? 0.6 : 1),
                      duration: Motion.quick,
                      child: _talk(s, w, all, now, loud: loud, bar: bar + (talks ? 96 * k : 16 * k), gone: sheet ? _sheet : low + 40 * k, k: k),
                    ),
                  ),
                ),
              ),
            ),
            AnimatedBuilder(
              animation: _camera,
              builder: (context, child) {
                final window = _camera.value.window * k;
                return Positioned(left: (size.width - window.width) / 2, top: rest.top, width: window.width, height: window.height, child: child!);
              },
              child: _picture(s, w, app, dark: talks && !s.busy, takes: _rests == null && asked == null && s.connected && !s.watches && s.sight == Sight.clear, k: k),
            ),
            if (menu)
              Positioned.fill(
                child: Semantics(
                  button: true,
                  label: w.close,
                  child: GestureDetector(behavior: HitTestBehavior.opaque, onTap: _closeMenu),
                ),
              ),
            Positioned(
              top: safe.top,
              left: 0,
              right: 0,
              height: headHigh * k,
              child: _head(s, w, now, near: near, asks: asked != null, menu: menu, stop: stop, k: k),
            ),
            if (s.hands && page.keyboard) ...[
              Positioned(
                left: pictureLeft * k,
                right: pictureLeft * k,
                bottom: bar + 8 * k,
                child: Glass(
                  radius: 18 * k,
                  child: KeyRow(keys: page.keys),
                ),
              ),
              Positioned(
                left: 0,
                bottom: 0,
                width: 1,
                height: 1,
                child: ScreenKeyboard(keys: page.keys, focus: page.soft),
              ),
            ],
            Positioned(
              left: pictureLeft * k,
              right: pictureLeft * k,
              bottom: low,
              child: IgnorePointer(
                ignoring: sheet || _rests != null,
                child: ExcludeFocusTraversal(
                  excluding: sheet,
                  child: AnimatedOpacity(
                    opacity: sheet ? 0 : 1,
                    duration: Motion.quick,
                    child: _bar(s, w, app, reads: reads, k: k),
                  ),
                ),
              ),
            ),
            Positioned.fill(
              top: rest.top + 96 * k,
              child: _Comes(
                child: asked != null
                    ? Measured(
                        key: ValueKey(topic),
                        onHigh: _sheetIs,
                        child: QuestionSheet(page, s, asked: asked, topic: topic!, most: size.height - rest.top - 150 * k, k: k),
                      )
                    : menu
                    ? Measured(
                        key: const ValueKey('menu'),
                        onHigh: _sheetIs,
                        child: ComputerSheet(page, s, ms: _ms, most: size.height - rest.top - 112 * k, onClose: _closeMenu, k: k),
                      )
                    : null,
              ),
            ),
          ],
        ),
      ),
    );
  }

  void _sheetIs(double high) {
    if ((high - _sheet).abs() < 0.5) return;
    _sheet = high;
    _again();
  }

  void _closeMenu() {
    // The page itself has to know, because its "Back" closes the sheet too.
    if (page.aside == Aside.menu) page.menu(modes: page.toModes);
    page.root.requestFocus();
  }

  /// What was said and done, the newest under the picture.
  Widget _talk(SessionState s, Words w, List<Turn> all, Turn? now, {required bool loud, required double bar, required double gone, required double k}) {
    final clock = ref.watch(nowProvider)(), apart = page.apart(s, w);
    String day(int i) {
      final at = all[i].at;
      if (at == null) return '';
      final before = i == 0 ? clock : all[i - 1].at ?? at, here = w.day(at, clock);
      return here == w.day(before, clock) ? '' : here;
    }

    // Where no request says how things stand, the page does.
    final quiet = s.link == LinkState.lost && s.reached || s.link == LinkState.off;
    final Widget? last = apart != null
        ? (quiet ? _Hint(apart, k: k) : Telling(apart, k: k))
        : s.phase == Phase.paused
        ? Telling(w.pausedWhy, k: k)
        : (s.listening || page.talking) && !loud && !s.busy
        ? _Hint(w.sayHint, large: true, k: k)
        : all.isEmpty && s.connected && s.serves && !s.busy
        ? _Hint(ref.watch(appProvider.select((a) => a.hears)) ? w.holdHint : w.writeHint, k: k)
        : null;
    return ClipRect(
      child: TweenAnimationBuilder(
        tween: Tween(end: gone),
        duration: Calm.of(context) ? Duration.zero : Motion.long,
        curve: Motion.enter,
        builder: (context, gone, child) => Fades(controller: _scroll, bottom: 32 * k, gone: gone, child: child),
        child: Scrollable(
          controller: _scroll,
          physics: const AlwaysScrollableScrollPhysics(),
          viewportBuilder: (context, offset) => TalkPort(
            offset: offset,
            top: _edge,
            low: bar,
            gap: (18 + (all.isEmpty ? 6 : 0)) * k,
            // While he talks, and before he has, what was said last keeps its place.
            from: now == null || loud || now.silent && now.sayings.isEmpty ? null : all.length - 1,
            holds: _up,
            children: [
              for (final (i, t) in all.indexed)
                TurnView(
                  t,
                  key: ValueKey(t.key),
                  session: s,
                  newest: i == all.length - 1,
                  fresh: t == now,
                  pale: loud && t != now,
                  day: day(i),
                  k: k,
                  follows: () => !_up,
                  onRepair: (f) => page.act(() => page.mend(f)),
                ),
              if (last != null)
                Padding(
                  key: const ValueKey('last'),
                  padding: EdgeInsets.fromLTRB(20 * k, 0, 20 * k, 24 * k),
                  child: Rise(child: last),
                ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _picture(SessionState s, Words w, AppState app, {required bool dark, required bool takes, required double k}) {
    // While nothing is connected the last picture is old, and says so by being dark. Words over it need more of that.
    final why = s.connected ? w.noPicture(s.sight) : '', gone = !s.connected || why.isNotEmpty;
    final picture = ClipRRect(
      borderRadius: BorderRadius.circular(corner * k),
      child: Stack(
        fit: StackFit.expand,
        children: [
          HomePicture(
            id: s.device.id,
            open: false,
            lit: false,
            waits: !s.over && !s.away && why.isEmpty,
            sign: why.isNotEmpty
                ? null
                : s.away || s.over
                ? Signs.wifiSlash
                : Signs.desktop,
            k: k,
          ),
          ValueListenableBuilder(
            valueListenable: _live.seen,
            builder: (context, seen, child) => AnimatedOpacity(opacity: seen ? 1 : 0, duration: Motion.short, child: child),
            child: RepaintBoundary(
              child: CustomPaint(
                painter: WindowPainter(picture: _live.picture, fold: _camera, screen: _camera.screen, k: k),
                foregroundPainter: gone ? null : PointingPainter(_camera, k: k, marks: app.settings.marks && !s.hands),
                child: const SizedBox.expand(),
              ),
            ),
          ),
          AnimatedContainer(
            duration: Motion.short,
            color: Color(
              why.isNotEmpty
                  ? 0xCC09090B
                  : gone
                  ? 0xA609090B
                  : dark
                  ? 0x80060A0E
                  : 0x00060A0E,
            ),
          ),
          IgnorePointer(child: CustomPaint(painter: _Rim(corner * k))),
        ],
      ),
    );
    final screen = Stack(
      fit: StackFit.expand,
      clipBehavior: Clip.none,
      children: [
        picture,
        if (why.isNotEmpty)
          // The picture of a screen that stands upright is narrower than a sentence needs.
          OverflowBox(
            minWidth: 0,
            maxWidth: pictureWide * k,
            child: Padding(
              padding: EdgeInsets.all(24 * k),
              child: Text(
                why,
                style: type(17 * k, why, height: 25 / 17),
                textAlign: TextAlign.center,
              ),
            ),
          ),
      ],
    );
    if (s.hands) {
      return HandPad(
        lens: page.lens,
        keys: page.keys,
        send: page.session.hand,
        remoteWidth: (s.machine?.w ?? 1920).toDouble(),
        onPointer: (at) => _live.pointer.value = at,
        focus: page.pad,
        grabs: !page.keyboard,
        idle: gone,
        child: screen,
      );
    }
    return Semantics(
      container: true,
      label: w.screenOf(s.name),
      image: true,
      button: takes,
      onTap: takes ? page.takeOver : null,
      child: GestureDetector(behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: takes ? page.takeOver : null, child: screen),
    );
  }

  /// Which computer it is, how it stands with it, and at the end the way to all of its screen.
  Widget _head(SessionState s, Words w, Turn? now, {required bool near, required bool asks, required bool menu, required bool stop, required double k}) {
    final parts = now == null || now.over ? const <Part>[] : now.job, at = parts.indexWhere((p) => p.state == PartState.doing);
    final state = s.connected && s.watches && !s.busy
        ? w.viewOnly
        : s.connected && s.phase == Phase.acting && at >= 0
        ? w.workingAt(at + 1, parts.length)
        : w.state(s.link, s.shown, speech: s.speech, answers: s.answers || _aloud, stopped: s.stopped, reached: s.reached, order: s.order);
    // Beside a question there is no room for it, and the question itself says why it came.
    final mode = s.connected && !s.watches && !asks ? w.modeName(s.mode) : '', full = s.mode == Mode.full;
    final color = !s.connected
        ? Tone.off
        : asks
        ? Tone.warm
        : s.busy || s.speech || s.listening || page.talking || _aloud
        ? Tone.accent
        : Tone.good;
    final phone = defaultTargetPlatform == TargetPlatform.android || defaultTargetPlatform == TargetPlatform.iOS;
    final Widget end = stop
        ? SizedBox(
            key: const ValueKey('stop'),
            width: max(104 * k, WideKey.whiteFor(context, w.stop, k)),
            child: WideKey(w.stop, sign: Signs.stopFill, look: KeyLook.white, atOnce: true, high: 44 / min(1, k), k: k, onTap: page.session.stop),
          )
        : s.hands
        ? const SizedBox(key: ValueKey('none'))
        : near
        ? Press(
            key: const ValueKey('map'),
            onTap: _camera.away,
            label: w.wholeScreen,
            builder: (context, t) => _Map(_live, _camera, lit: t.lit, k: k),
          )
        : phone && s.connected && !asks
        ? BarSign(Signs.arrowsOut, key: const ValueKey('full'), label: w.fullScreen, size: 23, k: k, onTap: () => page.turn(aside: true))
        : const SizedBox(key: ValueKey('none'));
    return Row(
      children: [
        BackSign(label: w.back, onTap: asks ? null : page.back, k: k),
        Expanded(
          child: Press(
            onTap: asks || s.hands ? null : page.menu,
            label: [s.name, state, if (mode.isNotEmpty) mode].join(', '),
            align: AlignmentDirectional.centerStart,
            min: Size(double.infinity, 48 * k),
            builder: (context, t) => Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Flexible(
                      child: Text(
                        s.name,
                        style: type(19 * k, s.name, weight: FontWeight.w600, color: t.lit ? Tone.accent : Tone.text, height: 23 / 19),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                    if (!asks && !s.hands) ...[
                      SizedBox(width: 7 * k),
                      AnimatedRotation(
                        turns: menu ? 0.5 : 0,
                        duration: Calm.of(context) ? Duration.zero : Motion.short,
                        curve: Motion.enter,
                        child: Icon(Signs.caretDownBold, size: 13 * k, color: Tone.second),
                      ),
                    ],
                  ],
                ),
                SizedBox(height: 1 * k),
                LayoutBuilder(
                  builder: (context, box) {
                    final scaler = MediaQuery.textScalerOf(context), spoken = widthOf(state, _small(state), scaler).ceilToDouble() + 1;
                    // The state comes first. Without room for its word the mode keeps its shield, and without room for that it is in the sheet.
                    final left = box.maxWidth - 14 * k - spoken, shield = mode.isNotEmpty && left >= 32 * k;
                    final named = shield && left >= 37 * k + widthOf(mode, _small(mode), scaler).ceilToDouble() + 1;
                    return Row(
                      children: [
                        AnimatedContainer(
                          duration: Motion.short,
                          width: 8 * k,
                          height: 8 * k,
                          decoration: BoxDecoration(shape: BoxShape.circle, color: color),
                        ),
                        SizedBox(width: 6 * k),
                        Flexible(
                          child: Text(state, style: _small(state), maxLines: 1, overflow: TextOverflow.ellipsis),
                        ),
                        if (shield) ...[
                          SizedBox(width: 16 * k),
                          Icon(full ? Signs.shield : Signs.shieldCheck, size: 16 * k, color: full ? Tone.warm : const Color(0xFFC6CAD2)),
                        ],
                        if (named) ...[SizedBox(width: 5 * k), Text(mode, style: _small(mode, full ? Tone.warm : null), maxLines: 1)],
                      ],
                    );
                  },
                ),
              ],
            ),
          ),
        ),
        SizedBox(width: 8 * k),
        IgnorePointer(
          ignoring: _rests != null,
          child: AnimatedSwitcher(duration: Motion.quick, child: end),
        ),
        SizedBox(width: (near || stop ? 12 : 6) * k),
      ],
    );
  }

  TextStyle _small(String text, [Color? color]) => type(14 * _k, text, color: color ?? const Color(0xFFC6CAD2), height: 19 / 14);

  /// The one bar at the lower edge. Its wide key stays the same one while what it says and does changes, because a finger may be on it.
  Widget _bar(SessionState s, Words w, AppState app, {required bool reads, required double k}) {
    final phone = defaultTargetPlatform == TargetPlatform.android || defaultTargetPlatform == TargetPlatform.iOS;
    if (s.hands) {
      return TalkBar(
        k: k,
        side: phone ? SideKey(Signs.keyboard, label: w.type, toggled: page.keyboard, onTap: page.toggleKeyboard, size: 26, k: k) : null,
        main: WideKey(w.done, look: KeyLook.white, k: k, onTap: page.endHands),
      );
    }
    if (s.typing) {
      return TalkBar(
        k: k,
        side: SideKey(Signs.x, key: const ValueKey('close'), label: w.cancel, onTap: page.closeTyping, k: k),
        main: _Writes(page, k: k),
      );
    }
    final held = page.talking, beside = held && _beside, busy = s.busy, serves = s.connected && s.serves, open = s.listening && s.connected;
    final keyboard = SideKey(Signs.keyboard, key: const ValueKey('write'), label: w.type, onTap: serves ? page.openTyping : null, size: 26, k: k);
    final hush = SideKey(Signs.speakerHigh, key: const ValueKey('hush'), label: w.hushVoice, onTap: page.session.hush, k: k);
    // It stays for as long as the finger is on it, whatever happens to the wide key meanwhile.
    final small = SideKey(
      beside || s.listening ? Signs.microphoneFill : Signs.microphone,
      key: const ValueKey('talk'),
      label: s.listening ? w.microphoneOn : w.talk,
      toggled: s.listening,
      onTap: page.microphone,
      onHold: (down) {
        _beside = down;
        _hold(down);
      },
      color: beside || s.listening ? Tone.accent : const Color(0xFFD4D4DA),
      k: k,
    );
    final ({String text, IconData? sign, KeyLook look, VoidCallback? tap, bool talks, bool atOnce, Widget? side}) key;
    if (s.link == LinkState.refused) {
      // Whoever is not known any more gets in only with a new code.
      key = (
        text: w.enterCode,
        sign: Signs.qrCode,
        look: KeyLook.quiet,
        tap: () => page.act(() => show<void>(context, const EnterCode())),
        talks: false,
        atOnce: false,
        side: null,
      );
    } else if (s.over || s.away) {
      key = (text: w.tryAgain, sign: Signs.arrowClockwise, look: KeyLook.quiet, tap: () => page.act(page.session.openAgain), talks: false, atOnce: false, side: null);
    } else if (held && !(beside && busy)) {
      key = (
        text: w.liftToSend,
        sign: mic,
        look: KeyLook.lit,
        tap: page.microphone,
        talks: true,
        atOnce: false,
        side: beside
            ? small
            : busy
            ? null
            : SideKey(Signs.x, key: const ValueKey('away'), label: w.throwAway, onTap: _throwAway, k: k),
      );
    } else if (s.halts) {
      key = (
        text: w.resume,
        sign: Signs.playFill,
        look: KeyLook.quiet,
        tap: page.resume,
        talks: false,
        atOnce: false,
        side: beside ? small : SideKey(Signs.stopFill, key: const ValueKey('stop'), label: w.stop, onTap: page.session.stop, k: k),
      );
    } else if (busy) {
      key = (
        text: w.stop,
        sign: Signs.stopFill,
        look: KeyLook.white,
        tap: page.session.stop,
        talks: false,
        atOnce: true,
        side: !serves
            ? null
            : !app.hears
            ? keyboard
            : small,
      );
    } else if (!serves && s.connected) {
      return const SizedBox();
    } else if (!app.hears) {
      // Without a voice there is only writing, as at home. A long name stands over the picture already.
      final to = w.writeTo(s.name), room = MediaQuery.sizeOf(context).width - (pictureLeft * 2 + 12 + 58) * k;
      key = (
        text: widthOf(to, type(17 * k, to, weight: FontWeight.w600), MediaQuery.textScalerOf(context)) <= room ? to : w.type,
        sign: Signs.keyboard,
        look: KeyLook.quiet,
        tap: serves ? page.openTyping : null,
        talks: false,
        atOnce: false,
        side: reads ? hush : null,
      );
    } else {
      key = (
        text: open ? w.state(s.link, Phase.idle, speech: true) : w.holdToTalk,
        sign: open ? Signs.microphoneFill : mic,
        look: open || reads ? KeyLook.wet : KeyLook.quiet,
        tap: serves ? page.microphone : null,
        talks: serves,
        atOnce: false,
        side: reads ? hush : keyboard,
      );
    }
    return TalkBar(
      k: k,
      wet: held || (open || reads) && !busy,
      side: key.side,
      main: WideKey(
        key.text,
        sign: key.sign,
        look: key.look,
        k: k,
        atOnce: key.atOnce,
        away: held && !busy && !beside ? 10 * k : 0,
        onTap: key.tap,
        onHold: key.talks ? _hold : null,
        onAway: held && !busy && !beside ? _throwAway : null,
      ),
    );
  }
}

/// A sentence that only helps.
class _Hint extends StatelessWidget {
  const _Hint(this.text, {this.large = false, required this.k});
  final String text;
  final bool large;
  final double k;
  @override
  Widget build(BuildContext context) => Text(
    text,
    style: large ? type(25 * k, text, weight: FontWeight.w600, color: const Color(0x8ACFE6EE), height: 32 / 25) : type(17 * k, text, color: Tone.second, height: 25 / 17),
    textDirection: directionOf(text),
  );
}

/// Writing a request, in the place of the key that one talks with.
class _Writes extends StatelessWidget {
  const _Writes(this.page, {required this.k});
  final SessionScreenState page;
  final double k;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return Container(
      constraints: BoxConstraints(minHeight: 52 * k),
      padding: EdgeInsetsDirectional.only(start: 18 * k, end: 4 * k),
      decoration: BoxDecoration(color: Tone.mid, borderRadius: BorderRadius.circular(26 * k)),
      child: Row(
        children: [
          Expanded(
            child: Padding(
              padding: EdgeInsets.symmetric(vertical: 8 * k),
              child: Field(
                controller: page.typed,
                focus: page.pen,
                autofocus: false,
                plain: true,
                hint: w.typeHint,
                label: w.typeHint,
                size: 17 * k,
                lines: 5,
                align: TextAlign.start,
                action: TextInputAction.send,
                onDone: (_) => page.sendTyped(),
              ),
            ),
          ),
          SizedBox(width: 6 * k),
          ValueListenableBuilder(
            valueListenable: page.typed,
            builder: (context, v, _) {
              final can = v.text.trim().isNotEmpty;
              return Press(
                onTap: can ? page.sendTyped : null,
                label: w.send,
                fades: false,
                builder: (context, t) => AnimatedContainer(
                  duration: Motion.quick,
                  width: 44 * k,
                  height: 44 * k,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: can ? (t.down ? const Color(0xFF8FB9C7) : Tone.accent) : const Color(0x14F4F4F5),
                    border: Border.all(color: t.focus ? Tone.text : const Color(0x00F4F4F5), width: 2),
                  ),
                  child: Icon(Signs.arrowUpBold, size: 20 * k, color: can ? Tone.ink : Tone.third),
                ),
              );
            },
          ),
        ],
      ),
    );
  }
}

/// The thin line of light around the picture, as at home.
class _Rim extends CustomPainter {
  const _Rim(this.radius);
  final double radius;
  @override
  void paint(Canvas canvas, Size size) => canvas.drawRRect(
    RRect.fromRectAndRadius((Offset.zero & size).deflate(0.35), Radius.circular(radius - 0.35)),
    Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.7
      ..color = const Color(0x24FFFFFF),
  );
  @override
  bool shouldRepaint(_Rim old) => old.radius != radius;
}

/// All of the computer's screen, small. What the large picture shows of it is bright.
class _Map extends StatelessWidget {
  const _Map(this.live, this.camera, {required this.lit, required this.k});
  final Live live;
  final Camera camera;
  final bool lit;
  final double k;

  @override
  Widget build(BuildContext context) {
    final s = camera.screen, wide = min(68.0, 44 * (s.height > 0 ? s.width / s.height : 16 / 9)) * k;
    return SizedBox(
      width: wide,
      height: s.width > 0 ? wide * s.height / s.width : 38 * k,
      child: RepaintBoundary(
        child: CustomPaint(
          painter: _MapPainter(live.picture, camera, lit: lit, k: k),
        ),
      ),
    );
  }
}

class _MapPainter extends CustomPainter {
  _MapPainter(this.picture, this.camera, {required this.lit, required this.k}) : super(repaint: Listenable.merge([picture, camera]));
  final ValueListenable<ui.Image?> picture;
  final Camera camera;
  final bool lit;
  final double k;

  @override
  void paint(Canvas canvas, Size size) {
    final all = Offset.zero & size, shape = RRect.fromRectAndRadius(all, Radius.circular(4 * k)), image = picture.value, screen = camera.screen, fold = camera.value;
    canvas
      ..save()
      ..clipRRect(shape);
    if (image == null || screen.isEmpty) {
      canvas.drawRect(all, Paint()..color = WindowPainter.ground);
    } else {
      final from = Offset.zero & Size(image.width.toDouble(), image.height.toDouble()), paint = Paint()..filterQuality = FilterQuality.medium;
      canvas
        ..drawImageRect(image, from, all, paint)
        ..drawRect(all, Paint()..color = const Color(0x99060A0E));
      final x = size.width / screen.width, y = size.height / screen.height;
      for (final p in fold.pieces) {
        canvas
          ..save()
          ..clipRect(Rect.fromLTRB(p.from * x, fold.top * y, p.to * x, fold.bottom * y))
          ..drawImageRect(image, from, all, paint)
          ..restore();
      }
    }
    canvas
      ..restore()
      ..drawRRect(
        shape.deflate(0.5),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1
          ..color = lit ? Tone.accent : const Color(0x33FFFFFF),
      );
  }

  @override
  bool shouldRepaint(_MapPainter old) => old.picture != picture || old.camera != camera || old.lit != lit || old.k != k;
}

/// Something that comes up from the lower edge and goes down again.
class _Comes extends StatelessWidget {
  const _Comes({required this.child});
  final Widget? child;

  @override
  Widget build(BuildContext context) {
    final calm = Calm.of(context);
    return AnimatedSwitcher(
      duration: calm ? Motion.quick : Motion.long,
      reverseDuration: calm ? Motion.quick : Motion.short,
      switchInCurve: Motion.enter,
      switchOutCurve: Motion.enter,
      layoutBuilder: (now, before) => Stack(alignment: Alignment.bottomCenter, children: [...before, ?now]),
      transitionBuilder: (child, at) => AnimatedBuilder(
        animation: at,
        // What goes takes no finger any more.
        builder: (context, child) => IgnorePointer(ignoring: at.status == AnimationStatus.reverse, child: child),
        child: calm
            ? FadeTransition(opacity: at, child: child)
            : SlideTransition(
                position: Tween(begin: const Offset(0, 1), end: Offset.zero).animate(at),
                child: child,
              ),
      ),
      child: child ?? const SizedBox(key: ValueKey('none')),
    );
  }
}
