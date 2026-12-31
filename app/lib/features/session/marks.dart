import 'dart:async';
import 'dart:math';

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../../core/event.dart';
import '../../design/tokens.dart';
import 'lens.dart';
import 'second_hand.dart';

/// What Orion is about to touch and what it does, drawn sharp over the picture.
class MarksLayer extends StatefulWidget {
  const MarksLayer({super.key, required this.marks, required this.pointer, required this.lens, required this.aspect, required this.calm});

  /// Null takes everything away.
  final Stream<Mark?> marks;
  final ValueNotifier<Offset?> pointer;
  final Lens lens;
  final double aspect;
  final bool calm;
  @override
  State<MarksLayer> createState() => MarksLayerState();
}

class MarksLayerState extends State<MarksLayer> with SingleTickerProviderStateMixin {
  final _hand = SecondHand();
  late final Ticker _ticker;
  late StreamSubscription<Mark?> _sub;
  Duration _started = Duration.zero;

  @override
  void initState() {
    super.initState();
    _ticker = createTicker(_tick);
    _sub = widget.marks.listen(_on);
  }

  @override
  void didUpdateWidget(MarksLayer oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.marks != widget.marks) {
      _sub.cancel();
      _sub = widget.marks.listen(_on);
    }
  }

  /// Where the second pointer is now, in parts of the other screen.
  @visibleForTesting
  Offset? get pointer => _hand.shown > 0.01 ? _hand.pointer : null;

  void _on(Mark? m) {
    _hand.calm = widget.calm;
    m == null ? _hand.rest() : _hand.take(m, widget.pointer.value);
    if (!_ticker.isActive) {
      _started = _hand.now;
      _ticker.start();
    }
  }

  void _tick(Duration t) {
    if (!_hand.advance(_started + t)) _ticker.stop();
  }

  @override
  void dispose() {
    _sub.cancel();
    _ticker.dispose();
    _hand.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => IgnorePointer(
    child: RepaintBoundary(
      child: CustomPaint(size: Size.infinite, painter: _MarksPainter(_hand, widget.lens, widget.aspect, MediaQuery.textScalerOf(context))),
    ),
  );
}

class _MarksPainter extends CustomPainter {
  _MarksPainter(this.hand, this.lens, this.aspect, this.scaler) : super(repaint: Listenable.merge([hand, lens]));
  final SecondHand hand;
  final Lens lens;
  final double aspect;
  final TextScaler scaler;
  static const _shade = Color(0xFF09090B);

  @override
  void paint(Canvas canvas, Size size) {
    final to = lens.place(size, aspect);
    Offset at(Offset p) => Offset(to.left + p.dx * to.width, to.top + p.dy * to.height);
    Rect over(Rect r) => Rect.fromPoints(at(r.topLeft), at(r.bottomRight));
    final unit = (to.width / 760).clamp(0.72, 1.25);

    final outline = hand.outline;
    if (outline != null && hand.seen > 0.01) {
      final a = hand.seen, r = RRect.fromRectAndRadius(over(outline).inflate(3 * unit + (1 - a) * 9), Radius.circular(6 * unit));
      canvas.drawPath(
        Path()
          ..fillType = PathFillType.evenOdd
          ..addRect(to)
          ..addRRect(r),
        Paint()..color = _shade.withValues(alpha: 0.36 * a),
      );
      final line = Paint()..style = PaintingStyle.stroke;
      canvas.drawRRect(
        r.inflate(1.5 * unit),
        line
          ..strokeWidth = 2.6 * unit
          ..color = _shade.withValues(alpha: 0.55 * a),
      );
      canvas.drawRRect(
        r,
        line
          ..strokeWidth = 2 * unit
          ..color = Tone.accent.withValues(alpha: a),
      );
    }

    final t = hand.t;
    if (hand.press case final p? when t >= hand.pressed && t < hand.pressed + 0.3) {
      final k = Motion.enter.transform((t - hand.pressed) / 0.3), c = at(p), ring = Paint()..style = PaintingStyle.stroke;
      canvas.drawCircle(
        c,
        (5 + 19 * k) * unit + 1.2,
        ring
          ..strokeWidth = 4 * (1 - k) * unit + 1
          ..color = _shade.withValues(alpha: 0.4 * (1 - k)),
      );
      canvas.drawCircle(
        c,
        (5 + 19 * k) * unit,
        ring
          ..strokeWidth = 3.2 * (1 - k) * unit + 0.6
          ..color = Tone.accent.withValues(alpha: 1 - k * k),
      );
    }

    if (hand.wheel case final p? when t >= hand.wheeled && t < hand.wheeled + 0.6) {
      final k = (t - hand.wheeled) / 0.6, light = sin(pi * k), c = at(p) + Offset(20 * unit, 4 * unit);
      for (var i = -1; i <= 1; i++) {
        final y = c.dy + i * 9 * unit;
        canvas.drawLine(
          Offset(c.dx - 4 * unit, y),
          Offset(c.dx + 4 * unit, y),
          Paint()
            ..strokeWidth = 2.2 * unit
            ..strokeCap = StrokeCap.round
            ..color = Tone.accent.withValues(alpha: light * (1 - 0.35 * (i - (k * 3 - 1.5)).abs()).clamp(0, 1)),
        );
      }
    }

    if (hand.typedAt case final place? when hand.typedLight > 0.01 && hand.typed.isNotEmpty) _typed(canvas, to, over(place), unit);

    if (hand.pointer case final p? when hand.shown > 0.01) {
      final down = t >= hand.pressed - 0.05 && t < hand.pressed + 0.14 ? 0.86 : 1.0, c = at(p);
      canvas.save();
      canvas.translate(c.dx, c.dy);
      final arrow = _arrow(25 * unit * down);
      canvas.drawPath(
        arrow,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeJoin = StrokeJoin.round
          ..strokeWidth = 3.4 * unit
          ..color = _shade.withValues(alpha: 0.85 * hand.shown),
      );
      canvas.drawPath(arrow, Paint()..color = Tone.accent.withValues(alpha: hand.shown));
      canvas.restore();
    }
  }

  /// A pointer without a tail, so that it is not taken for the real one.
  static Path _arrow(double size) {
    final k = size / 24;
    return Path()
      ..moveTo(0, 0)
      ..lineTo(5.6 * k, 19.4 * k)
      ..quadraticBezierTo(6.3 * k, 21.2 * k, 7.2 * k, 19.5 * k)
      ..lineTo(10.4 * k, 11.9 * k)
      ..quadraticBezierTo(10.8 * k, 10.9 * k, 11.8 * k, 10.5 * k)
      ..lineTo(19.4 * k, 7.3 * k)
      ..quadraticBezierTo(21.1 * k, 6.4 * k, 19.3 * k, 5.7 * k)
      ..close();
  }

  void _typed(Canvas canvas, Rect screen, Rect field, double unit) {
    final n = hand.typedCount, all = hand.typed;
    var end = min(n, all.length);
    if (end > 0 && end < all.length && all.codeUnitAt(end - 1) & 0xFC00 == 0xD800) end++;
    if (end == 0) return;
    final p = TextPainter(
      text: TextSpan(
        text: all.substring(0, end).replaceAll('\n', ' '),
        style: sans(
          scaler.scale(15.5 * unit.clamp(0.9, 1.2)),
          weight: FontWeight.w600,
          height: 1.3,
          color: Tone.text.withValues(alpha: hand.typedLight),
        ),
      ),
      maxLines: 1,
      textDirection: TextDirection.ltr,
    )..layout();
    final most = screen.width * 0.7, w = min(p.width, most), pad = 9 * unit;
    final below = field.bottom + 12 * unit + p.height + pad < screen.bottom;
    final x = min(max(field.left, screen.left + pad), max(screen.left + pad, screen.right - w - pad)),
        y = below ? field.bottom + 12 * unit : field.top - 12 * unit - p.height;
    final box = Rect.fromLTWH(x, y, w, p.height);
    // A soft shadow without an edge keeps the words readable on a white window.
    canvas.drawRRect(
      RRect.fromRectAndRadius(box.inflate(pad * 0.7), Radius.circular(pad)),
      Paint()
        ..color = _shade.withValues(alpha: 0.86 * hand.typedLight)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, 7 * unit),
    );
    canvas.save();
    canvas.clipRect(box.inflate(2));
    // Of a long text the end is seen, where it is being written.
    p.paint(canvas, Offset(x + w - p.width, y));
    canvas.restore();
    p.dispose();
  }

  @override
  bool shouldRepaint(_MarksPainter old) => old.hand != hand || old.lens != lens || old.aspect != aspect || old.scaler != scaler;
}
