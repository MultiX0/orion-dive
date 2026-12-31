import 'dart:async';
import 'dart:math';
import 'dart:ui' show Size, VoidCallback;

import 'package:flutter/gestures.dart';

import '../../core/command.dart';
import '../session/lens.dart';

enum _Now { nothing, waiting, moving, held, dragging, two, scrolling, zooming, over }

/// Turns fingers, a mouse and a trackpad into what a hand does on the other computer.
///
/// One finger is the pointer. A short touch clicks, a long one clicks with the right button, a long one that then moves drags.
/// Two fingers scroll, and when their distance changes they zoom.
class Touchpad {
  Touchpad({required this.lens, required this.send, this.onPointer, this.onHold, this.wake, double? wheel}) : _notch = wheel ?? 100;
  final Lens lens;
  final void Function(Hand) send;

  /// Where the pointer is now, so that it can be drawn before the other computer answers.
  final void Function(Offset at)? onPointer;
  final VoidCallback? onHold;

  /// Asks for `tick` with every frame.
  final VoidCallback? wake;

  /// Pixels of one step of a mouse wheel.
  final double _notch;

  /// Real pixels of the other screen across its width.
  double remoteWidth = 1920;

  static const holdTime = Duration(milliseconds: 480), _slop = 9.0, _edge = 34.0;

  final _fingers = <int, Offset>{};
  _Now _now = _Now.nothing;
  Timer? _hold;
  Offset _start = Offset.zero, _at = Offset.zero;
  bool _dirty = false, _mouseHere = false;

  // Two fingers
  Offset _middle = Offset.zero, _middleStart = Offset.zero;
  double _spread = 1, _spreadStart = 1, _restX = 0, _restY = 0;

  // A click that follows quickly hits the same pixel, otherwise it is no double click.
  Offset? _lastTap;
  Duration _lastTapTime = Duration.zero;

  int _buttons = 0;

  void _point(Offset p, {bool now = false}) {
    _at = p;
    onPointer?.call(lens.toScreen(p));
    if (now) {
      _dirty = false;
      final s = lens.toScreen(p);
      send(Hand.move(s.dx, s.dy));
    } else {
      _dirty = true;
      wake?.call();
    }
  }

  /// Sends at most one movement per frame, and moves the picture when a zoomed screen is left at its edge.
  /// Returns whether another frame is needed.
  bool tick(double dt, Size box) {
    var again = false;
    final follows = _now == _Now.moving || _now == _Now.dragging || _mouseHere;
    if (follows && lens.zoom > 1) {
      double push(double at, double all) => at < _edge ? -(1 - at / _edge) : (at > all - _edge ? 1 - (all - at) / _edge : 0);
      final by = Offset(push(_at.dx, box.width).clamp(-1, 1), push(_at.dy, box.height).clamp(-1, 1)) * 620 * dt;
      if (by != Offset.zero && lens.pan(by)) {
        _dirty = true;
        again = true;
        onPointer?.call(lens.toScreen(_at));
      }
    }
    if (_dirty) {
      _dirty = false;
      final s = lens.toScreen(_at);
      send(Hand.move(s.dx, s.dy));
    }
    return again;
  }

  void _press(HandButton b, Offset p) {
    final s = lens.toScreen(p);
    _dirty = false;
    onPointer?.call(s);
    send(Hand.down(s.dx, s.dy, b));
  }

  void _release(HandButton b, Offset p) {
    final s = lens.toScreen(p);
    _dirty = false;
    send(Hand.up(s.dx, s.dy, b));
  }

  void down(PointerDownEvent e) {
    if (e.kind == PointerDeviceKind.mouse || e.kind == PointerDeviceKind.trackpad) return _mouse(e.localPosition, e.buttons);
    _fingers[e.pointer] = e.localPosition;
    if (_fingers.length == 1) {
      _now = _Now.waiting;
      _start = _at = e.localPosition;
      _hold?.cancel();
      _hold = Timer(holdTime, () {
        if (_now != _Now.waiting) return;
        _now = _Now.held;
        onHold?.call();
        _point(_start, now: true);
      });
    } else if (_fingers.length == 2) {
      _hold?.cancel();
      if (_now == _Now.dragging) _release(HandButton.left, _at);
      _now = _Now.two;
      _measure();
      _middleStart = _middle;
      _spreadStart = _spread;
      _restX = _restY = 0;
    } else {
      _now = _Now.over;
    }
  }

  void _measure() {
    final all = _fingers.values.toList();
    _middle = (all[0] + all[1]) / 2;
    _spread = max(1, (all[0] - all[1]).distance);
  }

  void move(PointerMoveEvent e) {
    if (e.kind == PointerDeviceKind.mouse || e.kind == PointerDeviceKind.trackpad) return _mouse(e.localPosition, e.buttons);
    if (!_fingers.containsKey(e.pointer)) return;
    _fingers[e.pointer] = e.localPosition;
    switch (_now) {
      case _Now.waiting:
        if ((e.localPosition - _start).distance < _slop) return;
        _hold?.cancel();
        _now = _Now.moving;
        _point(e.localPosition);
      case _Now.held:
        if ((e.localPosition - _start).distance < _slop) return;
        _now = _Now.dragging;
        _press(HandButton.left, _start);
        _point(e.localPosition);
      case _Now.moving || _Now.dragging:
        _point(e.localPosition);
      case _Now.two || _Now.scrolling || _Now.zooming:
        _two();
      case _Now.nothing || _Now.over:
    }
  }

  void _two() {
    if (_fingers.length < 2) return;
    final (oldMiddle, oldSpread) = (_middle, _spread);
    _measure();
    if (_now == _Now.two) {
      final spread = (_spread - _spreadStart).abs(), moved = (_middle - _middleStart).distance;
      if (spread < 12 && moved < 10) return;
      _now = spread > moved * 0.8 ? _Now.zooming : _Now.scrolling;
      if (_now == _Now.zooming) return lens.pinch(_middleStart, _middle, _spread / _spreadStart);
      return _wheel(_middle - _middleStart, _middleStart, _step);
    }
    if (_now == _Now.zooming) {
      lens.pinch(oldMiddle, _middle, _spread / oldSpread);
    } else {
      _wheel(_middle - oldMiddle, _middleStart, _step);
    }
  }

  /// The way of two fingers that is one step of a wheel. A step moves a page by about 100 pixels, so the page keeps up with the fingers.
  double get _step => (100 * lens.now.width / remoteWidth).clamp(9, 44);

  /// The page follows the fingers: when they go up, it scrolls down.
  void _wheel(Offset by, Offset at, double step) {
    _restX -= by.dx / step;
    _restY -= by.dy / step;
    final (x, y) = (_restX.truncate(), _restY.truncate());
    if (x == 0 && y == 0) return;
    _restX -= x;
    _restY -= y;
    final s = lens.toScreen(at);
    send(Hand.scroll(s.dx, s.dy, x, y));
  }

  void up(PointerUpEvent e) {
    if (e.kind == PointerDeviceKind.mouse || e.kind == PointerDeviceKind.trackpad) return _mouse(e.localPosition, 0);
    if (_fingers.remove(e.pointer) == null) return;
    _hold?.cancel();
    switch (_now) {
      case _Now.waiting:
        final again = _lastTap != null && e.timeStamp - _lastTapTime < const Duration(milliseconds: 380) && (_lastTap! - _start).distance < 26;
        final p = again ? _lastTap! : _start;
        _lastTap = again ? null : p;
        _lastTapTime = e.timeStamp;
        _press(HandButton.left, p);
        _release(HandButton.left, p);
      case _Now.held:
        _press(HandButton.right, _start);
        _release(HandButton.right, _start);
      case _Now.dragging:
        _point(e.localPosition, now: true);
        _release(HandButton.left, e.localPosition);
      case _Now.moving:
        _point(e.localPosition, now: true);
      default:
    }
    _now = _fingers.isEmpty ? _Now.nothing : _Now.over;
  }

  void cancel(PointerCancelEvent e) {
    _fingers.remove(e.pointer);
    _hold?.cancel();
    if (_now == _Now.dragging) _release(HandButton.left, _at);
    _now = _fingers.isEmpty ? _Now.nothing : _Now.over;
  }

  static const _mouseButtons = [(kPrimaryMouseButton, HandButton.left), (kSecondaryMouseButton, HandButton.right), (kMiddleMouseButton, HandButton.middle)];

  void _mouse(Offset p, int buttons) {
    _mouseHere = true;
    final changed = buttons ^ _buttons;
    if (changed == 0) return _point(p);
    _at = p;
    for (final (bit, button) in _mouseButtons) {
      if (changed & bit != 0) buttons & bit != 0 ? _press(button, p) : _release(button, p);
    }
    _buttons = buttons;
  }

  void hover(PointerHoverEvent e) {
    if (e.kind != PointerDeviceKind.touch) _mouse(e.localPosition, 0);
  }

  /// The mouse has left the picture. A button that is still down there would stay down.
  void exit() {
    if (_buttons != 0) _mouse(_at, 0);
    _mouseHere = false;
  }

  void wheel(PointerScrollEvent e, {bool zoom = false}) {
    if (zoom) return lens.pinch(e.localPosition, e.localPosition, exp(-e.scrollDelta.dy / 400));
    _wheel(-e.scrollDelta, e.localPosition, _notch);
  }

  // A trackpad of this computer

  double _scale = 1;
  void panStart(PointerPanZoomStartEvent e) {
    _scale = 1;
    _restX = _restY = 0;
  }

  void pan(PointerPanZoomUpdateEvent e) {
    if ((e.scale - _scale).abs() > 0.004) {
      lens.pinch(e.localPosition, e.localPosition, e.scale / _scale);
      _scale = e.scale;
    }
    if (e.localPanDelta != Offset.zero) _wheel(e.localPanDelta, e.localPosition, _step);
  }

  /// Lets go of everything, before the hands leave the other computer.
  void letGo() {
    _hold?.cancel();
    if (_now == _Now.dragging) _release(HandButton.left, _at);
    if (_buttons != 0) _mouse(_at, 0);
    _fingers.clear();
    _mouseHere = false;
    _now = _Now.nothing;
  }
}
