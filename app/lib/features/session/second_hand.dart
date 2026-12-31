import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show Offset, Rect, Size;

import '../../core/event.dart';
import '../../core/model.dart';
import '../../design/tokens.dart';

/// The second pointer, the outline and the typed words between two frames. Places are parts of the other screen.
class SecondHand extends ChangeNotifier {
  Duration now = Duration.zero;
  double get t => now.inMicroseconds / 1e6;
  bool calm = false;

  Rect? _from, _to;
  double _turned = 0, seen = 0, _seenAim = 0;

  Offset? _start, _goal;
  double _left = 0, _takes = 0.4, _later = 0, shown = 0, _shownAim = 0;

  Offset? press;
  double pressed = -9;
  Offset? wheel;
  double wheeled = -9;
  String typed = '', _targetName = '';
  Rect? typedAt;
  double _typedFrom = 0, typedLight = 0, _typedAim = 0;

  /// `later` is how many seconds the pointer stays where it is before it goes there.
  void take(Mark m, Offset? real, {double later = 0}) {
    _later = later;
    final size = Size(m.w, m.h), rect = Offset(m.x, m.y) & size;
    final goal = size.isEmpty ? Offset(m.x, m.y) : rect.center;
    final place = size.isEmpty ? null : rect;
    if (m.kind != MarkKind.type) _typedAim = 0;
    switch (m.kind) {
      case MarkKind.target:
        _targetName = m.text;
        _outline(place);
        _travel(goal, real);
      case MarkKind.move:
        _outline(null);
        _travel(goal, real);
      case MarkKind.press:
        _outline(place);
        _travel(goal, real, hurry: true);
        press = goal;
        pressed = max(t, _left + _takes);
      case MarkKind.scroll:
        _outline(null);
        _travel(goal, real, hurry: true);
        wheel = goal;
        wheeled = max(t, _left + _takes * 0.6);
      case MarkKind.type:
        _outline(place);
        _travel(goal, real, hurry: true);
        // The name of the field is not what is typed into it.
        final text = m.text == _targetName ? '' : m.text;
        final goesOn = typedAt == place && _typedAim == 1 && text.startsWith(typed.substring(0, min(typed.length, text.length)));
        if (!goesOn) _typedFrom = t + 0.05;
        typed = text;
        typedAt = place ?? Rect.fromCenter(center: goal, width: 0, height: 0);
        _typedAim = text.isEmpty ? 0 : 1;
    }
  }

  void rest() {
    _seenAim = 0;
    _shownAim = 0;
    _typedAim = 0;
    _targetName = '';
  }

  void _outline(Rect? place) {
    if (place == null) {
      _seenAim = 0;
      return;
    }
    if (_to == place && _seenAim == 1) return;
    _from = seen > 0.3 && !calm ? outline : place;
    _to = place;
    _turned = t;
    _seenAim = 1;
  }

  void _travel(Offset goal, Offset? real, {bool hurry = false}) {
    final from = shown > 0.05 && _goal != null ? pointer : real ?? const Offset(0.5, 0.55);
    if (_goal == goal && _shownAim == 1) {
      // Already on its way. A press does not wait long for it.
      if (hurry && t < _left + _takes - 0.12) {
        _start = pointer;
        _left = t;
        _takes = 0.12;
      }
    } else {
      _start = calm ? goal : from;
      _goal = goal;
      _left = t + (hurry ? 0 : _later);
      _takes = calm ? 0.01 : (0.26 + (goal - from!).distance * 0.38).clamp(0.26, 0.56) * (hurry ? 0.55 : 1);
    }
    _shownAim = 1;
  }

  /// What is outlined, and the outline on its way to it.
  Rect? get target => _to;
  Rect? get outline => _to == null ? null : Rect.lerp(_from, _to, calm ? 1 : Motion.move.transform(((t - _turned) / 0.36).clamp(0, 1)));

  /// The control is outlined, or about to be. The pointer is there, or about to be.
  bool get points => _seenAim > 0;
  bool get shows => _shownAim > 0;

  /// Where the pointer comes from, where it goes, and how much of the way lies behind it.
  Offset? get start => _start;
  Offset? get goal => _goal;
  double get way => Motion.move.transform(((t - _left) / _takes).clamp(0, 1));

  /// The way is a light curve, as a hand makes it.
  Offset? get pointer {
    final (a, b) = (_start, _goal);
    if (a == null || b == null) return null;
    final k = way, d = b - a;
    final bend = Offset(d.dy, -d.dx) * 0.10;
    return Offset.lerp(a, b, k)! + bend * (4 * k * (1 - k));
  }

  int get typedCount => max(0, ((t - _typedFrom) * max(38, typed.length / 0.9)).floor());

  bool advance(Duration to) {
    final dt = min(0.1, (to - now).inMicroseconds / 1e6);
    now = to;
    double ease(double from, double aim, double seconds) => (from - aim).abs() < 0.004 ? aim : from + (aim - from) * (1 - exp(-dt / seconds));
    seen = ease(seen, _seenAim, _seenAim > 0 ? 0.08 : 0.11);
    shown = ease(shown, _shownAim, _shownAim > 0 ? 0.05 : 0.16);
    typedLight = ease(typedLight, _typedAim, 0.07);
    notifyListeners();
    return seen != _seenAim ||
        shown != _shownAim ||
        typedLight != _typedAim ||
        t < _turned + 0.4 ||
        t < _left + _takes + 0.05 ||
        t < pressed + 0.4 ||
        t < wheeled + 0.7 ||
        typedCount < typed.length;
  }
}
