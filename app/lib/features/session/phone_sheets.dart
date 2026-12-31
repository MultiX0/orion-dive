import 'dart:math';

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/bar.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/ladder.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/room.dart';
import '../../design/sheet.dart';
import '../../design/signs.dart';
import '../../design/slide.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import '../memory/memory_screen.dart';
import 'modes.dart';
import 'question.dart';
import 'session_screen.dart';
import 'session_state.dart';
import 'turn_view.dart' show Share;

/// Tells how high something has become, in points of the screen.
class Measured extends SingleChildRenderObjectWidget {
  const Measured({super.key, required this.onHigh, super.child});
  final ValueChanged<double> onHigh;
  @override
  RenderObject createRenderObject(BuildContext context) => _RenderMeasured(onHigh);
  @override
  void updateRenderObject(BuildContext context, covariant RenderObject renderObject) => (renderObject as _RenderMeasured).onHigh = onHigh;
}

class _RenderMeasured extends RenderProxyBox {
  _RenderMeasured(this.onHigh);
  ValueChanged<double> onHigh;
  double? _told;

  @override
  void performLayout() {
    super.performLayout();
    if (size.height == _told) return;
    final high = _told = size.height;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (attached) onHigh(high);
    });
  }
}

/// A question that Orion waits for. What cannot be undone has to be pulled, everything else is a key, and the white one always means no.
class QuestionSheet extends StatelessWidget {
  const QuestionSheet(this.page, this.session, {super.key, required this.asked, required this.topic, required this.most, required this.k});
  final SessionScreenState page;
  final SessionState session;
  final Asked asked;
  final Object topic;
  final double most, k;

  static IconData _sign(Effect? e) => switch (e) {
    Effect.delete => Signs.trash,
    Effect.power => Signs.power,
    Effect.pay => Signs.creditCard,
    Effect.send => Signs.arrowUpBold,
    Effect.guard || Effect.secret => Signs.shield,
    _ => Signs.checkBold,
  };

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), a = asked, topic = this.topic, q = topic is Question ? topic : null, full = topic == Mode.full;
    final pulls = full || q != null && (q.undo == Undo.never || q.touch || q.critical || q.effect == Effect.pay);
    final finger = session.finger && !page.leaving && session.wanted == null;
    // What has to be pulled for one step cannot be had with one touch for all that follow.
    final always = a.always.isNotEmpty && !pulls;
    return AskedGuard(
      onAnswer: (yes, {always = false}) => page.answer(topic, yes, always),
      onKey: page.wrote && !page.leaving ? page.write : null,
      always: always,
      sudden: page.sudden && !page.leaving,
      wait: const Duration(milliseconds: 600),
      builder: (context, to) => Sheet(
        k: k,
        most: most,
        label: a.title,
        onClose: to.open ? () => to.say(false) : null,
        foot: AnimatedOpacity(
          opacity: to.pale ? 0.4 : 1,
          duration: Motion.quick,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (pulls)
                SlideTo(
                  full ? w.slideToFull : w.slideTo(q!),
                  sign: full ? Signs.shield : _sign(q?.effect),
                  focus: to.yes,
                  k: k,
                  onDone: to.open ? () => to.say(true) : null,
                )
              else
                WideKey(a.yes, focus: to.yes, high: 62, k: k, onTap: () => to.say(true)),
              if (always)
                Padding(
                  padding: EdgeInsets.only(top: 10 * k),
                  child: WideKey(a.always, focus: to.always, high: 54, k: k, onTap: () => to.say(true, always: true)),
                ),
              SizedBox(height: 10 * k),
              WhiteKey(q == null ? a.no : w.keep(q), focus: to.no, k: k, onTap: () => to.say(false)),
            ],
          ),
        ),
        child: Padding(
          padding: EdgeInsets.fromLTRB(20 * k, 12 * k, 20 * k, 10 * k),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Semantics(
                liveRegion: true,
                header: true,
                label: a.title,
                excludeSemantics: true,
                child: Text.rich(
                  TextSpan(
                    children: [
                      WidgetSpan(
                        alignment: PlaceholderAlignment.middle,
                        child: Padding(
                          padding: EdgeInsetsDirectional.only(end: 10 * k),
                          child: Star(18 * k),
                        ),
                      ),
                      TextSpan(text: bound(a.title)),
                    ],
                  ),
                  style: type(25 * k, a.title, weight: FontWeight.w600, height: 32 / 25),
                  textDirection: directionOf(a.title),
                ),
              ),
              if (finger) _line(w.byHand, k, color: Tone.accent),
              if (a.at.isNotEmpty) _line(a.at, k),
              for (final r in a.why) r.heavy ? _Heavy(r.text, k: k) : _line(r.text, k),
              if (a.detail.isNotEmpty) _Exact(a.detail, code: a.code, k: k),
            ],
          ),
        ),
      ),
    );
  }

  static Widget _line(String text, double k, {Color color = Tone.second}) => Padding(
    padding: EdgeInsets.only(top: 8 * k),
    child: Text(
      bound(text),
      style: type(17 * k, text, color: color, height: 24 / 17),
    ),
  );
}

/// What makes it dangerous.
class _Heavy extends StatelessWidget {
  const _Heavy(this.text, {required this.k});
  final String text;
  final double k;
  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.only(top: 8 * k),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          height: MediaQuery.textScalerOf(context).scale(24 * k),
          child: Icon(Signs.warningCircleFill, size: 22 * k, color: Tone.warm),
        ),
        SizedBox(width: 9 * k),
        Expanded(
          child: Text(
            bound(text),
            style: type(17 * k, text, color: Tone.warm, height: 24 / 17),
          ),
        ),
      ],
    ),
  );
}

/// The command that would run, the paths, or the text that would be sent, in full.
class _Exact extends StatelessWidget {
  const _Exact(this.text, {required this.code, required this.k});
  final String text;
  final bool code;
  final double k;
  @override
  Widget build(BuildContext context) => Container(
    margin: EdgeInsets.only(top: 14 * k),
    padding: EdgeInsets.symmetric(horizontal: 14 * k, vertical: 12 * k),
    decoration: BoxDecoration(color: const Color(0x5C000000), borderRadius: BorderRadius.circular(14 * k)),
    child: Directionality(
      textDirection: code ? TextDirection.ltr : directionOf(text) ?? Directionality.of(context),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (code) ...[Icon(Signs.terminalWindow, size: 20 * k, color: Tone.second), SizedBox(width: 11 * k)],
          Expanded(
            child: Text(
              text,
              style: code ? mono(13 * k, color: const Color(0xFFC9CCD1), height: 20 / 13) : type(15 * k, text, color: const Color(0xFFC9CCD1), height: 22 / 15),
            ),
          ),
        ],
      ),
    ),
  );
}

/// Everything about this computer that is not a request: how it is connected, what it costs, how much Orion may do alone, and the ways from here.
class ComputerSheet extends ConsumerWidget {
  const ComputerSheet(this.page, this.session, {super.key, required this.ms, required this.most, required this.onClose, required this.k});
  final SessionScreenState page;
  final SessionState session;

  /// The last times to the computer and back.
  final List<int> ms;
  final double most, k;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = session, w = Words.of(context), app = ref.watch(appProvider), spent = s.spending, settings = app.settings;
    // Full access is given only to a computer that is connected, and never kept.
    final modes = s.connected ? Mode.values : Modes.kept, serves = !s.watches;
    final limit = (spent?.limit ?? 0) > 0 ? spent!.limit : settings.limitUsd, total = spent?.total ?? 0;
    return Sheet(
      k: k,
      most: most,
      label: s.name,
      onClose: onClose,
      child: Padding(
        padding: EdgeInsets.fromLTRB(12 * k, 4 * k, 12 * k, 0),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (s.connected)
              Padding(
                padding: EdgeInsets.fromLTRB(8 * k, 0, 8 * k, 20 * k),
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(
                      child: _Number(
                        '${max(1, s.ms)}',
                        unit: 'ms',
                        label: w.way(s.link, 0),
                        line: CustomPaint(
                          painter: _Pulse([...ms], k),
                          child: SizedBox(height: 8 * k),
                        ),
                        k: k,
                      ),
                    ),
                    if (serves) ...[
                      SizedBox(width: 22 * k),
                      Expanded(
                        child: _Number(
                          w.usd(total),
                          label: w.spentOf(limit),
                          line: Padding(
                            padding: EdgeInsets.symmetric(vertical: 3 * k),
                            child: Share(limit > 0 ? total / limit : 0, k: k),
                          ),
                          k: k,
                        ),
                      ),
                    ],
                  ],
                ),
              ),
            if (serves) ...[
              Ladder(
                names: [for (final m in modes) w.modeName(m)],
                at: max(0, modes.indexOf(s.mode)),
                label: w.mode,
                warm: modes.indexOf(Mode.full),
                k: k,
                onPick: (i) => modes[i] == Mode.full && s.mode != Mode.full ? page.pick(Mode.full) : page.session.setMode(modes[i]),
              ),
              Padding(
                padding: EdgeInsets.fromLTRB(20 * k, 10 * k, 20 * k, 18 * k),
                child: Even(
                  w.modeHow(s.mode),
                  style: type(15 * k, w.modeHow(s.mode), height: 21 / 15),
                  align: TextAlign.center,
                  lines: 3,
                ),
              ),
            ],
            Group(
              k: k,
              children: [
                if (serves && s.connected) Item(w.takeOver, sign: Signs.handPointing, high: 54, k: k, onTap: page.takeOver),
                if (serves)
                  Item(
                    w.history,
                    sign: Signs.clockCounterClockwise,
                    high: 54,
                    k: k,
                    end: Chevron(k: k),
                    onTap: () => page.history(Shape.upright, s.device.id),
                  ),
                if (serves)
                  Item(
                    w.memory,
                    sign: Signs.notebook,
                    high: 54,
                    k: k,
                    end: Chevron(k: k),
                    onTap: () {
                      onClose();
                      show<void>(context, MemoryScreen(device: s.device));
                    },
                  ),
                Item(
                  w.picture,
                  sign: Signs.monitor,
                  value: w.pictureKind(settings.picture),
                  high: 54,
                  k: k,
                  onTap: () => ref.read(appProvider.notifier).change({
                    'picture': switch (settings.picture) {
                      'auto' => 'sharp',
                      'sharp' => 'saving',
                      _ => 'auto',
                    },
                  }),
                ),
                Item(
                  w.marks,
                  lines: 2,
                  sign: Signs.cursorClick,
                  toggled: settings.marks,
                  high: 54,
                  k: k,
                  onTap: () => ref.read(appProvider.notifier).change({'marks': !settings.marks}),
                ),
              ],
            ),
            SizedBox(height: 12 * k),
            Group(
              k: k,
              children: [Item(w.disconnect, sign: Signs.signOut, high: 54, k: k, onTap: page.disconnect)],
            ),
          ],
        ),
      ),
    );
  }
}

class _Number extends StatelessWidget {
  const _Number(this.text, {this.unit = '', required this.label, required this.line, required this.k});
  final String text, unit, label;
  final Widget line;
  final double k;
  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    label: '$text $unit, $label',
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
                  Text(text, style: display(42 * k, height: 46 / 42), maxLines: 1),
                  if (unit.isNotEmpty) ...[SizedBox(width: 7 * k), Text(unit, style: display(20 * k, color: Tone.accent, height: 1.2), maxLines: 1)],
                ],
              ),
            ),
          ),
        ),
        line,
        SizedBox(height: 5 * k),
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

/// How long the last words took to the computer and back, as a line.
class _Pulse extends CustomPainter {
  const _Pulse(this.ms, this.k);
  final List<int> ms;
  final double k;
  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2 * k
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..color = Tone.good;
    final low = ms.isEmpty ? 0 : ms.reduce(min), high = ms.isEmpty ? 0 : ms.reduce(max), all = max(8, high - low);
    double y(int v) => size.height - 1.5 * k - (v - low) / all * (size.height - 3 * k);
    if (ms.length < 2) {
      canvas.drawLine(Offset(k, y(low)), Offset(size.width - k, y(low)), paint);
      return;
    }
    final step = (size.width - 2 * k) / (ms.length - 1), path = Path()..moveTo(k, y(ms.first));
    for (var i = 1; i < ms.length; i++) {
      path.lineTo(k + i * step, y(ms[i]));
    }
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_Pulse old) => old.k != k || old.ms.length != ms.length || old.ms.lastOrNull != ms.lastOrNull;
}
