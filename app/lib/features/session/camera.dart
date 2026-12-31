import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import '../../core/event.dart';
import '../../core/live.dart';
import '../../core/model.dart';
import '../../design/tokens.dart';
import 'fold.dart';
import 'gaze.dart';
import 'lens.dart';
import 'second_hand.dart';

/// What the phone shows of the computer's screen at this moment. It makes views out of the marks, by the calm rules of [Gaze], and glides from one
/// to the next. One clock moves the view, the ring and the pointer, so that they always belong together.
class Camera extends ChangeNotifier implements ValueListenable<Fold> {
  Camera(this.live) {
    _sub = live.marks.listen((m) {
      _marks.add(m);
      _wake();
    });
    live.picture.addListener(_pictured);
    live.pointer.addListener(_pointed);
  }

  final Live live;
  final gaze = Gaze();
  final hand = SecondHand();
  late final StreamSubscription<Mark?> _sub;
  final _marks = <Mark?>[];

  /// Pixels of the computer's screen, and the window for the whole picture in points of the design.
  Size get screen => gaze.screen;
  Size _whole = Size.zero;

  /// How high the window is now, and whether it shows less than the whole picture.
  final high = ValueNotifier<double>(0);
  final near = ValueNotifier<bool>(false);

  bool _calm = false, _jumps = true, _asks = false, _warms = false;

  /// The user's own hands move the picture. Null while they do not. It counts in the points of the phone, `k` for one of the design.
  Lens? _lens;
  double _k = 1;

  Fold _now = _nothing, _from = _nothing, _to = _nothing;
  static final _nothing = Fold.whole(const Size(16, 9), const Size(16, 9));
  Duration _left = Duration.zero, _takes = Gaze.moves, _last = Duration.zero;
  bool _moves = false, _glides = false, _handMoves = false;

  /// With less motion the old view stays until the new one has come out of it.
  Fold? before;
  double fresh = 1;

  /// How dark everything is but the row of the control, from 0 to 1, and that row in pixels of the computer.
  double shade = 0;
  Rect? row;
  Rect? _rowFrom, _rowTo;
  Duration _rowLeft = Duration.zero;

  /// What Orion waits to do cannot be undone.
  double warm = 0;

  /// The real pointer of the computer is seen for a moment after it has moved, and always under the user's own hands.
  double real = 0;
  Duration _pointer = const Duration(days: -1);
  bool _hasMoved = false;

  int? _frame;
  Timer? _next;
  bool _over = false, _runs = false;

  /// The last press that was felt in the hand.
  double _felt = -9;

  @override
  Fold get value => _now;

  /// What the page knows. It can be told while widgets are built: nobody hears of it before the next frame, but the first one counts at once.
  void place({
    required Size screen,
    required Size whole,
    required Size close,
    required bool runs,
    bool asks = false,
    bool warms = false,
    bool calm = false,
    bool jumps = false,
    Lens? lens,
    double k = 1,
  }) {
    if (screen != gaze.screen) {
      final wide = _now != _nothing && gaze.found == null && _lens == null;
      gaze.screen = screen;
      if (wide) _now = _from = _to = Fold.whole(screen, _now.window);
      _jumps |= !wide;
    }
    final other = whole != _whole || close != gaze.window || lens != _lens || asks != _asks || warms != _warms;
    if (lens != _lens) {
      _lens?.removeListener(_wake);
      lens?.addListener(_wake);
    }
    _whole = whole;
    _asks = asks;
    _warms = warms;
    _calm = calm;
    _lens = lens;
    _k = k;
    _jumps |= jumps;
    gaze
      ..window = close
      ..run(runs)
      ..ask(asks);
    if (_now == _nothing) {
      _now = _from = _to = _goal();
      high.value = _now.window.height;
      _jumps = false;
    }
    if (other || runs != _runs) _wake();
    _runs = runs;
  }

  /// Somebody wants to see everything.
  void away() {
    gaze.away();
    _wake();
  }

  /// A step is over.
  void did() => gaze.did();

  void _pictured() {
    if (gaze.control != null || gaze.found != null) _wake();
  }

  void _pointed() {
    _hasMoved = live.pointer.value != null;
    _wake();
  }

  void _wake() {
    if (!_over) _frame ??= SchedulerBinding.instance.scheduleFrameCallback(_tick);
  }

  /// The view that is wanted now.
  Fold _goal() {
    final screen = gaze.screen, lens = _lens;
    if (screen.isEmpty || _whole.isEmpty) return Fold.whole(const Size(16, 9), _whole.isEmpty ? const Size(16, 9) : _whole);
    if (lens != null) {
      final box = gaze.window * _k, to = lens.place(box, screen.width / screen.height), scale = to.width / screen.width;
      return Fold(window: gaze.window, left: -to.left / scale, right: (box.width - to.left) / scale, top: -to.top / scale);
    }
    if (gaze.found case final found?) return found.fold;
    // A low window shows the middle, or what was touched last.
    final seen = _whole.height / _whole.width * screen.width, most = screen.height - seen;
    return Fold.whole(screen, _whole, top: most < 1 ? 0 : ((gaze.place?.dy ?? screen.height / 2) - seen / 2).clamp(0, most).toDouble());
  }

  void _tick(Duration now) {
    _frame = null;
    _next?.cancel();
    // After a rest the time goes on from here.
    if (!_handMoves) hand.now = now;
    final dt = min(0.1, (now - _last).inMicroseconds / 1e6);
    _last = now;
    hand.calm = _calm;
    final marks = [for (final m in _marks) m == null ? null : _known(m)], was = gaze.found;
    _marks.clear();
    for (final m in marks) {
      if (m != null) gaze.mark(m, now);
    }
    final again = gaze.screen.isEmpty ? null : gaze.advance(now, live.newest), goes = !identical(was?.fold, gaze.found?.fold);
    // First the view goes there, then the pointer.
    for (final m in marks) {
      m == null ? hand.rest() : hand.take(m, live.pointer.value, later: goes ? 0.2 : 0);
    }
    final went = _go(now), dyed = _dye(now, dt);
    _handMoves = hand.advance(now);
    if (hand.pressed > _felt && hand.t >= hand.pressed) {
      _felt = hand.pressed;
      HapticFeedback.lightImpact();
    }
    if (went || dyed) notifyListeners();
    high.value = _now.window.height;
    near.value = _lens == null && gaze.found != null;
    if (_moves || _handMoves || dyed) {
      _wake();
    } else {
      final wait = [?again, if (real > 0 && _lens == null) _pointer + Gaze.stays - now].where((d) => d > Duration.zero);
      if (wait.isNotEmpty) _next = Timer(wait.reduce((a, b) => a < b ? a : b), _wake);
    }
  }

  /// Some computers tell a press only as a point. When it lies on the control that was named before, it is a press on that.
  Mark _known(Mark m) {
    final control = gaze.control, s = gaze.screen;
    if (m.kind != MarkKind.press || m.w > 0 && m.h > 0 || control == null || control.isEmpty) return m;
    if (!control.inflate(2).contains(Offset(m.x * s.width, m.y * s.height))) return m;
    return Mark(m.kind, control.left / s.width, control.top / s.height, w: control.width / s.width, h: control.height / s.height, text: m.text);
  }

  /// One step of the way to the view that is wanted. Returns whether anything has changed.
  bool _go(Duration now) {
    final goal = _goal();
    var other = false;
    if (!goal.same(_to)) {
      final follows = _lens != null && _from == _to, glides = _to.window.width != goal.window.width || !_wide(_to) || !_wide(goal);
      _to = goal;
      live.sight = _wide(goal) && goal.window.height * gaze.screen.width / goal.window.width > gaze.screen.height - 1 ? null : _under(goal);
      other = true;
      if (_jumps || follows) {
        _now = _from = goal;
        _moves = false;
      } else if (_calm) {
        before = _now;
        fresh = 0;
        _now = _from = goal;
        _left = now;
        _moves = true;
      } else {
        _from = _now;
        _left = now;
        _glides = glides;
        _takes = glides ? Gaze.moves : Motion.short;
        _moves = true;
      }
    }
    _jumps = false;
    if (!_moves) return other;
    if (before != null) {
      fresh = ((now - _left).inMicroseconds / Motion.quick.inMicroseconds).clamp(0, 1);
      if (fresh >= 1) before = null;
      return _moves = before != null || other;
    }
    final t = ((now - _left).inMicroseconds / _takes.inMicroseconds).clamp(0.0, 1.0);
    _now = t >= 1 ? _to : Fold.mix(_from, _to, (_glides ? Motion.move : Motion.enter).transform(t));
    if (t >= 1) {
      _from = _to;
      _moves = false;
    }
    return true;
  }

  /// Nothing of its width is cut off or taken out.
  bool _wide(Fold f) => f.seams.isEmpty && f.left == 0 && f.right == gaze.screen.width;

  Offset Function(Offset) _under(Fold f) {
    final screen = gaze.screen;
    return (part) {
      final at = f.under(Offset(part.dx * f.window.width, part.dy * f.window.height));
      return Offset(at.dx / screen.width, at.dy / screen.height);
    };
  }

  /// The light on the picture. It is off while the view goes to another place, so that nobody sees the row change.
  bool _dye(Duration now, double dt) {
    final control = gaze.control, to = gaze.found?.row ?? (control == null || control.isEmpty ? null : control);
    final far = _moves && _glides && (now - _left).inMicroseconds < Gaze.moves.inMicroseconds * 0.6;
    double ease(double from, double aim, double seconds) => (from - aim).abs() < 0.01 ? aim : from + (aim - from) * (1 - exp(-dt / seconds));
    if (to != null && to != _rowTo) {
      if (shade < 0.03) {
        _rowFrom = _rowTo = to;
      } else if (!_calm && !far) {
        _rowFrom = row;
        _rowTo = to;
        _rowLeft = now;
      }
    }
    final k = ((now - _rowLeft).inMicroseconds / 360000).clamp(0.0, 1.0);
    row = Rect.lerp(_rowFrom, _rowTo, Motion.move.transform(k));
    final aim = hand.points && gaze.looks && to != null && to == _rowTo && !far ? 1.0 : 0.0, was = (shade, warm, real);
    shade = ease(shade, aim, 0.06);
    warm = ease(warm, _warms && _asks ? 1 : 0, 0.09);
    if (_hasMoved) _pointer = now;
    _hasMoved = false;
    final seen = _lens != null || now < _pointer + Gaze.stays && !hand.shows;
    real = ease(real, seen ? 1 : 0, seen ? 0.03 : 0.12);
    return shade != aim || k < 1 && shade > 0 || was != (shade, warm, real);
  }

  @override
  void dispose() {
    _over = true;
    if (_frame case final id?) SchedulerBinding.instance.cancelFrameCallbackWithId(id);
    _next?.cancel();
    _sub.cancel();
    _lens?.removeListener(_wake);
    live.picture.removeListener(_pictured);
    live.pointer.removeListener(_pointed);
    hand.dispose();
    high.dispose();
    near.dispose();
    super.dispose();
  }
}
