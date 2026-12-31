import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import '../../design/tokens.dart';
import 'camera.dart';
import 'fold.dart';
import 'picture.dart' show arrowPath;
import 'places.dart';

/// What Orion touches, on the view of a phone: the row of the control stays bright, a ring lies around the control, and the pointer comes with a light
/// trail. Everything is in the points of the design, the canvas makes them larger.
class PointingPainter extends CustomPainter {
  PointingPainter(this.camera, {required this.k, this.marks = true}) : super(repaint: Listenable.merge([camera, camera.hand]));
  final Camera camera;
  final double k;

  /// Without them only the pointer of the computer itself is drawn.
  final bool marks;

  static const _dim = Color(0xFFCDDAE2), _ring = Color(0xFF1C7EA6), _final = Color(0xFFC4552F), _warm = Color(0xFFFBDCD1);

  @override
  void paint(Canvas canvas, Size size) {
    final fold = camera.value, window = Offset.zero & fold.window;
    canvas
      ..scale(k)
      ..clipRRect(RRect.fromRectAndRadius(window, const Radius.circular(corner)));
    if (marks) _marks(canvas, fold, window);
    if (camera.real > 0.01) _real(canvas, fold);
  }

  void _marks(Canvas canvas, Fold fold, Rect window) {
    final hand = camera.hand, light = camera.shade, control = hand.outline;
    if (light > 0.01 && camera.row != null) {
      final row = RRect.fromRectAndRadius(fold.rect(camera.row!).intersect(window.inflate(10)), const Radius.circular(7));
      // Multiplied by a colour, so white becomes that colour and black stays black.
      Paint by(Color c, double a) => Paint()
        ..color = Color.lerp(const Color(0xFFFFFFFF), c, a)!
        ..blendMode = BlendMode.modulate;
      canvas.drawPath(
        Path()
          ..fillType = PathFillType.evenOdd
          ..addRect(window.inflate(1))
          ..addRRect(row),
        by(_dim, light),
      );
      if (camera.warm > 0.01) canvas.drawRRect(row, by(_warm, light * camera.warm));
    }
    if (control != null && hand.seen > 0.01) _around(canvas, fold.rect(_pixels(control)), window, min(light, hand.seen));
    if (hand.wheel case final p? when hand.t >= hand.wheeled && hand.t < hand.wheeled + 0.6) _wheel(canvas, _at(fold, p), (hand.t - hand.wheeled) / 0.6);
    if (hand.goal != null && hand.shown > 0.01) _pointer(canvas, fold, window);
  }

  Offset _at(Fold fold, Offset part) => fold.place(Offset(part.dx * camera.screen.width, part.dy * camera.screen.height));

  /// The ring beats once when Orion presses. A control at the edge of the window keeps all of it.
  void _around(Canvas canvas, Rect control, Rect window, double light) {
    final hand = camera.hand, since = hand.t - hand.pressed, beat = since >= 0 && since < 0.28 ? sin(pi * since / 0.28) : 0.0;
    final all = control.inflate(6 + 3 * beat), r = all.intersect(window.deflate(5));
    if (r.width < 8 || r.height < 8 || light < 0.01) return;
    final ring = RRect.fromRectAndRadius(r, Radius.circular(min(r.height / 2, 24)));
    void line(double wide, Color c) => canvas.drawRRect(
      ring,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = wide
        ..color = c.withValues(alpha: light),
    );
    line(6, const Color(0xFFFFFFFF));
    line(3, Color.lerp(_ring, _final, camera.warm)!);
  }

  void _wheel(Canvas canvas, Offset at, double t) {
    final light = sin(pi * t);
    for (var i = -1; i <= 1; i++) {
      final y = at.dy + 4 + i * 9, a = light * (1 - 0.35 * (i - (t * 3 - 1.5)).abs()).clamp(0, 1);
      for (final (wide, color) in const [(5.6, Color(0xFFFFFFFF)), (2.6, _ring)]) {
        canvas.drawLine(
          Offset(at.dx + 16, y),
          Offset(at.dx + 24, y),
          Paint()
            ..strokeWidth = wide
            ..strokeCap = StrokeCap.round
            ..color = color.withValues(alpha: a),
        );
      }
    }
  }

  /// Under a small control and not on it, so that it can be read.
  void _pointer(Canvas canvas, Fold fold, Rect window) {
    final hand = camera.hand, control = hand.target;
    var goal = _at(fold, hand.goal!);
    if (control != null) {
      final r = fold.rect(_pixels(control)), small = r.width < 60 && r.height < 30;
      goal = r.center + (small ? const Offset(4, 14) : Offset.zero);
    }
    final from = _at(fold, hand.start ?? hand.goal!), t = hand.way, way = goal - from, bend = Offset(way.dy, -way.dx) * 0.1;
    final tip = Offset.lerp(from, goal, t)! + bend * (4 * t * (1 - t)), a = hand.shown;
    if (t > 0.05) _trail(canvas, tip, from - tip, a * min(1, t * 1.6));
    final down = hand.t >= hand.pressed - 0.05 && hand.t < hand.pressed + 0.14 ? 0.86 : 1.0;
    canvas
      ..save()
      ..translate(tip.dx, tip.dy)
      ..scale(1.15 * down);
    canvas.drawPath(
      _arrow,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeJoin = StrokeJoin.round
        ..strokeWidth = 4
        ..color = const Color(0xFF0C1A21).withValues(alpha: a),
    );
    canvas
      ..drawPath(_arrow, Paint()..color = const Color(0xFFB9DCE8).withValues(alpha: a))
      ..restore();
  }

  Rect _pixels(Rect parts) =>
      Rect.fromLTRB(parts.left * camera.screen.width, parts.top * camera.screen.height, parts.right * camera.screen.width, parts.bottom * camera.screen.height);

  /// The last piece of the way that the pointer has come. It is drawn once for a way from below and turned to where he really comes from.
  static void _trail(Canvas canvas, Offset tip, Offset back, double light) {
    const own = Offset(30, 146);
    final far = back.distance, long = min(far, 149) / 149;
    if (far < 26) return;
    final turn = back.direction - own.direction, c = cos(turn) * long, s = sin(turn) * long;
    Offset at(double x, double y) => tip + Offset(x * c - y * s, x * s + y * c);
    // It ends at the tail of the arrow when it comes from that side, else at its tip.
    final tail = (Offset.fromDirection(back.direction - const Offset(9, 19).direction)).dx > 0.6, to = tail ? tip + const Offset(9, 19) : tip + back / far * 6;
    final start = at(30, 146), one = at(37, 88), two = at(27, 56);
    canvas.drawPath(
      Path()
        ..moveTo(start.dx, start.dy)
        ..cubicTo(one.dx, one.dy, two.dx, two.dy, to.dx, to.dy),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 2.6
        ..strokeCap = StrokeCap.round
        ..shader = ui.Gradient.linear(start, to, [_ring.withValues(alpha: 0), _ring.withValues(alpha: 0.9 * light)]),
    );
  }

  /// A pointer without a tail, so that it is not taken for the real one.
  static final _arrow = Path()
    ..moveTo(0, 0)
    ..lineTo(6.4, 19.2)
    ..cubicTo(6.7, 20.1, 8, 20.1, 8.3, 19.2)
    ..lineTo(10.8, 11.6)
    ..cubicTo(10.9, 11.3, 11.1, 11.1, 11.4, 11)
    ..lineTo(19, 8.5)
    ..cubicTo(19.9, 8.2, 19.9, 6.9, 19, 6.6)
    ..close();

  void _real(Canvas canvas, Fold fold) {
    final p = camera.live.pointer.value;
    if (p == null) return;
    final at = _at(fold, p), arrow = arrowPath((fold.scale * 20).clamp(11, 24).toDouble());
    canvas
      ..save()
      ..translate(at.dx, at.dy);
    canvas.drawPath(
      arrow,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeJoin = StrokeJoin.round
        ..strokeWidth = 2
        ..color = const Color(0xFF000000).withValues(alpha: 0.9 * camera.real),
    );
    canvas
      ..drawPath(arrow, Paint()..color = Tone.text.withValues(alpha: camera.real))
      ..restore();
  }

  @override
  bool shouldRepaint(PointingPainter old) => old.camera != camera || old.k != k || old.marks != marks;
}
