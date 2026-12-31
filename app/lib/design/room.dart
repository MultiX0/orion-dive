import 'dart:math';

import 'package:flutter/widgets.dart';

/// The four shapes of a screen in docs/DESIGN.md.
enum Shape { deck, upright, side, desk }

Shape shapeOf(Size s) {
  if (s.height > s.width * 1.12) return Shape.upright;
  if (s.height < 430 || s.width > s.height * 1.95 && s.height < 560) return Shape.side;
  if (s.width < 1100 || s.height < 620) return Shape.deck;
  return Shape.desk;
}

/// How much larger than on the smallest screen of its shape everything is drawn.
double scaleOf(Size s, Shape shape) => switch (shape) {
  Shape.deck => min(s.width / 800, s.height / 480).clamp(1.0, 1.6),
  Shape.upright => (s.width / 412).clamp(0.86, 1.5),
  Shape.side => (s.height / 412).clamp(0.86, 1.3),
  Shape.desk => min(s.width / 1440, s.height / 900).clamp(0.86, 1.3),
};

/// The measures of a page: the shape of the screen, its scale and its margins.
class Room {
  const Room(this.shape, this.k, this.side);
  factory Room.of(BuildContext context) {
    final size = MediaQuery.sizeOf(context), shape = shapeOf(size), k = scaleOf(size, shape) * (shape == Shape.desk ? 1.12 : 1);
    return Room(shape, k, switch (shape) {
      Shape.deck => 32 * k,
      Shape.upright => 22 * k,
      Shape.side => 28 * k,
      Shape.desk => (size.width - 980 * k).clamp(88 * k, double.infinity) / 2,
    });
  }
  final Shape shape;
  final double k, side;

  /// Two columns stand beside each other.
  bool get wide => shape != Shape.upright;
}
