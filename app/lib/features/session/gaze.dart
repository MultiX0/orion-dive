import 'dart:ui' show Offset, Rect, Size;

import '../../core/core.dart';
import '../../core/event.dart';
import '../../core/model.dart';
import '../../words/direction.dart';
import 'fold.dart';
import 'search.dart';

/// Decides what the phone looks at: the whole picture, or from near at what Orion touches. It moves as little as possible. The time comes from
/// outside, so nothing in here waits for anything.
class Gaze {
  /// How long a movement takes, how long a view stays after it, how long after the last mark the whole picture comes back, and how often the
  /// strips are looked at again.
  static const moves = Duration(milliseconds: 460), rests = Duration(milliseconds: 1200), stays = Duration(milliseconds: 1500), checks = Duration(milliseconds: 250);

  /// Pixels of the computer's screen. Nothing that was known about another one counts any more.
  Size get screen => _screen;
  Size _screen = Size.zero;
  set screen(Size to) {
    if (to == _screen) return;
    _screen = to;
    _found = null;
    _control = null;
    _since = _never;
  }

  /// The window for a close look, in points.
  Size get window => _window;
  Size _window = Size.zero;
  set window(Size to) {
    if (to == _window) return;
    _window = to;
    _fresh = _resized = true;
  }

  /// The close look. Null for the whole picture.
  Found? get found => _found;
  Found? _found;

  /// Orion is at it now. A moment after the last mark he is not.
  bool get looks => _looks;
  bool _looks = false;

  /// What Orion touches, in pixels of the computer.
  Rect? get control => _control;
  Rect? _control;
  bool _fromRight = false;

  static const _never = Duration(days: -1);
  Duration _since = _never, _last = _never, _checked = _never;

  /// The control is another one, or the window is, and no view was looked for yet.
  bool _fresh = false, _resized = false;
  bool _runs = false, _asks = false, _away = false;
  int _n = -1;

  /// A request begins or is over. With it goes everything that belonged to it.
  void run(bool on) {
    if (_runs == on) return;
    _runs = on;
    _asks = _away = false;
    _control = null;
  }

  /// Orion asks something. The place of the step that needs an answer stays in view for as long as nobody has answered.
  void ask(bool on) {
    if (_asks == on) return;
    _asks = on;
    if (on) {
      _away = false;
      _fresh = true;
    }
  }

  /// A step is over, so the next question is not about its place.
  void did() {
    if (!_asks) _done = true;
  }

  bool _done = false;

  /// The user wants to see everything until the request is over.
  void away() => _away = true;

  void mark(Mark m, Duration now) {
    if (screen.isEmpty) return;
    final sized = m.w > 0 && m.h > 0;
    if (m.kind == MarkKind.scroll) {
      // What moves is best seen whole.
      _control = null;
      return;
    }
    // Where somebody writes into something large is not known. He has been there before, or everything is seen.
    if (!sized && (m.kind == MarkKind.type || m.kind == MarkKind.move)) {
      if (_control != null) _last = now;
      return;
    }
    final at = Rect.fromLTWH(m.x * screen.width, m.y * screen.height, m.w * screen.width, m.h * screen.height), old = _control;
    _last = now;
    _done = false;
    _fromRight = hasArabic(m.text);
    if (old != null && (old.topLeft - at.topLeft).distance < 3 && (old.bottomRight - at.bottomRight).distance < 3) return;
    // The press on a control that is known already.
    if (old != null && !sized && old.inflate(2).contains(at.topLeft)) return;
    _control = at;
    _fresh = true;
  }

  /// Takes the view that is right now, and says after which time to ask again. Null when nothing can change by itself.
  Duration? advance(Duration now, Pixels? p) {
    final free = _since + moves + rests, wants = _runs && !_away && _control != null && (_asks ? !_done : now < _last + stays);
    _looks = wants;
    if (!wants) {
      _resized = false;
      if (_found == null) return null;
      // Somebody who asks for it, or a question about something else, does not wait.
      if (!_away && !_asks && now < free) return free - now;
      _take(null, now);
      return null;
    }
    if (p == null) return null;
    final again = _asks ? null : _last + stays - now;
    if (_fresh) {
      final next = lookAt(_control!, p, screen: screen, window: _window, fromRight: _fromRight), old = _found;
      if (next != null && old != null && !_resized && _sees(old.fold, next.fold)) {
        _found = old.at(next.row);
      } else if (!_resized && !_asks && now < free && (old != null || now >= _since + moves)) {
        // On its way back to the whole picture it can turn round at once, everything else has its time.
        return _sooner(free - now, again);
      } else {
        _take(next, now);
      }
      _fresh = _resized = false;
      _n = p.n;
      _checked = now;
      return again;
    }
    if (_found case final old? when old.fold.seams.isNotEmpty && p.n != _n) {
      if (now < _checked + checks) return _sooner(_checked + checks - now, again);
      _checked = now;
      _n = p.n;
      if (!old.still(p, screen)) {
        final next = lookAt(_control!, p, screen: screen, window: _window, fromRight: _fromRight);
        // What is new there must not stay hidden.
        _take(next == null || next.hides ? null : next, now);
      }
    }
    return again;
  }

  static Duration _sooner(Duration a, Duration? b) => b != null && b < a ? b : a;

  void _take(Found? next, Duration now) {
    if (next == null && _found == null) return;
    _found = next;
    _since = now;
  }

  /// Whether the control can be seen well enough without moving. Of a row that is wider than the window that is so, when the same columns
  /// would be shown.
  bool _sees(Fold now, Fold next) {
    if (now.shows(_control!, edge: 6)) return true;
    bool near(double a, double b) => (a - b).abs() < 9 / next.scale;
    final up = now.y(_control!.top), down = now.y(_control!.bottom);
    if (up < 6 || down > now.window.height - 6 || !near(now.left, next.left) || !near(now.right, next.right) || now.seams.length != next.seams.length) return false;
    for (final (i, s) in now.seams.indexed) {
      if (!near(s.from, next.seams[i].from) || !near(s.to, next.seams[i].to)) return false;
    }
    return true;
  }

  /// The middle of what is worth seeing when the window is low.
  Offset? get place => _control?.center;
}
