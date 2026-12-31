import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import 'fold.dart';
import 'places.dart';

/// Draws what a view shows of a picture: the pieces beside each other, and at every seam the shadow of the piece that lies on top.
/// Everything is in the points of the design, the canvas makes them larger.
void paintFold(Canvas canvas, ui.Image image, Size screen, Fold fold) {
  final by = Size(image.width / screen.width, image.height / screen.height), window = fold.window;
  final bottom = min(fold.bottom, screen.height), high = fold.y(bottom), pieces = fold.pieces;
  // Close up every pixel becomes several, and the simplest filter makes stairs out of the letters.
  final paint = Paint()..filterQuality = FilterQuality.medium;
  for (final (i, p) in pieces.indexed) {
    // A little of what is taken out stays under the next piece, or a thin line would shine through between them.
    final more = i < pieces.length - 1 ? 0.35 / fold.scale : 0.0, x = fold.x(p.from), to = p.to + more;
    canvas.drawImageRect(
      image,
      Rect.fromLTRB(p.from * by.width, fold.top * by.height, to * by.width, bottom * by.height),
      Rect.fromLTRB(x, 0, x + (to - p.from) * fold.scale, high),
      paint,
    );
  }
  for (final p in pieces) {
    if (p.seam case final seam? when seam.depth > 0) _paintSeam(canvas, fold.x(p.from), window.height, seam.depth);
  }
}

const _crease = Color(0xFF102230);

void _paintSeam(Canvas canvas, double x, double high, double depth) {
  Color shade(double a) => _crease.withValues(alpha: a * depth);
  canvas
    ..drawRect(
      Rect.fromLTRB(x - 14, 0, x, high),
      Paint()..shader = ui.Gradient.linear(Offset(x - 14, 0), Offset(x, 0), [shade(0), shade(0.05), shade(0.105)], const [0, 0.686, 1]),
    )
    ..drawRect(Rect.fromLTWH(x, 0, 0.7, high), Paint()..color = shade(0.13));
}

/// The picture of the computer in its window.
class WindowPainter extends CustomPainter {
  WindowPainter({required this.picture, required this.fold, required this.screen, required this.k}) : super(repaint: Listenable.merge([picture, fold]));
  final ValueListenable<ui.Image?> picture;
  final ValueListenable<Fold> fold;
  final Size screen;
  final double k;

  static const ground = Color(0xFF1D2A34);

  @override
  void paint(Canvas canvas, Size size) {
    final image = picture.value, f = fold.value, shape = RRect.fromRectAndRadius(Offset.zero & f.window, const Radius.circular(corner));
    canvas
      ..scale(k)
      ..clipRRect(shape)
      ..drawRect(shape.outerRect, Paint()..color = ground);
    if (image != null) paintFold(canvas, image, screen, f);
  }

  @override
  bool shouldRepaint(WindowPainter old) => old.picture != picture || old.fold != fold || old.screen != screen || old.k != k;
}
