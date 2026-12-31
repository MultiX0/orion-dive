import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../design/signs.dart';
import '../../design/tokens.dart';

/// The glass of a screen that is off.
const darkGlass = [Color(0xFF1B2228), Color(0xFF11161A)], darkEdge = Color(0x29BED8E8);

/// A computer that is not connected is a small dark screen, a phone a small dark phone, and a place for one more is only its outline.
class DarkScreen extends StatelessWidget {
  const DarkScreen(this.sign, {super.key, this.phone = false, this.empty = false, this.color = Tone.second, required this.k});
  final IconData sign;
  final bool phone, empty;
  final Color color;
  final double k;

  static const size = Size(70, 40), upright = Size(29, 50);

  @override
  Widget build(BuildContext context) {
    final s = (phone ? upright : size) * k;
    return SizedBox(
      width: size.width * k,
      child: Center(
        child: SizedBox.fromSize(
          size: s,
          child: CustomPaint(
            painter: empty ? _Outline(5 * k, k) : _Glass(5 * k),
            child: Icon(sign, size: 20 * k, color: color),
          ),
        ),
      ),
    );
  }
}

class _Glass extends CustomPainter {
  const _Glass(this.radius);
  final double radius;
  @override
  void paint(Canvas canvas, Size size) => paintDark(canvas, Offset.zero & size, radius);
  @override
  bool shouldRepaint(_Glass old) => old.radius != radius;
}

void paintDark(Canvas canvas, Rect rect, double radius) {
  final r = RRect.fromRectAndRadius(rect, Radius.circular(radius));
  canvas
    ..drawRRect(r, Paint()..shader = const LinearGradient(begin: Alignment.topCenter, end: Alignment.bottomCenter, colors: darkGlass).createShader(rect))
    ..drawRRect(
      r.deflate(0.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = darkEdge,
    );
}

/// Short strokes around an empty place. They are divided so that every corner looks the same.
class _Outline extends CustomPainter {
  const _Outline(this.radius, this.width);
  final double radius, width;
  @override
  void paint(Canvas canvas, Size size) {
    final path = Path()..addRRect(RRect.fromRectAndRadius((Offset.zero & size).deflate(width / 2), Radius.circular(radius - width / 2)));
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = width
      ..color = const Color(0x80A8CCD8);
    for (final m in path.computeMetrics()) {
      final n = max(8, (m.length / (5 * width)).round()), step = m.length / n;
      for (var i = 0; i < n; i++) {
        canvas.drawPath(m.extractPath(step * i, step * i + step * 0.6), paint);
      }
    }
  }

  @override
  bool shouldRepaint(_Outline old) => old.radius != radius || old.width != width;
}

/// The place of the first computer.
class EmptyScreen extends StatelessWidget {
  const EmptyScreen({super.key, required this.size, required this.lit, required this.k});
  final Size size;
  final bool lit;
  final double k;
  @override
  Widget build(BuildContext context) => SizedBox.fromSize(
    size: size,
    child: CustomPaint(
      painter: _Outline(10 * k, 1.3 * k),
      child: Icon(Signs.plusBold, size: 34 * k, color: lit ? Tone.text : Tone.accent),
    ),
  );
}
