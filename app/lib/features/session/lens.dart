import 'dart:math';

import 'package:flutter/widgets.dart';

/// Which part of the other screen is seen, and where. At zoom 1 the whole screen fits into the box.
class Lens extends ChangeNotifier {
  static const most = 6.0;
  double _zoom = 1;

  /// The point of the other screen, in parts, that lies in the middle of the box.
  Offset _middle = const Offset(0.5, 0.5);
  Size _box = Size.zero;
  double _aspect = 16 / 9;

  double get zoom => _zoom;

  static Rect fit(Size box, double aspect) {
    if (box.isEmpty) return Rect.zero;
    final w = min(box.width, box.height * aspect), h = w / aspect;
    return Rect.fromCenter(center: box.center(Offset.zero), width: w, height: h);
  }

  /// Where the whole other screen lies in the box. Larger than the box when it is zoomed.
  Rect place(Size box, double aspect) {
    if (box != _box || aspect != _aspect) {
      _box = box;
      _aspect = aspect;
      _hold();
    }
    final all = fit(box, aspect), size = all.size * _zoom;
    return Rect.fromLTWH(box.width / 2 - _middle.dx * size.width, box.height / 2 - _middle.dy * size.height, size.width, size.height);
  }

  Rect get now => place(_box, _aspect);

  /// From a point in the box to parts of the other screen.
  Offset toScreen(Offset p) {
    final r = now;
    return r.isEmpty ? Offset.zero : Offset(((p.dx - r.left) / r.width).clamp(0, 1), ((p.dy - r.top) / r.height).clamp(0, 1));
  }

  /// Two fingers moved: what was under them at `from` is under them at `to`, `by` times larger.
  void pinch(Offset from, Offset to, double by) {
    final r = now;
    if (r.isEmpty) return;
    final under = Offset((from.dx - r.left) / r.width, (from.dy - r.top) / r.height);
    _zoom = (_zoom * by).clamp(1, most);
    final size = fit(_box, _aspect).size * _zoom;
    _middle = Offset(under.dx + (_box.width / 2 - to.dx) / size.width, under.dy + (_box.height / 2 - to.dy) / size.height);
    _hold();
    notifyListeners();
  }

  /// Moves the box over the picture, in points.
  bool pan(Offset by) {
    final size = fit(_box, _aspect).size * _zoom, before = _middle;
    if (size.isEmpty) return false;
    _middle += Offset(by.dx / size.width, by.dy / size.height);
    _hold();
    if (_middle == before) return false;
    notifyListeners();
    return true;
  }

  void reset() {
    if (_zoom == 1) return;
    _zoom = 1;
    _middle = const Offset(0.5, 0.5);
    notifyListeners();
  }

  /// No empty border where there is still picture to show.
  void _hold() {
    final size = fit(_box, _aspect).size * _zoom;
    if (size.isEmpty) return;
    double keep(double m, double box, double all) => all <= box ? 0.5 : m.clamp(box / 2 / all, 1 - box / 2 / all);
    _middle = Offset(keep(_middle.dx, _box.width, size.width), keep(_middle.dy, _box.height, size.height));
  }
}
