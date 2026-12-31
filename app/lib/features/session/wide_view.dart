import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/event.dart';
import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/field.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/press.dart';
import '../../design/slot.dart';
import '../../design/soft_scroll.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../hands/hands.dart';
import '../history/history_screen.dart';
import '../pairing/enter_code.dart';
import 'controls.dart';
import 'device_menu.dart';
import 'figures.dart';
import 'heading.dart';
import 'layout.dart';
import 'lens.dart';
import 'line.dart';
import 'picture.dart';
import 'question.dart';
import 'session_screen.dart';
import 'session_state.dart';

/// The session on the small screen of a handheld, on a phone that lies on its side, and on a desktop: the picture, and one line for all that is said.
class WideView extends ConsumerStatefulWidget {
  const WideView(this.page, this.session, this.shape, {super.key});
  final SessionScreenState page;
  final SessionState session;
  final Shape shape;
  @override
  ConsumerState<WideView> createState() => _WideViewState();
}

class _WideViewState extends ConsumerState<WideView> {
  SessionScreenState get page => widget.page;

  /// The name that lies over the picture of a phone on its side.
  Rect _name = Rect.zero;

  LineText? _line(SessionState s, Words w, AppState app, double width, double small) {
    final said = s.said, apart = page.apart(s, w);
    if (apart != null) {
      final quiet = s.link == LinkState.lost && s.reached || s.link == LinkState.off;
      return LineText(key: -5 - s.link.index, who: quiet ? Speaker.hint : Speaker.notice, text: bound(apart));
    }
    if (s.phase == Phase.paused && !(said?.who == Speaker.user && !said!.ended)) return LineText(key: -2, who: Speaker.notice, text: w.pausedWhy);
    if (said == null) {
      // Over the picture of a phone on its side the hint goes with the controls.
      if (!s.connected || !s.serves || s.busy || s.asked || !page.controls && widget.shape == Shape.side) return null;
      return LineText(key: s.listening ? -3 : -4, who: Speaker.hint, text: s.listening ? w.sayHint : w.holdHint);
    }
    switch (said.who) {
      case Speaker.notice:
        final f = said.fault!;
        return LineText(
          key: said.key,
          who: Speaker.notice,
          text: bound(w.trouble(f, machine: s.name, voice: providerName(app.settings.voiceProvider), limit: app.settings.limitUsd)),
        );
      case Speaker.deed:
        final step = said.step!;
        if (step.deed != Deed.run || step.refused) return LineText(key: said.key, who: Speaker.deed, text: w.told(step));
        String one(String text, int most) => text.length > most ? '${text.substring(0, max(0, most - 1))}…' : text;
        // As many as fit into one line in the smallest size.
        final letters = max(12, width ~/ (MediaQuery.textScalerOf(context).scale(small) * 0.53)),
            command = one(step.name.replaceAll(RegExp(r'\s+'), ' ').trim(), letters);
        final out = said.text.split('\n').map((l) => l.trimRight()).where((l) => l.isNotEmpty);
        return LineText(key: said.key, who: Speaker.deed, text: out.isEmpty ? command : '$command\n${one(out.first, letters)}', command: command.length);
      default:
        return LineText(key: said.key, who: said.who, text: said.text, settled: said.settled, ended: said.ended, id: said.id);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = widget.session, shape = widget.shape, w = Words.of(context), app = ref.watch(appProvider), live = ref.watch(liveProvider);
    final size = MediaQuery.sizeOf(context), safe = MediaQuery.viewPaddingOf(context), keyboard = MediaQuery.viewInsetsOf(context).bottom;
    final asked = page.question(s), topic = page.topic, m = s.machine, touch = defaultTargetPlatform == TargetPlatform.android;
    final takes = asked == null && !s.watches && s.sight == Sight.clear;
    final aspect = m != null && m.w > 0 && m.h > 0 ? m.w / m.h : 16 / 9;
    final fault = page.apart(s, w) == null ? s.said?.fault : null;
    final repair = fault == null ? null : w.remedy(fault);
    final aside = asked != null ? Aside.question : page.aside;

    final p = arrange(
      size,
      safe,
      aspect: aspect,
      keyboard: s.typing || s.hands ? keyboard : 0,
      figures: s.figures.length,
      aside: aside,
      detail: asked != null && (asked.detail.isNotEmpty || asked.why.isNotEmpty),
      hands: s.hands,
      typing: s.typing,
      busy: s.busy,
      acts: s.halts || repair != null || s.over || s.away,
      controls: shape != Shape.side || page.controls,
      listening: s.listening,
      keys: s.hands && touch && page.keyboard,
      awake: s.busy || s.listening || s.seeks,
      direction: Directionality.of(context),
    );
    final k = p.k;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) page.sees(Lens.fit(p.picture.size, aspect).size, app.settings.picture);
    });

    final state = w.state(s.link, s.shown, speech: s.speech, answers: s.answers, stopped: s.stopped, reached: s.reached, order: s.order);
    final line = p.line == null ? null : _line(s, w, app, p.line!.width, p.fits.last.size);
    Slot slot(String name, Rect? at, Widget child, {double rise = 10, bool shy = false}) =>
        Slot(key: ValueKey(name), at: at, jump: page.resized, shy: shy, rise: rise, child: child);

    final mode = s.connected && !s.watches ? w.modeName(s.mode) : '';
    final laid = shape == Shape.side && aside == Aside.none, rtl = Directionality.of(context) == TextDirection.rtl;
    if (laid && p.title != null) {
      final wide = min(
        p.title!.width,
        max(
              widthOf(s.name, large(p.nameSize, s.name, weight: FontWeight.w700)),
              widthOf(state, sans(p.stateSize)) + p.stateSize + Heading.modeWide(mode, p.stateSize, TextScaler.noScaling),
            ) +
            30 * k,
      );
      _name = rtl ? Rect.fromLTRB(p.title!.right - wide, 0, p.title!.right + 18 * k, 78 * k) : Rect.fromLTRB(p.title!.left - 18 * k, 0, p.title!.left + wide, 78 * k);
    }
    // Nothing covers what Orion is working on.
    final seen = Lens.fit(p.picture.size, aspect).shift(p.picture.topLeft), name = _name;
    Widget yields(Widget child) => _Yields(
      marks: live.marks,
      to: (m) => Rect.fromLTWH(seen.left + m.x * seen.width, seen.top + m.y * seen.height, m.w * seen.width, m.h * seen.height).inflate(12 * k).overlaps(name),
      child: child,
    );

    // While the own hands are on it no other words of this screen are to be seen.
    final why = s.connected ? w.noPicture(s.sight) : (s.hands ? state : '');
    final screen = RemoteScreen(
      live: live,
      lens: page.lens,
      aspect: aspect,
      radius: p.radius,
      marks: app.settings.marks && !s.hands,
      lost: !s.connected && live.seen.value,
      why: why,
      size: (shape == Shape.desk ? 21 : 17.5) * k,
    );

    final heading = Heading(
      name: s.name,
      state: s.watches && s.connected && !s.busy ? w.viewOnly : state,
      mode: p.mode == null ? mode : '',
      free: s.mode == Mode.full,
      dot: !s.connected
          ? Tone.off
          : s.busy || s.speech
          ? Tone.accent
          : s.phase == Phase.failed
          ? Tone.second
          : Tone.good,
      beside: p.beside,
      lines: p.nameLines,
      nameSize: p.nameSize,
      stateSize: p.stateSize,
      open: page.aside == Aside.menu,
      onTap: asked != null ? null : page.menu,
    );

    final stack = Stack(
      clipBehavior: Clip.none,
      children: [
        slot(
          'picture',
          p.picture,
          s.hands
              ? HandPad(
                  lens: page.lens,
                  keys: page.keys,
                  send: page.session.hand,
                  remoteWidth: (m?.w ?? 1920).toDouble(),
                  onPointer: (at) => live.pointer.value = at,
                  focus: page.pad,
                  grabs: !page.keyboard,
                  idle: why.isNotEmpty,
                  child: screen,
                )
              : Semantics(
                  label: w.screenOf(s.name),
                  image: true,
                  button: shape != Shape.side && takes,
                  onTap: page.takeOver,
                  child: MouseRegion(
                    cursor: s.connected && takes ? SystemMouseCursors.click : MouseCursor.defer,
                    child: GestureDetector(behavior: HitTestBehavior.opaque, excludeFromSemantics: true, onTap: () => page.tapPicture(shape), child: screen),
                  ),
                ),
          rise: 0,
        ),
        if (shape == Shape.side) ...[
          Positioned.fromRect(
            rect: rtl ? Rect.fromLTRB(name.left - 170 * k, 0, name.right, 176 * k) : Rect.fromLTRB(name.left, 0, name.right + 170 * k, 176 * k),
            child: yields(
              _Shade(
                on: laid && p.title != null,
                over: live.seen,
                painter: _Corner(right: rtl),
              ),
            ),
          ),
          Positioned(
            left: p.picture.left,
            width: p.picture.width,
            bottom: 0,
            height: 190 * k,
            child: _Shade(on: line != null || p.acts != null || p.field != null, over: live.seen, painter: const _Foot()),
          ),
        ],
        slot(
          'brand',
          p.brand,
          Align(
            alignment: Alignment.centerLeft,
            child: Brand(k: k),
          ),
        ),
        slot(
          'clock',
          p.clock,
          Align(
            alignment: Alignment.centerRight,
            child: Clock(size: 24 * k),
          ),
        ),
        slot(
          'mode',
          mode.isEmpty ? null : p.mode,
          Press(
            onTap: asked != null ? null : () => page.menu(modes: true),
            label: '${w.mode}, $mode',
            align: Alignment.centerLeft,
            builder: (context, t) => AnimatedSwitcher(
              duration: Motion.quick,
              layoutBuilder: (now, before) => Stack(alignment: Alignment.centerLeft, children: [...before, ?now]),
              child: Text(
                mode,
                key: ValueKey(mode),
                style: sans(20 * k, color: t.lit || s.mode == Mode.full ? Tone.accent : Tone.second),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
        ),
        slot('title', p.title, laid ? yields(heading) : heading),
        slot('work', p.work, BusyLine(on: s.seeks || (s.busy && s.phase != Phase.asking && !s.halts)), rise: 0),
        slot('figures', p.figures, Figures(list: s.figures, columns: p.figureColumns, k: k, style: p.figureStyle)),
        slot(
          'line',
          p.line,
          GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: s.said?.who == Speaker.orion ? page.session.hush : null,
            onVerticalDragEnd: (d) {
              if ((d.primaryVelocity ?? 0) < -260) page.history(shape, s.device.id);
            },
            child: SpokenLine(
              line: line,
              fits: p.fits,
              spoken: live.spoken,
              speaks: s.readsAloud(app),
              over: s.speech && s.said?.who != Speaker.user,
              align: p.lineAlign,
              memory: page.told,
            ),
          ),
          rise: 0,
        ),
        slot(
          'acts',
          p.acts,
          Center(
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (s.halts)
                    Word(w.resume, onTap: page.resume, size: 22 * k)
                  else if (repair != null)
                    Word(repair, onTap: () => page.act(() => page.repair(fault!)), size: 21 * k)
                  else if (s.over) ...[
                    // A device that is not known any more gets in only with a new code.
                    if (s.link == LinkState.refused)
                      Word(w.enterCode, onTap: () => page.act(() => show<void>(context, const EnterCode())), size: 21 * k)
                    else
                      Word(w.tryAgain, onTap: () => page.act(page.session.openAgain), size: 21 * k),
                    SizedBox(width: 36 * k),
                    Word(w.devices, onTap: () => page.act(page.session.leave), size: 21 * k),
                  ] else if (s.away)
                    Word(w.devices, onTap: () => page.act(page.session.leave), size: 21 * k),
                ],
              ),
            ),
          ),
        ),
        slot(
          'talk',
          p.talk,
          TalkButton(
            on: s.listening,
            speech: s.speech,
            size: p.talk?.width ?? 52,
            ringed: shape == Shape.upright,
            onTap: s.serves ? page.microphone : null,
            onHold: s.serves ? page.hold : null,
          ),
          shy: true,
        ),
        slot(
          'type',
          p.type,
          Sign(Glyph.keyboard, label: w.type, onTap: s.connected && s.serves ? page.openTyping : null, size: 28 * k, color: Tone.afloat, edged: true),
          shy: true,
        ),
        slot('stop', p.stop, StopButton(k: k, onTap: page.session.stop, tall: shape == Shape.side), shy: true),
        slot('stopHigh', p.stopHigh, StopButton(k: k, onTap: page.session.stop, align: shape == Shape.deck ? Alignment.centerRight : AlignmentDirectional.centerEnd)),
        slot(
          'aside',
          aside == Aside.question ? null : p.aside,
          aside == Aside.history
              ? HistoryPanel(id: s.device.id, onClose: () => setState(() => page.aside = Aside.none))
              : DeviceMenu(
                  key: ValueKey(page.toModes),
                  modes: page.toModes,
                  k: k,
                  high: max(44, (shape == Shape.upright ? 50 : 44) * k),
                  keyboard: page.byKey,
                  onClose: () {
                    setState(() => page.aside = Aside.none);
                    page.root.requestFocus();
                  },
                  onHands: page.takeOver,
                  onPick: page.pick,
                  onHistory: () => page.history(shape, s.device.id),
                  onMemory: shape == Shape.desk ? () => page.memory(s.device) : null,
                  onSettings: page.settings,
                  onDisconnect: page.disconnect,
                ),
        ),
        slot(
          'detail',
          asked == null ? null : p.aside,
          asked == null
              ? const SizedBox()
              : SoftScroll(
                  edge: 30 * k,
                  child: FactsView(asked: asked, k: k),
                ),
        ),
        slot(
          'question',
          asked == null ? null : p.question,
          asked == null
              ? const SizedBox()
              : AskedView(
                  key: ValueKey(topic),
                  asked: asked,
                  sudden: page.sudden && !page.leaving,
                  finger: s.finger && !page.leaving && s.wanted == null,
                  k: k,
                  size: switch (shape) {
                    Shape.deck => 34 * k,
                    Shape.upright => 30 * k,
                    Shape.side => 25 * k,
                    Shape.desk => 38 * k,
                  },
                  inside: p.aside == null,
                  centred: shape != Shape.side,
                  onAnswer: (yes, {always = false}) => page.answer(topic, yes, always),
                  onKey: page.wrote && !page.leaving ? page.write : null,
                ),
          rise: 26,
        ),
        slot(
          'field',
          s.typing ? p.field : null,
          Align(
            alignment: shape == Shape.upright ? Alignment.bottomCenter : Alignment.center,
            child: _Typing(text: page.typed, focus: page.pen, k: k, onSend: page.sendTyped, onClose: page.closeTyping),
          ),
        ),
        slot(
          'bar',
          p.bar,
          shape == Shape.side
              ? Align(
                  alignment: AlignmentDirectional.topStart,
                  child: HandBar(k: k, onDone: page.endHands, real: !touch, keyboard: page.keyboard, onKeyboard: touch ? page.toggleKeyboard : null),
                )
              : HandBar(
                  k: k,
                  onDone: page.endHands,
                  real: !touch,
                  keyboard: page.keyboard,
                  onKeyboard: touch ? page.toggleKeyboard : null,
                  keys: shape == Shape.deck || shape == Shape.desk ? KeyRow(keys: page.keys, size: 14.5 * k, min: 44 * k) : null,
                ),
        ),
        slot('keys', p.keys, KeyRow(keys: page.keys)),
        if (s.hands && page.keyboard)
          Positioned(
            left: 0,
            bottom: 0,
            width: 1,
            height: 1,
            child: ScreenKeyboard(keys: page.keys, focus: page.soft),
          ),
      ],
    );

    return TideHere(
      p.tide,
      child: Padding(
        padding: EdgeInsets.only(left: p.origin.dx, top: p.origin.dy),
        child: stack,
      ),
    );
  }
}

/// Dark behind words that lie over the picture, so that they can be read on a white window. Without a picture there is nothing to darken.
class _Shade extends StatelessWidget {
  const _Shade({required this.on, required this.over, required this.painter});
  final bool on;
  final ValueListenable<bool> over;
  final CustomPainter painter;
  @override
  Widget build(BuildContext context) => IgnorePointer(
    child: ValueListenableBuilder(
      valueListenable: over,
      builder: (context, seen, child) => AnimatedOpacity(opacity: on && seen ? 1 : 0, duration: Motion.short, child: child),
      child: CustomPaint(size: Size.infinite, painter: painter),
    ),
  );
}

/// Under the spoken line, across the whole picture.
class _Foot extends CustomPainter {
  const _Foot();
  @override
  void paint(Canvas canvas, Size size) => canvas.drawRect(
    Offset.zero & size,
    Paint()
      ..shader = ui.Gradient.linear(
        Offset(0, size.height),
        Offset.zero,
        const [Color(0xF209090B), Color(0xE009090B), Color(0x9909090B), Color(0x2E09090B), Color(0x0009090B)],
        const [0, 0.45, 0.65, 0.86, 1],
      ),
  );
  @override
  bool shouldRepaint(_Foot old) => false;
}

/// Around the name in the corner and nowhere else, so that the rest of the picture stays as it is.
class _Corner extends CustomPainter {
  const _Corner({required this.right});
  final bool right;
  @override
  void paint(Canvas canvas, Size size) {
    final oval = Matrix4.translationValues(right ? size.width : 0, 0, 0)..multiply(Matrix4.diagonal3Values(size.width, size.height, 1));
    canvas.drawRect(
      Offset.zero & size,
      Paint()
        ..shader = ui.Gradient.radial(
          Offset.zero,
          1,
          const [Color(0xF209090B), Color(0xE009090B), Color(0x9909090B), Color(0x2E09090B), Color(0x0009090B)],
          const [0, 0.45, 0.65, 0.86, 1],
          TileMode.clamp,
          oval.storage,
        ),
    );
  }

  @override
  bool shouldRepaint(_Corner old) => old.right != right;
}

/// Goes away while Orion works on something that lies under it.
class _Yields extends StatefulWidget {
  const _Yields({required this.marks, required this.to, required this.child});
  final Stream<Mark?> marks;
  final bool Function(Mark) to;
  final Widget child;
  @override
  State<_Yields> createState() => _YieldsState();
}

class _YieldsState extends State<_Yields> {
  late final StreamSubscription<Mark?> _sub;
  bool _away = false;

  @override
  void initState() {
    super.initState();
    _sub = widget.marks.listen((m) {
      final away = m != null && widget.to(m);
      if (away != _away) setState(() => _away = away);
    });
  }

  @override
  void dispose() {
    _sub.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => IgnorePointer(
    ignoring: _away,
    child: AnimatedOpacity(opacity: _away ? 0 : 1, duration: Motion.short, child: widget.child),
  );
}

/// Writing a request, in the same place and light in which a spoken one appears.
class _Typing extends StatelessWidget {
  const _Typing({required this.text, required this.focus, required this.k, required this.onSend, required this.onClose});
  final TextEditingController text;
  final FocusNode focus;
  final double k;
  final VoidCallback onSend, onClose;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.escape): onClose},
      child: Row(
        children: [
          Sign(Glyph.close, label: w.cancel, onTap: onClose, size: 24 * k, color: Tone.second),
          SizedBox(width: 6 * k),
          Expanded(
            child: Field(
              controller: text,
              focus: focus,
              hint: w.typeHint,
              onDone: (_) => onSend(),
              size: 25 * k,
              color: Tone.accent,
              lines: 3,
              action: TextInputAction.send,
              align: TextAlign.center,
              label: w.typeHint,
            ),
          ),
          SizedBox(width: 6 * k),
          ValueListenableBuilder(
            valueListenable: text,
            builder: (context, v, _) => Sign(Glyph.send, label: w.send, onTap: v.text.trim().isEmpty ? null : onSend, size: 26 * k, color: Tone.accent),
          ),
        ],
      ),
    );
  }
}
