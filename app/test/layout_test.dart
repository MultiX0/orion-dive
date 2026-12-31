import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/design/room.dart';
import 'package:orion_dive/features/session/layout.dart';

/// Real screens, and a few windows that somebody may drag to an odd size.
const _sizes = {
  Shape.deck: [Size(800, 480), Size(848, 480), Size(960, 540), Size(1024, 600), Size(1024, 768), Size(800, 600), Size(1090, 700), Size(1280, 560)],
  Shape.upright: [Size(320, 568), Size(360, 640), Size(360, 800), Size(412, 915), Size(430, 932), Size(600, 960), Size(800, 1280)],
  Shape.side: [Size(568, 320), Size(640, 360), Size(800, 360), Size(915, 412), Size(960, 400), Size(1100, 480)],
  Shape.desk: [Size(1100, 620), Size(1280, 720), Size(1280, 800), Size(1366, 768), Size(1440, 900), Size(1920, 1080), Size(2560, 1440), Size(3440, 1440)],
};
const _aspects = [16 / 9, 16 / 10, 4 / 3, 21 / 9, 32 / 9, 9 / 16];

class Case {
  Case(this.size, this.safe, this.aspect, this.figures, this.aside, this.how, this.direction, this.keyboard)
    : p = arrange(
        size,
        safe,
        aspect: aspect,
        figures: figures,
        aside: aside,
        detail: how.contains('detail'),
        typing: how.contains('typing'),
        busy: how.contains('busy'),
        acts: how.contains('acts'),
        controls: !how.contains('alone'),
        listening: how.contains('listening'),
        keyboard: keyboard,
        direction: direction,
      );
  final Size size;
  final EdgeInsets safe;
  final double aspect, keyboard;
  final int figures;
  final Aside aside;
  final String how;
  final TextDirection direction;
  final Places p;

  late final Map<String, Rect> parts = {
    for (final MapEntry(:key, :value) in {
      'picture': p.picture,
      'brand': p.brand,
      'clock': p.clock,
      'title': p.title,
      'figures': p.figures,
      'line': p.line,
      'acts': p.acts,
      'talk': p.talk,
      'type': p.type,
      'stop': p.stop,
      'stopHigh': p.stopHigh,
      'aside': p.aside,
      'question': p.question,
      'field': p.field,
    }.entries)
      if (value != null) key: value.shift(p.origin),
  };

  @override
  String toString() => '${size.width}x${size.height} ${aspect.toStringAsFixed(2)} $how ${aside.name} $figures values, keyboard $keyboard, ${direction.name}';
}

Iterable<Case> _all(Shape shape) sync* {
  final phone = shape == Shape.upright || shape == Shape.side;
  for (final size in _sizes[shape]!) {
    final edges = [
      EdgeInsets.zero,
      if (shape == Shape.upright) const EdgeInsets.only(top: 40, bottom: 24),
      if (shape == Shape.side) ...[const EdgeInsets.only(left: 48), const EdgeInsets.only(right: 48)],
      if (!phone) const EdgeInsets.only(top: 24, bottom: 48),
    ];
    for (final safe in edges) {
      for (final aspect in _aspects) {
        for (final direction in TextDirection.values) {
          for (final figures in [0, 1, 2, 4]) {
            for (final (aside, how) in [
              (Aside.none, ''),
              (Aside.none, 'alone'),
              (Aside.none, 'busy'),
              (Aside.none, 'acts'),
              (Aside.none, 'busy acts'),
              (Aside.none, 'typing'),
              (Aside.none, 'typing busy'),
              (Aside.menu, ''),
              (Aside.menu, 'busy'),
              (Aside.question, 'busy'),
              (Aside.question, 'busy detail'),
              (Aside.question, 'busy detail alone'),
              if (shape == Shape.desk) ...[(Aside.history, ''), (Aside.history, 'busy'), (Aside.history, 'typing busy')],
              if (shape == Shape.side) ...[(Aside.none, 'alone listening'), (Aside.none, 'acts alone listening'), (Aside.none, 'typing busy listening')],
            ]) {
              yield Case(size, safe, aspect, figures, aside, how, direction, 0);
              if (how.contains('typing') && phone) {
                yield Case(size, safe, aspect, figures, aside, how, direction, shape == Shape.side ? size.height * 0.45 : size.height * 0.36);
              }
            }
          }
        }
      }
    }
  }
}

void main() {
  test('every shape is chosen for the screens that it was made for', () {
    for (final MapEntry(key: shape, value: sizes) in _sizes.entries) {
      for (final size in sizes) {
        expect(shapeOf(size), shape, reason: '$size');
      }
    }
  });

  for (final shape in Shape.values) {
    test('on the ${shape.name} everything has its place, on every size, picture and language', () {
      var n = 0;
      final wrong = <String>{};
      for (final c in _all(shape)) {
        n++;
        final all = c.parts, screen = Rect.fromLTWH(0, 0, c.size.width, c.size.height - c.keyboard);
        void bad(String what) => wrong.add('$c: $what');
        for (final MapEntry(key: name, value: r) in all.entries) {
          if (r.width < 24 || r.height < 24) bad('$name is only ${r.size}');
          if (!screen.inflate(0.5).contains(r.topLeft) || !screen.inflate(0.5).contains(r.bottomRight)) bad('$name leaves the screen, $r');
        }
        for (final name in ['talk', 'type', 'stop', 'stopHigh', 'acts', 'title']) {
          final r = all[name];
          if (r != null && (r.width < 44 || r.height < 44)) bad('$name is too small for a finger, ${r.size}');
        }
        // Where the hands reach, nothing lies under the bars of the system.
        final clear = c.safe.deflateRect(Offset.zero & c.size);
        for (final name in [
          'title',
          'stopHigh',
          'clock',
          'brand',
          if (c.keyboard == 0) ...[
            'acts',
            'question',
            'field',
            if (shape != Shape.side) ...['talk', 'type', 'stop'],
          ],
        ]) {
          final r = all[name];
          if (r != null && !clear.inflate(0.5).contains(r.center)) bad('$name lies under a bar of the system, $r');
        }
        if (c.how.contains('busy') && all['stop'] == null && all['stopHigh'] == null) bad('nothing stops it');
        if (c.how.contains('listening') && all['talk'] == null) bad('nobody sees that the microphone is open');

        final names = all.keys.toList();
        for (var i = 0; i < names.length; i++) {
          for (final other in names.skip(i + 1)) {
            final a = names[i], common = all[a]!.intersect(all[other]!);
            if (common.width <= 0.5 || common.height <= 0.5) continue;
            // On a phone on its side words and signs lie over the picture. The empty edge of the line may touch the word under it.
            if (a == 'picture' && shape == Shape.side && c.aside == Aside.none) continue;
            if (a == 'line' && other == 'acts' && common.height < 9) continue;
            bad('$a and $other lie on each other by ${common.size}');
          }
        }
      }
      printOnFailure('${wrong.length} faults in $n arrangements');
      expect(wrong.take(12), isEmpty);
      expect(n, greaterThan(1000));
    });
  }

  test('taking over by hand leaves the picture as much as there is', () {
    for (final MapEntry(key: shape, value: sizes) in _sizes.entries) {
      for (final size in sizes) {
        for (final keys in [false, true]) {
          final p = arrange(size, EdgeInsets.zero, aspect: 1.6, hands: true, keys: keys);
          expect(p.bar!.height, inInclusiveRange(38, 76), reason: '$size');
          if (shape != Shape.side) expect(p.picture.intersect(p.bar!).height, lessThanOrEqualTo(0), reason: '$size');
          if (p.keys != null) expect(p.picture.intersect(p.keys!).height, lessThanOrEqualTo(0), reason: '$size');
          expect(p.picture.width, size.width);
        }
      }
    }
  });
}
