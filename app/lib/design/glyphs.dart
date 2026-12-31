import 'dart:math';

import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// The program's own signs, drawn with one line on a field of 24.
enum Glyph {
  mic,
  micOff,
  keyboard,
  stop,
  pointer,
  back,
  forward,
  up,
  down,
  close,
  check,
  plus,
  minus,
  send,
  scan,
  lines,
  logo,
  eye,
  arrowLeft,
  arrowRight,
  arrowUp,
  arrowDown,
  more,
}

class GlyphView extends StatelessWidget {
  const GlyphView(this.glyph, {super.key, this.size = 24, this.color = Tone.text, this.weight = 1.7, this.edged = false});
  final Glyph glyph;
  final double size, weight;
  final Color color;

  /// With a dark edge, for signs that stand over the waves or the picture.
  final bool edged;
  @override
  Widget build(BuildContext context) =>
      CustomPaint(size: Size.square(size), painter: _GlyphPainter(glyph, color, weight, edged, Directionality.of(context) == TextDirection.rtl));
}

class _GlyphPainter extends CustomPainter {
  const _GlyphPainter(this.glyph, this.color, this.weight, this.edged, this.rtl);
  final Glyph glyph;
  final Color color;
  final double weight;
  final bool edged, rtl;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    // Only the ways "back" and "forward" depend on the reading direction.
    if (rtl && (glyph == Glyph.back || glyph == Glyph.forward)) {
      canvas.translate(24, 0);
      canvas.scale(-1, 1);
    }
    Paint pen(Color color, double width) => Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = width
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final line = pen(color, weight), fill = Paint()..color = color;
    final (strokes, solids) = _paths[glyph] ??= _draw(glyph);
    if (edged) {
      // Three wide lines look as soft as a blur here and cost far less.
      for (final (more, light) in const [(7.5, 0x24), (5.0, 0x38), (2.6, 0x66)]) {
        final dark = Tone.ground.withAlpha(light);
        canvas.drawPath(strokes, pen(dark, weight + more));
        canvas.drawPath(solids, pen(dark, more));
      }
    }
    canvas.drawPath(strokes, line);
    canvas.drawPath(solids, fill);
  }

  static final _paths = <Glyph, (Path, Path)>{};

  static (Path, Path) _draw(Glyph g) {
    final (s, f) = (Path(), Path());
    void lines(List<List<double>> all) {
      for (final p in all) {
        s.moveTo(p[0], p[1]);
        for (var i = 2; i < p.length; i += 2) {
          s.lineTo(p[i], p[i + 1]);
        }
      }
    }

    void round(Path p, double x, double y, double w, double h, double r) => p.addRRect(RRect.fromLTRBR(x, y, x + w, y + h, Radius.circular(r)));
    void dot(double x, double y, double r) => f.addOval(Rect.fromCircle(center: Offset(x, y), radius: r));

    switch (g) {
      case Glyph.mic || Glyph.micOff:
        round(s, 9, 3, 6, 11.4, 3);
        s.addArc(Rect.fromCircle(center: const Offset(12, 11.4), radius: 6.4), 0, pi);
        lines([
          [12, 17.8, 12, 21],
          if (g == Glyph.micOff) [4.4, 3.6, 19.6, 20.4],
        ]);
      case Glyph.keyboard:
        round(s, 2.6, 6, 18.8, 12, 2.8);
        for (final x in const [6.6, 10.2, 13.8, 17.4]) {
          dot(x, 10.1, 0.95);
        }
        lines([
          [8.8, 14.3, 15.2, 14.3],
        ]);
      case Glyph.stop:
        round(f, 5.6, 5.6, 12.8, 12.8, 2.9);
      case Glyph.pointer:
        lines([
          [5.4, 4.2, 19, 10.7, 12.9, 12.9, 10.4, 19, 5.4, 4.2],
        ]);
        s.close();
      case Glyph.back:
        lines([
          [14.6, 5.4, 8, 12, 14.6, 18.6],
        ]);
      case Glyph.forward:
        lines([
          [9.4, 5.4, 16, 12, 9.4, 18.6],
        ]);
      case Glyph.up:
        lines([
          [5.4, 14.6, 12, 8, 18.6, 14.6],
        ]);
      case Glyph.down:
        lines([
          [5.4, 9.4, 12, 16, 18.6, 9.4],
        ]);
      case Glyph.close:
        lines([
          [6.2, 6.2, 17.8, 17.8],
          [17.8, 6.2, 6.2, 17.8],
        ]);
      case Glyph.check:
        lines([
          [5.2, 12.6, 9.9, 17.2, 18.8, 7],
        ]);
      case Glyph.plus:
        lines([
          [12, 5, 12, 19],
          [5, 12, 19, 12],
        ]);
      case Glyph.minus:
        lines([
          [5, 12, 19, 12],
        ]);
      case Glyph.send:
        lines([
          [12, 19, 12, 5.4],
          [6, 11.2, 12, 5.2, 18, 11.2],
        ]);
      case Glyph.scan:
        for (final (x, y) in const [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]) {
          Offset at(double a, double b) => Offset(12 + x * a, 12 + y * b);
          s.moveTo(at(-8, -3.6).dx, at(-8, -3.6).dy);
          s.lineTo(at(-8, -5.8).dx, at(-8, -5.8).dy);
          s.quadraticBezierTo(at(-8, -8).dx, at(-8, -8).dy, at(-5.8, -8).dx, at(-5.8, -8).dy);
          s.lineTo(at(-3.6, -8).dx, at(-3.6, -8).dy);
        }
      case Glyph.lines:
        lines([
          [4.8, 7, 19.2, 7],
          [4.8, 12, 19.2, 12],
          [4.8, 17, 12.8, 17],
        ]);
      case Glyph.logo:
        for (final (x, y) in const [(5.0, 5.0), (12.7, 5.0), (5.0, 12.7), (12.7, 12.7)]) {
          round(f, x, y, 6.3, 6.3, 1.2);
        }
      case Glyph.eye:
        s
          ..moveTo(2.8, 12)
          ..cubicTo(5.4, 7.4, 8.5, 5.4, 12, 5.4)
          ..cubicTo(15.5, 5.4, 18.6, 7.4, 21.2, 12)
          ..cubicTo(18.6, 16.6, 15.5, 18.6, 12, 18.6)
          ..cubicTo(8.5, 18.6, 5.4, 16.6, 2.8, 12)
          ..close()
          ..addOval(Rect.fromCircle(center: const Offset(12, 12), radius: 2.9));
      case Glyph.more:
        for (final x in const [5.4, 12.0, 18.6]) {
          dot(x, 12, 1.5);
        }
      case Glyph.arrowLeft || Glyph.arrowRight || Glyph.arrowUp || Glyph.arrowDown:
        final turn = switch (g) {
          Glyph.arrowLeft => pi,
          Glyph.arrowUp => -pi / 2,
          Glyph.arrowDown => pi / 2,
          _ => 0.0,
        };
        final arrow = Path()
          ..moveTo(5, 12)
          ..lineTo(18.6, 12)
          ..moveTo(12.8, 6.2)
          ..lineTo(18.6, 12)
          ..lineTo(12.8, 17.8);
        final m = Matrix4.translationValues(12, 12, 0)
          ..rotateZ(turn)
          ..translateByDouble(-12, -12, 0, 1);
        s.addPath(arrow, Offset.zero, matrix4: m.storage);
    }
    return (s, f);
  }

  @override
  bool shouldRepaint(_GlyphPainter old) => old.glyph != glyph || old.color != color || old.weight != weight || old.edged != edged || old.rtl != rtl;
}
