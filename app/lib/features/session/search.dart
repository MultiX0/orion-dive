import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' show Rect, Size;

import '../../core/core.dart';
import 'fold.dart';

/// A close look at one control: the view, and the row that it stands in, which stays bright.
class Found {
  Found(this.fold, this.row, this._taken, {this.hides = false});
  final Fold fold;

  /// In pixels of the computer.
  final Rect row;
  final Uint8List _taken;

  /// Not everything had room: there are words in the strips.
  final bool hides;

  /// The same view for another control that can be seen in it as well.
  Found at(Rect row) => Found(fold, row, _taken, hides: hides);

  /// Whether what was taken out is still what it was. Something new must not be hidden in there.
  bool still(Pixels p, Size screen) {
    final now = _Search(p, screen, fold.window).sample(fold);
    if (now.length != _taken.length) return false;
    var other = 0;
    for (var i = 0; i < now.length; i++) {
      final d = (now[i] - _taken[i]).abs();
      if (d > 24 || d > 9 && ++other > 1) return false;
    }
    return true;
  }
}

/// Goes close to a control, and folds away what is empty between it and the beginning of its row.
///
/// `control` is in pixels of the screen, and without a size for a place where nothing is known. `fromRight` when the language of its window is
/// written from there. Null when the control is so large that nothing is gained by going closer.
Found? lookAt(Rect control, Pixels p, {required Size screen, required Size window, bool fromRight = false}) => _Search(p, screen, window).look(control, fromRight);

enum _Here { nothing, line, other }

typedef _Span = (int, int);

/// What is there, and what is empty between it. All numbers are pixels of the picture, which can be smaller than the screen.
class _Search {
  _Search(Pixels p, this._screen, this.window)
    : w = p.w,
      h = p.h,
      _all = p.rgba.offsetInBytes % 4 == 0
          ? Uint32List.view(p.rgba.buffer, p.rgba.offsetInBytes, p.w * p.h)
          : Uint32List.view(Uint8List.fromList(p.rgba).buffer, 0, p.w * p.h),
      _by = Size(p.w / _screen.width, p.h / _screen.height),
      u = p.w / _screen.width * max(1, _screen.shortestSide / 1240);

  final int w, h;
  final Uint32List _all;
  final Size _screen, _by, window;

  /// One pixel of a screen on which the letters of a window are 15 high. A screen with more pixels has larger letters.
  double u;

  /// The same for the letters that stand around the control. Where they are larger the view may be wider.
  double _large = 1;

  /// So many points are wanted for it, which makes these letters 13 points high, and so many at least and at most.
  static const _wanted = 0.845, _least = 0.76, _most = 0.93;

  /// What stays at the edge of the view and at a seam, and what is worth a fold at all.
  static const _edge = 20.0, _margin = 14.0, _empty = 28.0;

  double get _room => window.width / _wanted * u;
  double get _widest => window.width / _least * _large;
  double get _high => window.height / window.width;

  int _light(int x, int y) {
    final v = _all[y * w + x];
    return ((v & 0xFF) * 2 + (v >> 8 & 0xFF) * 5 + (v >> 16 & 0xFF)) >> 3;
  }

  /// How much a pixel differs from the one to its left, in the colour that differs most.
  static int _step(int a, int b) {
    if ((a ^ b) & 0x00F8F8F8 == 0) return 0;
    var d = ((a & 0xFF) - (b & 0xFF)).abs();
    final g = ((a >> 8 & 0xFF) - (b >> 8 & 0xFF)).abs(), c = ((a >> 16 & 0xFF) - (b >> 16 & 0xFF)).abs();
    if (g > d) d = g;
    return c > d ? c : d;
  }

  Rect _toPicture(Rect r) => Rect.fromLTRB(r.left * _by.width, r.top * _by.height, r.right * _by.width, r.bottom * _by.height);
  Rect _toScreen(Rect r) => Rect.fromLTRB(r.left / _by.width, r.top / _by.height, r.right / _by.width, r.bottom / _by.height);

  // What the control stands in

  /// Where an edge runs upright through all of these rows, going outwards: the end of a card, a panel or a window. Of three groups of rows one is
  /// enough, because a control can stand in the corner of its window.
  int _end(int from, int step, List<_Span> rows) {
    for (var x = from; x > 1 && x < w - 2; x += step) {
      for (final (top, bottom) in rows) {
        final skip = max(1, (bottom - top) ~/ 22);
        var up = 0, down = 0, sum = 0, n = 0, wrong = 0;
        for (var y = top; y < bottom; y += skip) {
          final d = _light(x + 1, y) - _light(x - 1, y);
          sum += d;
          n++;
          if (d >= 2) {
            up++;
          } else if (d <= -2) {
            down++;
          } else if (++wrong > 4) {
            break;
          }
        }
        if (n > 5 && sum.abs() >= 3 * n && max(up, down) >= 0.86 * n) return x;
      }
    }
    return step < 0 ? 0 : w;
  }

  /// The widest empty place beside the control, so near that it belongs to the same row.
  _Span? _beside(Rect c, int from, int to) {
    final top = max(0, c.top.floor() - 1), bottom = min(h, c.bottom.ceil() + 1), enough = (56 * u).ceil();
    bool plain(int x) {
      var other = 0;
      for (var y = top; y < bottom; y++) {
        final d = _step(_all[y * w + x - 1], _all[y * w + x]);
        if (d > 28 || d > 9 && ++other > 1) return false;
      }
      return true;
    }

    _Span? best;
    for (final step in const [-1, 1]) {
      final start = step < 0 ? c.left.floor() - (3 * u).ceil() : c.right.ceil() + (3 * u).ceil();
      var first = start, n = 0;
      for (var x = start; x > from + 2 && x < to - 2 && (x - start).abs() < 220 * u && n < enough; x += step) {
        if (!plain(x)) {
          n = 0;
          continue;
        }
        if (n++ == 0) first = x;
        if (n >= 10 * u && (best == null || n > best.$2 - best.$1 + 1)) best = (min(first, x), max(first, x));
      }
    }
    return best;
  }

  /// What is in these columns at this height: nothing, a line that runs through all of them, or something else.
  _Here _across(_Span at, int y) {
    var up = 0, down = 0, sum = 0, n = 0, much = 0;
    final skip = max(1, (at.$2 - at.$1) ~/ 32);
    for (var x = at.$1; x <= at.$2; x += skip) {
      final d = _light(x, min(h - 1, y + 1)) - _light(x, max(0, y - 1));
      sum += d;
      n++;
      if (d >= 2) up++;
      if (d <= -2) down++;
      if (d.abs() > 14) much++;
    }
    if (max(up, down) >= 0.86 * n && sum.abs() >= 2.4 * n) return _Here.line;
    return much > 1 ? _Here.other : _Here.nothing;
  }

  /// The lines above and below the control, when it stands in a row that has some.
  _Span? _lines(Rect c, _Span beside) {
    int? line(int from, int step) {
      for (var y = from; y > 1 && y < h - 2 && (y - from).abs() < 80 * u; y += step) {
        final what = _across(beside, y);
        if (what != _Here.nothing) return what == _Here.line ? y : null;
      }
      return null;
    }

    final top = line(c.top.floor(), -1), bottom = line(c.bottom.ceil(), 1);
    return top == null || bottom == null || bottom - top > 110 * u || bottom - top < 30 * u ? null : (top, bottom);
  }

  /// Whether the line is as long as the row, and not only the edge of something that happens to be there.
  bool _long(int y, int from, int to) {
    final cut = (12 * u).ceil(), a = from + cut, b = to - cut;
    var there = 0, n = 0;
    for (var x = a; x < b; x += max(1, (b - a) ~/ 60)) {
      n++;
      final above = _light(x, max(0, y - 2)), here = _light(x, y), below = _light(x, min(h - 1, y + 2));
      if ((below - above).abs() >= 2 || (here * 2 - below - above).abs() >= 4) there++;
    }
    return there >= 0.75 * n;
  }

  /// How large the letters are around the control, as a part of those that are 15 pixels high. Null when there are none.
  double? _letters(Rect c) {
    final half = max(c.height / 2 + 6 * u, 14 * u), top = max(0, (c.center.dy - half).floor()), bottom = min(h, (c.center.dy + half).ceil());
    // The widest word of the row, or the control itself.
    var a = 0, b = 0, first = -1, last = -1;
    void word() {
      if (first >= 0 && last - first > b - a) {
        a = first;
        b = last;
      }
    }

    for (var x = max(1, _from + (3 * u).ceil()); x < _to - 3 * u; x++) {
      var ink = false;
      for (var y = top; y < bottom && !ink; y += 2) {
        ink = _step(_all[y * w + x - 1], _all[y * w + x]) > 40;
      }
      if (!ink) continue;
      if (first < 0 || x - last > 11 * u) {
        word();
        first = x;
      }
      last = x;
    }
    word();
    if (b - a < 12 * u) return null;
    b = min(b, a + (240 * u).ceil());

    // Rows with ink that follow each other are one line of text.
    final lines = <int>[], from = max(0, (c.center.dy - 130 * u).floor()), to = min(h, (c.center.dy + 130 * u).ceil()), one = w / _screen.width;
    var n = 0;
    for (var y = from; y < to; y++) {
      var ink = 0;
      for (var x = a + 1; x <= b && ink < 2; x++) {
        if (_step(_all[y * w + x - 1], _all[y * w + x]) > 40) ink++;
      }
      if (ink >= 2) {
        n++;
      } else {
        if (n > 6 * one && n < 60 * one) lines.add(n);
        n = 0;
      }
    }
    if (lines.length < 2) return null;
    lines.sort();
    return lines[(lines.length - 1) ~/ 2] / one / 12.5;
  }

  /// How far the ground goes on which the control stands, above or below it: the end of a window or of a bar.
  int _ground(Rect c, _Span beside, int step, double most) {
    final from = c.center.dy.floor().clamp(0, h - 1), skip = max(1, (beside.$2 - beside.$1) ~/ 24);
    final own = [for (var x = beside.$1; x <= beside.$2; x += skip) _light(x, from)]..sort();
    final level = own[own.length ~/ 2];
    var other = 0;
    for (var y = from; y >= 0 && y < h && (y - from).abs() < most; y += step) {
      var n = 0;
      for (var x = beside.$1; x <= beside.$2; x += skip) {
        if ((_light(x, y) - level).abs() > 26) n++;
      }
      other = n > own.length * 0.7 ? other + 1 : 0;
      if (other > 4 * u) return y - step * (other - 1);
    }
    return step < 0 ? 0 : h;
  }

  // What stands in the columns

  static const _bands = 62;
  late Int64List _strong, _weak;
  late Uint16List _ink;
  int _bandsTop = 0, _bandHigh = 1, _bandsFrom = 0, _skip = 1;

  /// Looks once at the pixels between these columns and rows, and remembers for every column in which bands of rows something stands, and for
  /// every row how much of it.
  void _read(int from, int to, int top, int bottom) {
    _bandsTop = top;
    _bandsFrom = from;
    _bandHigh = max(1, ((bottom - top) / _bands).ceil());
    _strong = Int64List(to - from);
    _weak = Int64List(to - from);
    // Letters are higher than this.
    final skip = _skip = max(1, (_large * 2.5).round()), all = _all, strong = _strong, weak = _weak;
    _ink = Uint16List((bottom - top) ~/ skip + 1);
    for (var y = top; y < bottom; y += skip) {
      final bit = 1 << (y - top) ~/ _bandHigh, line = y * w;
      var a = all[line + max(0, from - 1)], ink = 0;
      for (var x = from; x < to; x++) {
        final b = all[line + x];
        if ((a ^ b) & 0x00F8F8F8 != 0) {
          final d = _step(a, b);
          if (d > 28) {
            strong[x - from] |= bit;
            ink++;
          } else if (d > 9) {
            weak[x - from] |= bit;
          }
        }
        a = b;
      }
      _ink[(y - top) ~/ skip] = ink;
    }
  }

  /// The bands between two rows, one bit for each.
  int _rowsOf(double top, double tall) {
    final a = ((top - _bandsTop) / _bandHigh).floor().clamp(0, _bands - 1), b = ((top + tall - 1 - _bandsTop) / _bandHigh).floor().clamp(a, _bands - 1);
    return ((1 << (b - a + 1)) - 1) << a;
  }

  /// A compressed picture is never quite still, so a few weak steps in a column are nothing.
  bool _isEmpty(int x, int rows) {
    final i = x - _bandsFrom;
    if (_strong[i] & rows != 0) return false;
    var weak = _weak[i] & rows, n = 0;
    while (weak != 0) {
      if (++n > 3) return false;
      weak &= weak - 1;
    }
    return true;
  }

  /// Whether something would be cut in two if the view began here.
  bool _cuts(double y) {
    final i = (y - _bandsTop) ~/ _skip;
    return [i - 1, i, i + 1].any((j) => j >= 0 && j < _ink.length && _ink[j] > 3);
  }

  // The view

  late Rect _c;
  late int _from, _to, _left, _right, _roof, _floor;
  late bool _wide, _fromRight;

  Found? look(Rect control, bool fromRight) {
    if (window.isEmpty || control.width * control.height * 2 > w / _by.width * h / _by.height) return null;
    var c = _toPicture(control);
    if (c.width < 4 || c.height < 4) c = Rect.fromCenter(center: c.center, width: 24 * u, height: 18 * u);
    c = Rect.fromLTRB(c.left.clamp(0, w - 2), c.top.clamp(0, h - 2), c.right.clamp(1, w - 1), c.bottom.clamp(1, h - 1));
    if (c.width < 1 || c.height < 1) return null;
    _c = c;
    _fromRight = fromRight;

    _Span rows(double a, double b) => (max(0, a.floor()), min(h, b.ceil()));
    final middle = c.center.dy, half = max(26 * u, c.height / 2 + 5 * u);
    final around = [rows(middle - half, middle + half), rows(middle, middle + 2 * half), rows(middle - 2 * half, middle)];
    final near = (4 * u).ceil(), left = min(w - 3, c.left.floor() + near), right = max(2, c.right.ceil() - near);
    _from = _end(left, -1, around);
    _to = _end(right, 1, around);
    final one = w / _screen.width, letters = ((_letters(c) ?? u / one) * one).clamp(one, 2.2 * u);
    // Nobody knows how large the letters of a screen with many pixels are, until they are seen.
    u = min(u, letters);
    _large = max(u, letters);
    // A control that is wider than the view can still be a row with something at both ends.
    _wide = c.width > _room - 2 * _edge * u;
    final beside = _beside(c, _from, _to), reach = _widest * _high;
    _roof = beside == null ? 0 : _ground(c, beside, -1, reach);
    _floor = beside == null ? h : _ground(c, beside, 1, reach);

    var lines = beside == null || _wide ? null : _lines(c, beside);
    if (lines != null) {
      final cut = min((10 * u).ceil(), (lines.$2 - lines.$1) ~/ 4), inside = [(lines.$1 + cut, lines.$2 - cut)];
      final a = _end(left, -1, inside), b = _end(right, 1, inside);
      if (_long(lines.$1, a, b) && _long(lines.$2, a, b)) {
        _from = a;
        _to = b;
      } else {
        lines = null;
      }
    }
    if (_wide) {
      _from = c.left.floor();
      _to = c.right.ceil();
    }
    if (_to - _from < 8) return null;

    // The window around it, which can be wider than its row.
    final long = [rows(max(_roof + 10 * u, middle - 200 * u), min(_floor - 10 * u, middle + 200 * u))];
    _left = _end(_from + near, -1, long);
    _right = _end(_to - near, 1, long);

    final row = lines == null ? null : Rect.fromLTRB(_from.toDouble(), lines.$1.toDouble(), _to.toDouble(), lines.$2.toDouble()), lit = row ?? c.inflate(9 * u);
    _read(_from, _to, max(0, (lit.bottom - reach).floor()), min(h, (lit.top + reach).ceil()));
    var plan = _rows(lit, _room * _high);
    // Its scale has come out a little different, and with it the number of rows.
    if ((plan.wide - _room).abs() > 2 * u) plan = _rows(lit, plan.wide * _high);
    final fold = _place(plan);
    return Found(fold, _toScreen(row ?? _bright(plan)), sample(fold), hides: plan.hides);
  }

  /// Without lines the row is as high as what stands in it, up to the empty rows above and below. From its first word to its last one.
  Rect _bright(_Plan plan) {
    final c = _c, own = c.inflate(9 * u);
    if (_wide) return c.inflate(2 * u);
    int? free(int from, int step) {
      var n = 0;
      for (var y = from; y > 0 && y < h && (y - from).abs() < 34 * u; y += step) {
        var ink = 0;
        for (var x = _from + 3; x < _to - 3 && ink < 3; x++) {
          if (_step(_all[y * w + x - 1], _all[y * w + x]) > 20) ink++;
        }
        n = ink < 3 ? n + 1 : 0;
        if (n > 4 * u) return y;
      }
      return null;
    }

    final top = free(c.top.floor() - 1, -1), bottom = free(c.bottom.ceil() + 1, 1);
    if (top == null || bottom == null || bottom - top > 70 * u) return own;
    var first = c.left.floor(), last = c.right.ceil();
    bool stands(int x) {
      for (var y = top; y < bottom; y++) {
        if (_step(_all[y * w + x - 1], _all[y * w + x]) > 20) return true;
      }
      return false;
    }

    for (var x = _from + (4 * u).ceil(); x < first; x++) {
      if (stands(x)) first = x;
    }
    for (var x = _to - (4 * u).ceil(); x > last; x--) {
      if (stands(x)) last = x;
    }
    return Rect.fromLTRB(first - 11 * u, min(top.toDouble(), own.top), last + 11 * u, max(bottom.toDouble(), own.bottom));
  }

  /// The rows are chosen so that as little as possible has to be taken out.
  _Plan _rows(Rect lit, double tall) {
    final most = max(0.0, h - tall), space = 8 * u;
    final first = (lit.bottom + 6 * u - tall).clamp(0.0, most), last = max(first, (lit.top - 6 * u).clamp(0.0, most));
    final small = _floor - _roof < 100 * u, fits = !small && _floor - _roof + 2 * space <= tall;
    var usual = fits ? (_roof + _floor - tall) / 2 : _c.center.dy - 0.28 * tall;
    if (!small && !fits) usual = usual.clamp(_roof - space, max(_roof - space, _floor + space - tall));
    usual = usual.clamp(first, last);
    // Many of these beginnings see the same bands of rows, and what stands in the columns is the same for all of them.
    final known = <int, _Plan>{};
    _Plan? best;
    var least = double.infinity;
    for (var i = -1; i < 120; i++) {
      final top = i < 0 ? usual : first + i * 8 * u;
      if (top > last) break;
      final rows = _rowsOf(top, tall), p = known[rows] ??= _plan(rows);
      final cost = p.cost + (top - usual).abs() / u * 0.25 + (_cuts(top) ? 16 : 0);
      if (cost < least) (best, least) = (p.at(top), cost);
    }
    return best!;
  }

  _Plan _plan(int rows) {
    final own = 4 * u, line = (3 * u).ceil(), groups = <_Span>[];
    var empty = 0;
    for (var x = _from + line; x < _to - line; x++) {
      if (_isEmpty(x, rows) && (_wide || x < _c.left - own || x > _c.right + own)) {
        empty++;
      } else {
        groups.isEmpty || empty >= _empty * u ? groups.add((x, x)) : groups.last = (groups.last.$1, x);
        empty = 0;
      }
    }
    if (groups.isEmpty) groups.add((_c.left.floor(), min(_c.right, _c.left + _room / 2).ceil()));
    // What is empty before the first and after the last word is not worth its room.
    final (first, last) = (groups.first.$1, groups.last.$2);
    final begin = first - _from <= 48 * u ? _from - _edge * u : first - 24 * u, end = _to - last <= 48 * u ? _to + _edge * u : last + 24 * u;
    final all = end - begin;
    if (all <= _widest) {
      final view = max(_room, all), before = begin - (_from - _edge * u), after = _to + _edge * u - end;
      var rest = view - all;
      final more = min(rest, after), less = min(rest - more, before);
      rest -= more + less;
      return _Plan(_inside(begin - less - rest / 2, view), view, const [], (view - _room) / u * 0.6);
    }
    return _folded(groups, begin, end) ?? _closer(begin, end);
  }

  /// Not beyond the window, as far as it is wide enough.
  double _inside(double left, double wide) {
    final a = _left - _edge * u, b = _right + _edge * u - wide;
    return b < a ? (a + b) / 2 : left.clamp(a, b);
  }

  /// Everything of the row when there is room for it, else the control and the beginning of the row, and in a list what else fits.
  _Plan? _folded(List<_Span> groups, double begin, double end) {
    if (groups.length < 2) return null;
    final m = _margin * u, last = groups.length - 1, own = _wide ? -1 : groups.indexWhere((g) => g.$1 <= _c.right && g.$2 >= _c.left);
    double before(int i) => i == 0 ? groups[0].$1 - begin : m;
    double after(int i) => i == last ? end - groups[last].$2 : m;
    double needs(List<int> kept) {
      var n = before(kept.first) + after(kept.last);
      for (final (i, g) in kept.indexed) {
        n += groups[g].$2 - groups[g].$1;
        if (i > 0) n += kept[i - 1] == g - 1 ? min(groups[g].$1 - groups[g - 1].$2, 2 * m) : 2 * m;
      }
      return n;
    }

    final all = [for (var i = 0; i <= last; i++) i], far = _fromRight ? last : 0, most = _widest;
    var kept = all;
    if (needs(all) > most) {
      kept = [];
      for (final g in _wide ? [far, last - far, ..._fromRight ? all.reversed : all] : [own, far]) {
        if (kept.contains(g)) continue;
        final more = [...kept, g]..sort();
        if (needs(more) <= most) kept = more;
      }
      if (kept.length < 2 || !kept.contains(far)) return null;
    }

    final out = <(double, double)>[];
    for (var i = 1; i < kept.length; i++) {
      final a = groups[kept[i - 1]].$2, b = groups[kept[i]].$1, side = min(m, (b - a) / 2);
      out.add((a + side, b - side));
    }
    final whole = kept.length == groups.length, need = needs(kept), left = groups[kept.first].$1 - before(kept.first), right = groups[kept.last].$2 + after(kept.last);
    final view = max(window.width / _most * u, whole ? max(need, min(_room, end - begin)) : need);
    // What is left of the room goes back to the strips, the smallest first: a small one is only a disturbance. With words in them only as much as
    // the screen has not got at its sides.
    var rest = view - need, back = whole ? rest : rest - max(0, w - (right - left));
    for (final i in [for (var i = 0; i < out.length; i++) i]..sort((a, b) => (out[a].$2 - out[a].$1).compareTo(out[b].$2 - out[b].$1))) {
      if (back <= 0) break;
      final (a, b) = out[i];
      final part = min(back, b - a);
      out[i] = (a + part / 2, b - part / 2);
      back -= part;
      rest -= part;
    }
    out.removeWhere((s) => s.$2 - s.$1 < 1);
    final cost = out.length * 40 + (groups.length - kept.length) * 50 + (view - _room).abs() / u * 0.6;
    return _Plan(left - rest / 2, view, out, cost, hides: !whole);
  }

  /// Only closer, without a fold: with the beginning of the row when it can be seen together with the control.
  _Plan _closer(double begin, double end) {
    final m = _margin * u;
    double left;
    if (_wide) {
      left = _fromRight ? _c.right + _edge * u - _room : _c.left - _edge * u;
    } else if (!_fromRight && _c.right + m - begin <= _room) {
      left = begin;
    } else if (_fromRight && end - _c.left + m <= _room) {
      left = end - _room;
    } else {
      left = (_c.center.dx - _room * (_fromRight ? 0.4 : 0.6)).clamp(begin, max(begin, end - _room));
    }
    return _Plan(_inside(left, _room), _room, const [], 200);
  }

  Fold _place(_Plan p) {
    // Never beyond the screen.
    final left = p.left.clamp(0.0, max(0.0, w - p.span)), scale = window.width / p.wide * _by.width;
    return Fold(
      window: window,
      left: left / _by.width,
      right: (left + p.span) / _by.width,
      top: (p.top / _by.height).clamp(0, max(0, h / _by.height - window.height / scale)),
      seams: [for (final (a, b) in p.out) Seam.between(a / _by.width, b / _by.width)],
    );
  }

  /// How light it is in the strips that are taken out, in fields of about one letter.
  Uint8List sample(Fold f) {
    final out = BytesBuilder(copy: false), field = 14 * u, top = max(0.0, f.top * _by.height), bottom = min(h.toDouble(), f.bottom * _by.height);
    for (final s in f.seams) {
      final from = max(0.0, s.from * _by.width), to = min(w.toDouble(), s.to * _by.width);
      for (var y = top; y + field <= bottom; y += field) {
        for (var x = from; x + field <= to; x += field) {
          var sum = 0;
          for (var j = 0; j < 4; j++) {
            for (var i = 0; i < 4; i++) {
              sum += _light((x + field * (i + 0.5) / 4).floor(), (y + field * (j + 0.5) / 4).floor());
            }
          }
          out.addByte(sum >> 4);
        }
      }
    }
    return out.takeBytes();
  }
}

/// A view that would be possible: its first column, how many of them are seen, what is taken out, how little one would like it, and its first row.
class _Plan {
  const _Plan(this.left, this.wide, this.out, this.cost, {this.hides = false, this.top = 0});
  final double left, wide, cost, top;
  final List<(double, double)> out;
  final bool hides;

  /// With what is taken out.
  double get span => out.fold(wide, (n, s) => n + s.$2 - s.$1);
  _Plan at(double row) => _Plan(left, wide, out, cost, hides: hides, top: row);
}
