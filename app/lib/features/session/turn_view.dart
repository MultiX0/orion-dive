import 'dart:async';
import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/live.dart' show Voice;
import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/glass.dart';
import '../../design/measure.dart';
import '../../design/press.dart';
import '../../design/signs.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import 'figures.dart' show numberText;
import 'session_state.dart';
import 'turns.dart';

/// The words of the user while he says them, and those that are not certain yet.
const _loud = Color(0xFFCFE6EE), _unsure = Color(0x8ACFE6EE);

/// What the voice has still to say.
const _unsaid = Color(0xFF868C93);

/// One request with everything that came of it: the words, what was done, what Orion says, and the figures.
class TurnView extends StatelessWidget {
  const TurnView(
    this.turn, {
    super.key,
    required this.session,
    required this.newest,
    required this.fresh,
    required this.pale,
    required this.k,
    required this.follows,
    required this.onRepair,
    this.day = '',
  });
  final Turn turn;
  final SessionState session;

  /// Nothing comes after it, so what it reports can still be put right.
  final bool newest;

  /// It is what they talk about now, and stands larger. Not a request of yesterday.
  final bool fresh;

  /// The user says something new, and this one steps back.
  final bool pale;
  final double k;

  /// The conversation may go along with the voice. Not while somebody looks through it.
  final bool Function() follows;
  final ValueChanged<Fault> onRepair;

  /// Stands over the first turn of another day.
  final String day;

  @override
  Widget build(BuildContext context) {
    final t = turn, first = t.did.isEmpty ? 0 : t.before.clamp(0, t.sayings.length), works = !t.over && !t.draft;
    Widget saying(int i) => _Said(
      t.sayings[i],
      key: ValueKey(('said', i)),
      session: session,
      last: newest && fresh && i == t.sayings.length - 1 && !t.acts,
      marked: newest && i == t.sayings.length - 1,
      k: k,
      follows: follows,
      onRepair: newest ? onRepair : null,
    );
    return AnimatedOpacity(
      opacity: pale ? 0.6 : 1,
      duration: Motion.short,
      child: Padding(
        padding: EdgeInsets.fromLTRB(20 * k, 0, 20 * k, 34 * k),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (day.isNotEmpty)
              Padding(
                padding: EdgeInsets.only(bottom: 14 * k),
                child: Text(
                  day,
                  style: small(k, day, color: Tone.third),
                  textAlign: TextAlign.center,
                ),
              ),
            if (t.loud) _Aloud(t, k: k) else if (!t.silent) _Mine(t, k: k),
            for (var i = 0; i < first; i++) saying(i),
            if (works && (t.acts || t.job.isNotEmpty))
              _Below(
                12,
                k: k,
                child: _Work(t, session: session, k: k),
              )
            else if (t.did.isNotEmpty || t.stopped)
              _Below(
                12,
                k: k,
                child: _Done(t, k: k),
              ),
            for (var i = first; i < t.sayings.length; i++) saying(i),
            if (t.figures.isNotEmpty)
              _Below(
                18,
                k: k,
                child: _Values(t.figures, k: k),
              ),
          ],
        ),
      ),
    );
  }
}

class _Below extends StatelessWidget {
  const _Below(this.gap, {required this.k, required this.child});
  final double gap, k;
  final Widget child;
  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.only(top: gap * k),
    child: child,
  );
}

/// The letters say how a text runs, the interface on which side it stands.
TextAlign _side(BuildContext context) => Directionality.of(context) == TextDirection.rtl ? TextAlign.right : TextAlign.left;

int _lines(String text, TextStyle style, double width, TextScaler scaler) {
  final p = TextPainter(
    text: TextSpan(text: text, style: style),
    textDirection: directionOf(text) ?? TextDirection.ltr,
    textScaler: scaler,
  )..layout(maxWidth: width);
  final n = p.computeLineMetrics().length;
  p.dispose();
  return n;
}

/// The words while he says them, the largest thing on the screen. The more there are, the smaller they stand.
class _Aloud extends StatelessWidget {
  const _Aloud(this.turn, {required this.k});
  final Turn turn;
  final double k;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final text = turn.words, scaler = MediaQuery.textScalerOf(context), sure = turn.settled.clamp(0, text.length);
      TextStyle style(double size, double height) => type(size * k, text, weight: FontWeight.w600, color: _loud, height: height / size);
      final all = [(style(36, 44), 3), (style(25, 32), 5)];
      final fit = all.where((s) => _lines(text, s.$1, box.maxWidth, scaler) <= s.$2).firstOrNull?.$1 ?? style(19, 26);
      return Semantics(
        liveRegion: true,
        child: AnimatedDefaultTextStyle(
          duration: Calm.of(context) ? Duration.zero : Motion.quick,
          style: fit,
          child: Text.rich(
            TextSpan(
              children: [
                TextSpan(text: text.substring(0, sure)),
                TextSpan(
                  text: text.substring(sure),
                  style: const TextStyle(color: _unsure),
                ),
              ],
            ),
            textDirection: directionOf(text),
            textAlign: _side(context),
          ),
        ),
      );
    },
  );
}

/// What the user has asked, at his side of the conversation. A long text is shown in full when it is touched.
class _Mine extends StatefulWidget {
  const _Mine(this.turn, {required this.k});
  final Turn turn;
  final double k;
  @override
  State<_Mine> createState() => _MineState();
}

class _MineState extends State<_Mine> {
  static const _most = 6;
  bool _all = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.turn, k = widget.k, w = Words.of(context), scaler = MediaQuery.textScalerOf(context);
    final clock = t.over && t.at != null ? w.clock(t.at!) : '', sure = t.ended ? t.words.length : t.settled.clamp(0, t.words.length);
    final style = type(17 * k, t.words, color: Tone.mine), wide = 306 * k;
    final long = _lines(t.words, style, wide - 34 * k, scaler) > _most;
    final bubble = Glass(
      color: Tone.mid,
      radius: 22 * k,
      padding: EdgeInsets.symmetric(horizontal: 17 * k, vertical: 11 * k),
      child: Text.rich(
        TextSpan(
          children: [
            TextSpan(text: t.words.substring(0, sure)),
            TextSpan(
              text: t.words.substring(sure),
              style: const TextStyle(color: _unsure),
            ),
          ],
        ),
        style: style,
        textDirection: directionOf(t.words),
        textAlign: _side(context),
        maxLines: _all ? null : _most,
        overflow: _all ? null : TextOverflow.ellipsis,
      ),
    );
    return Semantics(
      container: true,
      label: '${w.you}: ${t.words}${clock.isEmpty ? '' : ', $clock'}',
      excludeSemantics: true,
      onTap: long ? () => setState(() => _all = !_all) : null,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          AnimatedOpacity(
            opacity: clock.isEmpty ? 0 : 1,
            duration: Motion.short,
            child: SizedBox(
              height: 46 * k,
              child: Align(
                alignment: AlignmentDirectional.centerStart,
                child: Text(clock, style: type(13 * k, clock, color: Tone.third)),
              ),
            ),
          ),
          Expanded(
            child: Align(
              alignment: AlignmentDirectional.topEnd,
              child: Padding(
                padding: EdgeInsetsDirectional.only(start: 14 * k),
                child: Transform.translate(
                  // The pane ends where the picture ends, its letters where all other letters end.
                  offset: Offset((Directionality.of(context) == TextDirection.rtl ? -8 : 8) * k, 0),
                  child: ConstrainedBox(
                    constraints: BoxConstraints(maxWidth: wide),
                    child: long ? GestureDetector(excludeFromSemantics: true, onTap: () => setState(() => _all = !_all), child: bubble) : bubble,
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// What Orion says, or what has gone wrong with the key that puts it right.
class _Said extends ConsumerWidget {
  const _Said(this.saying, {super.key, required this.session, required this.last, required this.marked, required this.k, required this.follows, required this.onRepair});
  final Saying saying;
  final SessionState session;

  /// It is what Orion says now, so it stands large. `marked` puts the star before it.
  final bool last, marked;
  final double k;
  final bool Function() follows;
  final ValueChanged<Fault>? onRepair;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final fault = saying.fault, s = session;
    if (fault == null) {
      return Padding(
        padding: EdgeInsets.only(top: 12 * k),
        child: Rise(
          child: _Answer(saying, large: last, marked: marked, k: k, follows: follows, speaks: last && s.readsAloud(ref.watch(appProvider))),
        ),
      );
    }
    final w = Words.of(context), settings = ref.watch(appProvider.select((a) => a.settings));
    final text = w.trouble(fault, machine: s.name, voice: providerName(settings.voiceProvider), limit: settings.limitUsd),
        repair = onRepair == null ? null : w.remedy(fault);
    return Padding(
      padding: EdgeInsets.only(top: 14 * k),
      child: Rise(
        child: Telling(text, act: repair, onAct: repair == null ? null : () => onRepair!(fault), k: k),
      ),
    );
  }
}

/// A sentence of the program itself, with what can be done about it.
class Telling extends StatelessWidget {
  const Telling(this.text, {super.key, this.act, this.onAct, required this.k});
  final String text;
  final String? act;
  final VoidCallback? onAct;
  final double k;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Semantics(
        liveRegion: true,
        child: Text(
          bound(text),
          style: type(17 * k, text, height: 25 / 17),
          textDirection: directionOf(text),
          textAlign: _side(context),
        ),
      ),
      if (act != null)
        Padding(
          padding: EdgeInsets.only(top: 12 * k),
          child: Press(
            onTap: onAct,
            label: act,
            fades: false,
            builder: (context, t) => AnimatedContainer(
              duration: Motion.quick,
              constraints: BoxConstraints(minHeight: 44 * k),
              padding: EdgeInsets.symmetric(horizontal: 20 * k, vertical: 10 * k),
              decoration: BoxDecoration(
                color: t.down ? Tone.high : Tone.mid,
                borderRadius: BorderRadius.circular(22 * k),
                border: Border.all(color: t.focus ? Tone.accent : const Color(0x00A8CCD8), width: 2),
              ),
              child: Text(
                act!,
                style: type(17 * k, act!, weight: FontWeight.w600, color: const Color(0xFFD6EAF1), height: 1.3),
              ),
            ),
          ),
        ),
    ],
  );
}

/// The words of Orion. While a voice reads them they light up one after the other.
class _Answer extends ConsumerStatefulWidget {
  const _Answer(this.saying, {required this.large, required this.marked, required this.k, required this.follows, required this.speaks});
  final Saying saying;
  final bool large, marked, speaks;
  final double k;
  final bool Function() follows;
  @override
  ConsumerState<_Answer> createState() => _AnswerState();
}

class _AnswerState extends ConsumerState<_Answer> {
  /// Longer answers than this stand small from the beginning and are scrolled.
  static const _most = 4;

  /// For so long nobody is surprised that the voice has not begun.
  static const _patience = Duration(milliseconds: 2600);

  final _text = GlobalKey();
  late final ValueNotifier<Voice> _voice = ref.read(liveProvider).spoken;
  late final Timer _wait = Timer(_patience, () => setState(() => _late = true));
  bool _late = false, _began = false;
  double _line = -1;

  @override
  void initState() {
    super.initState();
    _wait;
    _voice.addListener(_goes);
  }

  @override
  void dispose() {
    _wait.cancel();
    _voice.removeListener(_goes);
    super.dispose();
  }

  void _goes() {
    final v = _voice.value;
    if (v.id != widget.saying.id || !widget.speaks) return;
    _began = true;
    if (v.end || !widget.follows()) return;
    WidgetsBinding.instance.addPostFrameCallback((_) => _keep(unitsOf(widget.saying.text, v.chars)));
  }

  /// The line that is being read stays in sight, and the one after it.
  void _keep(int at) {
    final p = _text.currentContext?.findRenderObject();
    if (!mounted || p is! RenderParagraph || !p.hasSize) return;
    final y = p.getOffsetForCaret(TextPosition(offset: at + (widget.marked ? 1 : 0)), Rect.zero).dy, high = p.size.height;
    if ((y - _line).abs() < 2) return;
    _line = y;
    p.showOnScreen(rect: Rect.fromLTRB(0, max(0, y - 4), 1, min(high, y + 66 * widget.k)), duration: Calm.of(context) ? Duration.zero : Motion.long, curve: Motion.move);
  }

  /// How much of it is lit.
  int _lit(Voice v) {
    final text = widget.saying.text;
    if (!widget.speaks || _late && !_began) return text.length;
    if (v.id == widget.saying.id) return v.end ? text.length : unitsOf(text, v.chars);
    return _began || v.id > widget.saying.id ? text.length : 0;
  }

  @override
  Widget build(BuildContext context) {
    final k = widget.k, text = widget.saying.text.trimRight(), scaler = MediaQuery.textScalerOf(context), calm = Calm.of(context);
    return LayoutBuilder(
      builder: (context, box) {
        final wide = type(25 * k, text, weight: FontWeight.w600, height: 32 / 25), quiet = type(17 * k, text, height: 25 / 17);
        final large = widget.large && _lines(text, wide, box.maxWidth - 28 * k, scaler) <= _most, star = (large ? 18.0 : 15.0) * k;
        return Semantics(
          liveRegion: widget.large,
          label: 'Orion: $text',
          excludeSemantics: true,
          child: ValueListenableBuilder(
            valueListenable: _voice,
            builder: (context, v, _) {
              final lit = min(_lit(v), text.length);
              return AnimatedDefaultTextStyle(
                duration: calm ? Duration.zero : Motion.short,
                style: large ? wide : quiet,
                child: Text.rich(
                  key: _text,
                  TextSpan(
                    children: [
                      if (widget.marked)
                        WidgetSpan(
                          alignment: PlaceholderAlignment.middle,
                          child: Padding(
                            padding: EdgeInsetsDirectional.only(end: (large ? 10 : 8) * k),
                            child: Star(star, beat: ref.read(liveProvider).beat),
                          ),
                        ),
                      TextSpan(text: text.substring(0, lit)),
                      TextSpan(
                        text: text.substring(lit),
                        style: const TextStyle(color: _unsaid),
                      ),
                    ],
                  ),
                  textDirection: directionOf(text),
                  textAlign: _side(context),
                ),
              );
            },
          ),
        );
      },
    );
  }
}

/// "3 steps, 11 seconds". A touch shows which steps.
class _Done extends StatefulWidget {
  const _Done(this.turn, {required this.k});
  final Turn turn;
  final double k;
  @override
  State<_Done> createState() => _DoneState();
}

class _DoneState extends State<_Done> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final t = widget.turn, k = widget.k, w = Words.of(context), n = t.did.length, rtl = Directionality.of(context) == TextDirection.rtl;
    final text = t.stopped
        ? w.stoppedAfter(n)
        : t.took > 0
        ? w.both(w.steps(n), w.took(t.took))
        : w.steps(n);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Press(
          onTap: n == 0 ? null : () => setState(() => _open = !_open),
          label: text,
          align: AlignmentDirectional.centerStart,
          min: Size(double.infinity, max(44, 36 * k)),
          builder: (context, touch) => Row(
            children: [
              Flexible(
                child: Text(
                  text,
                  style: type(15 * k, text, color: touch.lit ? Tone.accent : Tone.second, height: 20 / 15),
                ),
              ),
              if (n > 0) ...[
                SizedBox(width: 7 * k),
                AnimatedRotation(
                  turns: _open ? (rtl ? -0.25 : 0.25) : 0,
                  duration: Calm.of(context) ? Duration.zero : Motion.short,
                  curve: Motion.enter,
                  child: Icon(Signs.caretRightBold, size: 12 * k, color: touch.lit ? Tone.accent : Tone.second),
                ),
              ],
            ],
          ),
        ),
        AnimatedSize(
          duration: Calm.of(context) ? Duration.zero : Motion.short,
          curve: Motion.enter,
          alignment: Alignment.topCenter,
          child: !_open
              ? const SizedBox(width: double.infinity)
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (final s in t.did)
                      Padding(
                        padding: EdgeInsets.only(top: 4 * k, bottom: 6 * k),
                        child: Text(
                          w.told(s),
                          style: type(15 * k, w.told(s), color: s.ok ? const Color(0xFFC6CAD2) : Tone.second, height: 21 / 15),
                        ),
                      ),
                  ],
                ),
        ),
      ],
    );
  }
}

enum _How { done, left, now, open }

/// What Orion is at: the parts of a longer request, or the steps that it has done so far, and the one that it does now.
class _Work extends StatelessWidget {
  const _Work(this.turn, {required this.session, required this.k});
  final Turn turn;
  final SessionState session;
  final double k;

  /// More rows than this are not of use to anybody.
  static const _most = 6;

  @override
  Widget build(BuildContext context) {
    final t = turn, s = session, w = Words.of(context);
    final state = w.state(s.link, s.shown, reached: s.reached, order: s.order), doing = t.doing;
    final step = doing == null || !t.acts ? '' : w.doing(doing.kind, doing.name);
    final rows = <({String text, String under, _How how})>[];
    if (t.job.isEmpty) {
      final all = t.did, many = all.length > _most - 1;
      if (many) rows.add((text: w.doneAlready(all.length - (_most - 2)), under: '', how: _How.done));
      for (final d in many ? all.sublist(all.length - (_most - 2)) : all) {
        rows.add((text: w.told(d), under: '', how: d.ok && !d.refused ? _How.done : _How.left));
      }
      if (t.acts) rows.add((text: step.isEmpty || s.phase == Phase.asking ? state : step, under: '', how: _How.now));
    } else {
      final done = t.job.where((p) => p.state == PartState.done).length, many = t.job.length > _most && done > 1;
      if (many) rows.add((text: w.doneAlready(done), under: '', how: _How.done));
      for (final p in t.job) {
        switch (p.state) {
          case PartState.done:
            if (!many) rows.add((text: p.what, under: '', how: _How.done));
          case PartState.doing:
            rows.add((text: p.what, under: step.isNotEmpty ? step : (t.did.isEmpty ? '' : w.told(t.did.last)), how: _How.now));
          case PartState.open:
            if (rows.length < _most + 1) rows.add((text: p.what, under: '', how: _How.open));
        }
      }
    }
    return Semantics(
      container: true,
      liveRegion: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final (i, r) in rows.indexed)
            _Row(
              r.text,
              key: ValueKey((r.how == _How.now, i)),
              under: r.under,
              how: r.how,
              first: i == 0,
              last: i == rows.length - 1,
              since: r.how == _How.now ? t.since : null,
              turns: !s.halts && s.phase != Phase.asking,
              k: k,
            ),
        ],
      ),
    );
  }
}

class _Row extends StatelessWidget {
  const _Row(
    this.text, {
    super.key,
    required this.under,
    required this.how,
    required this.first,
    required this.last,
    required this.since,
    required this.turns,
    required this.k,
  });
  final String text, under;
  final _How how;
  final bool first, last, turns;
  final DateTime? since;
  final double k;

  @override
  Widget build(BuildContext context) {
    final now = how == _How.now;
    return CustomPaint(
      painter: _Thread(up: !first, down: !last, gap: (now ? 17 : 11) * k, k: k, rtl: Directionality.of(context) == TextDirection.rtl),
      child: ConstrainedBox(
        constraints: BoxConstraints(minHeight: (now ? 60 : 52) * k),
        child: Row(
          children: [
            SizedBox.square(
              dimension: 26 * k,
              child: Center(
                child: switch (how) {
                  _How.done => Icon(Signs.checkBold, size: 17 * k, color: Tone.accent),
                  _How.left => Icon(Signs.x, size: 15 * k, color: Tone.second),
                  _How.now => _Ring(turns: turns, size: 26 * k),
                  _How.open => Container(
                    width: 12 * k,
                    height: 12 * k,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      border: Border.all(color: const Color(0x80BED8E8), width: 2 * k),
                    ),
                  ),
                },
              ),
            ),
            SizedBox(width: 13 * k),
            Expanded(
              child: Padding(
                padding: EdgeInsets.symmetric(vertical: 6 * k),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    AnimatedDefaultTextStyle(
                      duration: Motion.quick,
                      style: now ? type(19 * k, text, weight: FontWeight.w600, height: 25 / 19) : type(17 * k, text, color: Tone.second),
                      child: Text(text, maxLines: 2, overflow: TextOverflow.ellipsis),
                    ),
                    if (under.isNotEmpty) Text(under, style: small(k, under), maxLines: 1, overflow: TextOverflow.ellipsis),
                  ],
                ),
              ),
            ),
            if (since != null)
              Padding(
                padding: EdgeInsetsDirectional.only(start: 12 * k),
                child: _Seconds(since!, k: k),
              ),
          ],
        ),
      ),
    );
  }
}

/// The line that leads from one step to the next.
class _Thread extends CustomPainter {
  const _Thread({required this.up, required this.down, required this.gap, required this.k, required this.rtl});
  final bool up, down, rtl;
  final double gap, k;
  @override
  void paint(Canvas canvas, Size size) {
    final x = rtl ? size.width - 13 * k : 13 * k,
        y = size.height / 2,
        paint = Paint()
          ..color = const Color(0x33BED8E8)
          ..strokeWidth = 2 * k
          ..strokeCap = StrokeCap.round;
    if (up && y - gap > 1) canvas.drawLine(Offset(x, 0), Offset(x, y - gap), paint);
    if (down && y + gap < size.height - 1) canvas.drawLine(Offset(x, y + gap), Offset(x, size.height), paint);
  }

  @override
  bool shouldRepaint(_Thread old) => old.up != up || old.down != down || old.gap != gap || old.k != k || old.rtl != rtl;
}

/// The current step. It turns for as long as Orion is at it.
class _Ring extends StatefulWidget {
  const _Ring({required this.turns, required this.size});
  final bool turns;
  final double size;
  @override
  State<_Ring> createState() => _RingState();
}

class _RingState extends State<_Ring> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1300));

  void _sync() {
    final on = widget.turns && !Calm.of(context);
    if (on != _c.isAnimating) on ? _c.repeat() : _c.stop();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(_Ring old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: CustomPaint(size: Size.square(widget.size), painter: _RingPainter(_c)),
  );
}

class _RingPainter extends CustomPainter {
  _RingPainter(this.at) : super(repaint: at);
  final Animation<double> at;
  @override
  void paint(Canvas canvas, Size size) {
    final k = size.width / 26, circle = Rect.fromCircle(center: size.center(Offset.zero), radius: 10.5 * k);
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.6 * k
      ..strokeCap = StrokeCap.round;
    canvas
      ..drawArc(circle, 0, 2 * pi, false, paint..color = const Color(0x4DA8CCD8))
      ..drawArc(circle, 2 * pi * at.value - pi / 2, pi * 2 / 3, false, paint..color = Tone.accent);
  }

  @override
  bool shouldRepaint(_RingPainter old) => old.at != at;
}

/// For how long the current step has been running.
class _Seconds extends ConsumerStatefulWidget {
  const _Seconds(this.since, {required this.k});
  final DateTime since;
  final double k;
  @override
  ConsumerState<_Seconds> createState() => _SecondsState();
}

class _SecondsState extends ConsumerState<_Seconds> {
  late final Timer _each = Timer.periodic(const Duration(seconds: 1), (_) => setState(() {}));

  @override
  void initState() {
    super.initState();
    _each;
  }

  @override
  void dispose() {
    _each.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final n = ref.read(nowProvider)().difference(widget.since).inSeconds;
    if (n < 1) return const SizedBox();
    final text = Words.of(context).seconds(n);
    return ExcludeSemantics(
      child: Text(
        text,
        style: type(15 * widget.k, text, color: Tone.second).copyWith(fontFeatures: const [FontFeature.tabularFigures()]),
      ),
    );
  }
}

/// Values as large numerals, two beside each other.
class _Values extends StatelessWidget {
  const _Values(this.list, {required this.k});
  final List<Figure> list;
  final double k;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final gap = 22 * k, one = (box.maxWidth - gap) / 2;
      return Wrap(
        spacing: gap,
        runSpacing: 18 * k,
        children: [
          for (final f in list)
            Rise(
              key: ValueKey(f.label),
              child: SizedBox(
                width: one,
                child: Reading(f, k: k),
              ),
            ),
        ],
      );
    },
  );
}

/// One value: the numeral with its unit, a line that shows its share, and what it is.
class Reading extends StatelessWidget {
  const Reading(this.figure, {super.key, this.size = 56, this.small = 24, required this.k});
  final Figure figure;
  final double size, small, k;

  @override
  Widget build(BuildContext context) {
    final f = figure, label = Words.of(context).valueLabel(f.label), text = numberText(f.number);
    return Semantics(
      container: true,
      label: '$label, $text ${f.unit}',
      excludeSemantics: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Directionality(
                textDirection: TextDirection.ltr,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.baseline,
                  textBaseline: TextBaseline.alphabetic,
                  children: [
                    Text(text, style: display(size * k, height: 1), maxLines: 1),
                    if (f.unit.isNotEmpty) ...[SizedBox(width: 7 * k), Text(f.unit, style: display(small * k, color: Tone.accent, height: 1.16), maxLines: 1)],
                  ],
                ),
              ),
            ),
          ),
          SizedBox(height: 7 * k),
          Share(f.part ?? 0, k: k),
          SizedBox(height: 8 * k),
          Text(
            label,
            style: type(15 * k, label, color: Tone.second, height: 20 / 15),
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
          ),
        ],
      ),
    );
  }
}

/// A thin line, lit as far as something goes. It is drawn once, when it comes.
class Share extends StatelessWidget {
  const Share(this.part, {super.key, required this.k});
  final double part, k;
  @override
  Widget build(BuildContext context) => TweenAnimationBuilder<double>(
    tween: Tween(begin: 0, end: part.clamp(0, 1).toDouble()),
    duration: Calm.of(context) ? Duration.zero : Motion.long,
    curve: Motion.enter,
    builder: (context, v, _) => Container(
      height: 2 * k,
      alignment: AlignmentDirectional.centerStart,
      decoration: BoxDecoration(color: const Color(0x3DBED8E8), borderRadius: BorderRadius.circular(k)),
      child: FractionallySizedBox(
        widthFactor: v,
        heightFactor: 1,
        child: DecoratedBox(
          decoration: BoxDecoration(color: Tone.accent, borderRadius: BorderRadius.circular(k)),
        ),
      ),
    ),
  );
}
