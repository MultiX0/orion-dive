import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/features/session/fold.dart';
import 'package:orion_dive/features/session/search.dart';

import 'helpers/drawn.dart';

const _window = Size(388, 340), _full = Size(1920, 1080);

/// The control in the first card: "On" and a switch at the far end of a wide row.
const _switch = Rect.fromLTWH(1547, 238, 44, 22), _label = Rect.fromLTRB(738, 228, 958, 261), _value = Rect.fromLTRB(1514, 242, 1534, 254);

/// A window with five cards. The beginning of each row is far away from what can be pressed in it.
Drawn _settings({int left = 0, int w = 1920, int h = 1080, int top = 0}) {
  final d = Drawn(w, h);
  int x(num v) => v.toInt() - left;
  int y(num v) => v.toInt() - top;
  d.box(x(330), y(86), 1330, 880, 0xF3F3F3);
  for (var i = 0; i < 9; i++) {
    d.words(x(366), y(200 + i * 44), 90 + i * 13 % 70);
  }
  d.words(x(671), y(152), 240, size: 28);
  for (var i = 0; i < 5; i++) {
    final row = 211 + i * 82;
    d
      ..card(x(670), y(row), 947, 76, 0xFBFBFB, 0xE3E3E3)
      ..box(x(696), y(row + 28), 14, 18, 0x0F6CBD)
      ..words(x(738), y(row + 18), 80 + i * 8)
      ..words(x(738), y(row + 39), [220, 180, 110, 214, 190][i], size: 13, color: 0x616161);
    if (i > 0) d.words(x(1518), y(row + 32), 72);
  }
  d
    ..words(x(1514), y(243), 20)
    ..box(x(1547), y(238), 44, 22, 0x0F6CBD)
    ..box(x(1573), y(242), 14, 14, 0xFFFFFF);
  return d;
}

/// The same from the right: the words begin there and the switches are at the left end.
Drawn _mirrored(Drawn d) {
  final out = Drawn(d.w, d.h);
  for (var y = 0; y < d.h; y++) {
    for (var x = 0; x < d.w; x++) {
      for (var c = 0; c < 3; c++) {
        out.rgba[(y * d.w + x) * 4 + c] = d.rgba[(y * d.w + d.w - 1 - x) * 4 + c];
      }
    }
  }
  return out;
}

Found _look(Drawn d, Rect control, {Size screen = _full, bool fromRight = false}) => lookAt(control, d.pixels, screen: screen, window: _window, fromRight: fromRight)!;

/// The row is in one view: its first word, its value and the control, in letters that can be read.
void _folded(Found f, {double by = 1, Offset off = Offset.zero}) {
  Rect at(Rect r) => Rect.fromLTRB((r.left - off.dx) * by, (r.top - off.dy) * by, (r.right - off.dx) * by, (r.bottom - off.dy) * by);
  expect(f.fold.seams, hasLength(1));
  for (final part in [_label, _value, _switch]) {
    expect(f.fold.shows(at(part), edge: 8), isTrue, reason: '$part in ${f.fold.left} to ${f.fold.right}');
  }
  expect(f.fold.scale * by, inInclusiveRange(0.74, 1.0));
  final gone = f.fold.seams.single;
  expect(gone.from, greaterThan(at(_label).right + 8 * by));
  expect(gone.to, lessThan(at(_value).left - 8 * by));
}

void main() {
  group('a view', () {
    final views = {
      'of everything': Fold.whole(_full, const Size(388, 218.25)),
      'without a fold': Fold(window: _window, left: 310, right: 769.2, top: 232),
      'with one fold': Fold(window: _window, left: 651, right: 1634, top: 136, seams: [Seam.between(975.6, 1499.4)]),
      'with two folds': Fold(window: _window, left: 304, right: 1563, top: 189, seams: [Seam.between(534, 806), Seam.between(946, 1478)]),
    };

    for (final MapEntry(key: name, value: f) in views.entries) {
      test('$name leads there and back', () {
        final chance = Random(3);
        for (var i = 0; i < 400; i++) {
          final p = Offset(f.left + chance.nextDouble() * (f.right - f.left), f.top + chance.nextDouble() * (f.bottom - f.top)), at = f.place(p);
          expect(at.dx, inInclusiveRange(-0.001, f.window.width + 0.001));
          if (f.seams.any((s) => p.dx > s.from && p.dx < s.to)) continue;
          expect((f.under(at) - p).distance, lessThan(0.001));
        }
        // Every point of the window is a place that is really seen there.
        for (var x = 0.5; x < f.window.width; x += 1) {
          final p = f.under(Offset(x, 10));
          expect(f.x(p.dx), closeTo(x, 0.001));
          expect(f.seams.any((s) => p.dx > s.from && p.dx < s.to), isFalse);
        }
      });

      test('$name is drawn without a gap', () {
        var at = 0.0;
        for (final p in f.pieces) {
          expect(f.x(p.from), closeTo(at, 0.001));
          at += (p.to - p.from) * f.scale;
        }
        expect(at, closeTo(f.window.width, 0.001));
        expect(f.pieces.where((p) => p.seam != null), hasLength(f.seams.length));
      });
    }

    test('what is taken out lies on its seam', () {
      final f = views['with one fold']!;
      expect(f.x(1000), closeTo(f.x(975.6), 0.001));
      expect(f.x(1490), closeTo(f.x(1499.4), 0.001));
      expect(f.shows(const Rect.fromLTRB(1000, 200, 1100, 220)), isFalse);
      expect(f.shows(const Rect.fromLTRB(738, 228, 958, 261)), isTrue);
      expect(f.shows(const Rect.fromLTRB(738, 100, 958, 161)), isFalse);
    });

    test('goes over into another one in one movement', () {
      final a = views['of everything']!, b = views['with one fold']!, c = views['with two folds']!;
      expect(Fold.mix(a, b, 0), same(a));
      expect(Fold.mix(a, b, 1), same(b));
      for (final (from, to) in [(a, b), (b, a), (b, c), (c, a)]) {
        var before = from;
        for (var t = 0.02; t < 1; t += 0.02) {
          final f = Fold.mix(from, to, t);
          // It moves evenly, no number jumps.
          expect((f.left - before.left).abs(), lessThan(40));
          expect(f.scale / before.scale, inInclusiveRange(0.92, 1.08));
          for (final (i, s) in f.seams.indexed) {
            expect(s.width, greaterThanOrEqualTo(0));
            if (i > 0) expect(s.from, greaterThan(f.seams[i - 1].to));
          }
          before = f;
        }
      }
      // A strip closes from its middle, and its shadow comes with it.
      final half = Fold.mix(a, b, 0.5).seams.single;
      expect(half.middle, closeTo(b.seams.single.middle, 0.001));
      expect(half.width, closeTo(b.seams.single.width / 2, 0.001));
      expect(half.depth, 0.5);
    });

    test('never loses the control on the way', () {
      final a = Fold.whole(_full, const Size(388, 218.25)), b = views['with one fold']!;
      for (var t = 0.0; t <= 1; t += 0.05) {
        for (final f in [Fold.mix(a, b, t), Fold.mix(b, a, t)]) {
          final at = f.rect(_switch);
          expect(at.left, greaterThan(0));
          expect(at.right, lessThan(388));
          expect(at.top, greaterThan(0));
          expect(at.bottom, lessThan(f.window.height));
        }
      }
    });
  });

  group('close to a control', () {
    final settings = _settings();

    test('what is empty in its row is folded away', () {
      final f = _look(settings, _switch);
      _folded(f);
      // The row is the card, up to its lines.
      expect(f.row.left, closeTo(670, 3));
      expect(f.row.right, closeTo(1617, 3));
      expect(f.row.top, closeTo(211, 3));
      expect(f.row.bottom, closeTo(287, 3));
    });

    test('in a compressed, a smaller, a dark and a very fine picture as well', () {
      for (var i = 0; i < 4; i++) {
        _folded(_look(settings.noisy(i), _switch));
      }
      final small = settings.scaled(1280, 720);
      _folded(_look(small, _switch));
      _folded(_look(small.noisy(), _switch));
      _folded(_look(settings.turned(), _switch));
      _folded(_look(settings.turned().noisy(), _switch));
      // Twice as many pixels, seen through a picture that is no larger than before.
      _folded(_look(settings, _switch * 2, screen: const Size(3840, 2160)), by: 2);
    });

    test('on a small screen', () {
      const off = Offset(300, 86);
      _folded(_look(_settings(left: 300, top: 86, w: 1366, h: 768), _switch.shift(-off), screen: const Size(1366, 768)), off: off);
    });

    test('from the right where the words begin there', () {
      final f = _look(_mirrored(settings), Rect.fromLTRB(1920 - _switch.right, _switch.top, 1920 - _switch.left, _switch.bottom), fromRight: true);
      expect(f.fold.seams, hasLength(1));
      expect(f.fold.shows(Rect.fromLTRB(1920 - _label.right, _label.top, 1920 - _label.left, _label.bottom), edge: 8), isTrue);
      expect(f.fold.shows(Rect.fromLTRB(1920 - _switch.right, _switch.top, 1920 - _switch.left, _switch.bottom), edge: 8), isTrue);
    });

    test('a row that has room is only seen from near', () {
      final f = _look(settings, const Rect.fromLTWH(366, 288, 90, 11));
      expect(f.fold.seams, isEmpty);
      expect(f.fold.scale, inInclusiveRange(0.76, 0.95));
      expect(f.fold.shows(const Rect.fromLTWH(366, 288, 90, 11), edge: 8), isTrue);
    });

    test('a list keeps the name and what else fits', () {
      final d = Drawn(1920, 1080)..box(300, 96, 1380, 850, 0xFFFFFF);
      for (var i = 0; i < 12; i++) {
        final y = 256 + i * 40;
        d
          ..box(338, y - 4, 18, 20, 0xC8C8C8)
          ..words(366, y, 110 + i * 29 % 50)
          ..words(819, y, 112)
          ..words(1141, y, 126)
          ..words(1492, y, 48);
      }
      final f = _look(d, const Rect.fromLTWH(324, 283, 1332, 40));
      expect(f.fold.seams, hasLength(2));
      expect(f.fold.shows(const Rect.fromLTRB(338, 292, 520, 310), edge: 8), isTrue);
      expect(f.fold.shows(const Rect.fromLTRB(1492, 292, 1540, 310), edge: 8), isTrue);
      expect(f.row.top, closeTo(283, 4));
    });

    test('text over the whole width is not folded', () {
      final d = Drawn(1920, 1080, 0xFFFFFF);
      for (var i = 0; i < 20; i++) {
        d.words(300, 120 + i * 30, 1320);
      }
      final f = _look(d, const Rect.fromLTWH(1200, 300, 60, 11));
      expect(f.fold.seams, isEmpty);
      expect(f.fold.shows(const Rect.fromLTWH(1200, 300, 60, 11), edge: 40), isTrue);
    });

    test('a place without a size is enough', () {
      final f = _look(settings, const Rect.fromLTWH(1570, 249, 0, 0));
      expect(f.fold.shows(_switch, edge: 8), isTrue);
    });

    test('something that fills half of the screen is not looked at closely', () {
      expect(lookAt(const Rect.fromLTWH(100, 100, 1500, 800), settings.pixels, screen: _full, window: _window), isNull);
      expect(lookAt(_switch, settings.pixels, screen: _full, window: Size.zero), isNull);
    });

    test('nothing is ever seen beyond the screen, and the control always is', () {
      final chance = Random(5);
      for (final d in [settings, settings.turned().noisy()]) {
        for (var i = 0; i < 60; i++) {
          final c = Rect.fromLTWH(chance.nextDouble() * 1860, chance.nextDouble() * 1050, 10 + chance.nextDouble() * 50, 8 + chance.nextDouble() * 20);
          final f = _look(d, c, fromRight: i.isOdd).fold;
          expect(f.left, greaterThanOrEqualTo(-0.001), reason: '$c');
          expect(f.right, lessThanOrEqualTo(1920.001), reason: '$c');
          expect(f.top, greaterThanOrEqualTo(-0.001), reason: '$c');
          expect(f.bottom, lessThanOrEqualTo(1080.001), reason: '$c');
          expect(f.shows(c.intersect(Offset.zero & _full).deflate(0.5)), isTrue, reason: '$c in $f');
        }
      }
    });
  });

  test('something new in a strip is noticed, a new picture alone is nothing', () {
    final d = _settings(), f = _look(d.noisy(), _switch);
    expect(f.fold.seams, isNotEmpty);
    for (var i = 2; i < 8; i++) {
      expect(f.still(d.noisy(i).pixels, _full), isTrue);
    }
    // A pointer that hovers over a card makes it a little darker.
    expect(f.still((_settings()..card(670, 293, 947, 76, 0xF9F9F9, 0xE3E3E3)).pixels, _full), isTrue);
    d.card(1100, 250, 300, 220, 0xFFFFFF, 0xC8C8C8);
    for (var i = 0; i < 5; i++) {
      d.words(1120, 270 + i * 36, 140);
    }
    expect(f.still(d.noisy().pixels, _full), isFalse);
    // The picture can come in another size in between.
    expect(f.still(_settings().scaled(1280, 720).pixels, _full), isTrue);
  });
}

extension on Rect {
  Rect operator *(double by) => Rect.fromLTRB(left * by, top * by, right * by, bottom * by);
}
