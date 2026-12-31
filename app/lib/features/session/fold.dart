import 'dart:math';
import 'dart:ui' show Offset, Rect, Size;

/// A strip of the picture that is taken out. It closes from its middle, so both sides slide together and nothing is squeezed.
class Seam {
  const Seam(this.middle, this.width, [this.depth = 1]);
  Seam.between(double from, double to) : this((from + to) / 2, to - from);
  final double middle, width;

  /// How dark its shadow is, from 0 to 1.
  final double depth;
  double get from => middle - width / 2;
  double get to => middle + width / 2;
}

/// What is seen of a computer's screen in the window on the phone: from which pixel to which, and what is taken out in between.
///
/// Places of the computer are pixels of its screen, places of the phone are points from the corner of the window. The picture, the marks, the
/// pointer, the fingers and the small map all go through here, so they always agree.
class Fold {
  Fold({required this.window, required this.left, required this.right, required this.top, this.seams = const []});

  /// The whole width of a screen. A window that is too low for all of it begins at `top`.
  Fold.whole(Size screen, Size window, {double top = 0}) : this(window: window, left: 0, right: screen.width, top: top);

  final Size window;
  final double left, right, top;

  /// From left to right. None of them touches another one.
  final List<Seam> seams;

  /// Points for one pixel.
  late final double scale = window.width / max(1, right - _gone(right) - _start);
  double get bottom => top + window.height / scale;
  late final double _start = left - _gone(left);

  /// How much is taken out before this pixel.
  double _gone(double pixel) {
    var all = 0.0;
    for (final s in seams) {
      if (pixel <= s.from) break;
      all += min(pixel - s.from, s.width);
    }
    return all;
  }

  double x(double pixel) => (pixel - _gone(pixel) - _start) * scale;
  double y(double pixel) => (pixel - top) * scale;

  /// Where a place of the computer is in the window. What was taken out lies on its seam.
  Offset place(Offset pixel) => Offset(x(pixel.dx), y(pixel.dy));
  Rect rect(Rect pixels) => Rect.fromLTRB(x(pixels.left), y(pixels.top), x(pixels.right), y(pixels.bottom));

  /// Which place of the computer is under a finger.
  Offset under(Offset point) {
    var pixel = point.dx / scale + _start;
    for (final s in seams) {
      if (pixel < s.from) break;
      pixel += s.width;
    }
    return Offset(pixel, point.dy / scale + top);
  }

  /// Whether all of it is seen, with some points between it and the edge.
  bool shows(Rect pixels, {double edge = 0}) {
    final r = rect(pixels);
    return r.left >= edge &&
        r.top >= edge &&
        r.right <= window.width - edge &&
        r.bottom <= window.height - edge &&
        seams.every((s) => s.width < 1 || pixels.right <= s.from || pixels.left >= s.to);
  }

  /// The pieces beside each other, each with its first and its last pixel and the seam that it begins with.
  List<({double from, double to, Seam? seam})> get pieces {
    final all = <({double from, double to, Seam? seam})>[];
    var at = left;
    Seam? before;
    for (final s in seams) {
      if (s.width * scale < 0.02 || s.to <= at || s.from >= right) continue;
      if (s.from > at) all.add((from: at, to: s.from, seam: before));
      at = s.to;
      before = s;
    }
    if (right > at) all.add((from: at, to: right, seam: before));
    return all;
  }

  /// Whether nobody could tell the two from each other.
  bool same(Fold o) {
    bool near(double a, double b) => (a - b).abs() < 0.01;
    if (window != o.window || !near(left, o.left) || !near(right, o.right) || !near(top, o.top) || seams.length != o.seams.length) return false;
    for (final (i, s) in seams.indexed) {
      if (!near(s.from, o.seams[i].from) || !near(s.to, o.seams[i].to)) return false;
    }
    return true;
  }

  /// Something between two views. All numbers go from one to the other, and a strip that both have moves instead of closing twice.
  static Fold mix(Fold a, Fold b, double t) {
    if (t <= 0) return a;
    if (t >= 1) return b;
    double part(double from, double to) => from + (to - from) * t;
    final all = <Seam>[], left = [...b.seams];
    for (final s in a.seams) {
      double common(Seam o) => min(s.to, o.to) - max(s.from, o.from);
      final near = left.where((o) => common(o) > 0).toList()..sort((o, u) => common(u).compareTo(common(o)));
      final to = near.isEmpty ? Seam(s.middle, 0, 0) : near.first;
      left.remove(to);
      all.add(Seam(part(s.middle, to.middle), part(s.width, to.width), part(s.depth, to.depth)));
    }
    for (final s in left) {
      all.add(Seam(s.middle, s.width * t, s.depth * t));
    }
    return Fold(window: Size.lerp(a.window, b.window, t)!, left: part(a.left, b.left), right: part(a.right, b.right), top: part(a.top, b.top), seams: _apart(all));
  }

  /// In their order, and those that have run into each other as one.
  static List<Seam> _apart(List<Seam> seams) {
    if (seams.length < 2) return seams;
    seams.sort((a, b) => a.from.compareTo(b.from));
    final out = [seams.first];
    for (final s in seams.skip(1)) {
      final last = out.last;
      if (s.from > last.to) {
        out.add(s);
      } else {
        final from = last.from, to = max(last.to, s.to);
        out.last = Seam((from + to) / 2, to - from, max(last.depth, s.depth));
      }
    }
    return out;
  }
}
