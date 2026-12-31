import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../design/room.dart';
import '../../design/waves.dart';
import 'figures.dart';
import 'line.dart';

/// What the space beside the picture is used for.
enum Aside { none, menu, question, history }

/// Where everything stands. What is null is not to be seen.
class Places {
  Places({
    required this.shape,
    required this.k,
    required this.picture,
    this.origin = Offset.zero,
    this.radius = 8,
    this.brand,
    this.clock,
    this.mode,
    this.title,
    this.beside = false,
    this.nameLines = 1,
    this.nameSize = 39,
    this.stateSize = 24,
    this.figures,
    this.figureColumns = 1,
    this.figureStyle = FigureStyle.across,
    this.work,
    this.line,
    this.fits = const [(size: 36, lines: 1)],
    this.lineAlign = 0,
    this.acts,
    this.talk,
    this.type,
    this.stop,
    this.stopHigh,
    this.aside,
    this.question,
    this.field,
    this.tide = const Tide(),
    this.bar,
    this.keys,
  });
  final Shape shape;
  final double k, radius, nameSize, stateSize, lineAlign;

  /// Where the places are counted from. A phone draws under its bars and beside its camera, all others stay clear of them.
  final Offset origin;
  final Rect picture;
  final Rect? brand, clock, mode, title, figures, work, line, acts, talk, type, stop, stopHigh, aside, question, field, bar, keys;

  /// The state stands on the same line as the name, at the other end.
  final bool beside;

  /// Lines that a name may take when it is too long for one.
  final int nameLines;
  final int figureColumns;
  final FigureStyle figureStyle;
  final List<Fit> fits;
  final Tide tide;
}

/// Places everything for one size of the window. A pure function, so that every screen can be checked by itself.
///
/// The picture stands on the left in both reading directions wherever something stands beside it, as in the film.
Places arrange(
  Size size,
  EdgeInsets safe, {
  required double aspect,
  double keyboard = 0,
  int figures = 0,
  Aside aside = Aside.none,
  bool detail = false,
  bool hands = false,
  bool typing = false,
  bool busy = false,
  bool acts = false,
  bool controls = true,
  bool listening = false,
  bool keys = false,
  bool awake = false,
  TextDirection direction = TextDirection.ltr,
}) {
  final shape = shapeOf(size), k = scaleOf(size, shape), rtl = direction == TextDirection.rtl;
  final phone = shape == Shape.upright || shape == Shape.side, origin = phone ? Offset.zero : safe.topLeft;
  final low = keyboard > 0 ? 0.0 : safe.bottom;
  final w = size.width - (phone ? 0 : safe.horizontal), h = size.height - keyboard - (phone ? 0 : safe.top + low);
  Rect mirror(Rect r) => rtl ? Rect.fromLTWH(w - r.right, r.top, r.width, r.height) : r;
  Rect? when(bool on, Rect r) => on ? r : null;
  // A finger stays the same on a smaller screen.
  final touch = max(48.0, 48 * k);
  final ask = aside == Aside.question, menu = aside == Aside.menu, talkable = !ask && !menu && !typing;
  // "Stop" goes up beside the name when something else needs its place.
  final high = busy && (ask || menu || typing && (shape == Shape.upright || keyboard > 0));

  if (hands) {
    final bar = 46 * k;
    final keysHigh = keys ? 48.0 : 0.0;
    switch (shape) {
      case Shape.upright:
        final top = safe.top + bar;
        return Places(
          shape: shape,
          k: k,
          radius: 0,
          picture: Rect.fromLTRB(0, top, w, h - low - keysHigh),
          bar: Rect.fromLTWH(0, safe.top, w, bar),
          keys: when(keys, Rect.fromLTWH(0, h - low - keysHigh, w, keysHigh)),
          tide: const Tide(strength: 0),
        );
      case Shape.side:
        return Places(
          shape: shape,
          k: k,
          radius: 0,
          picture: Rect.fromLTRB(safe.left, 0, w - safe.right, h - (keys ? keysHigh : 0)),
          bar: Rect.fromLTWH(safe.left, 0, w - safe.horizontal, bar),
          keys: when(keys, Rect.fromLTWH(safe.left, h - keysHigh, w - safe.horizontal, keysHigh)),
          tide: const Tide(strength: 0),
        );
      case Shape.deck || Shape.desk:
        return Places(
          shape: shape,
          k: k,
          origin: origin,
          radius: 0,
          picture: Rect.fromLTRB(0, 0, w, h - bar),
          bar: Rect.fromLTWH(0, h - bar, w, bar),
          tide: const Tide(strength: 0),
        );
    }
  }

  switch (shape) {
    case Shape.deck:
      final most = Size(416 * k + (w - 800 * k) * 0.56, 250 * k + (h + keyboard - 480 * k) * 0.8);
      final pw = min(most.width, min(most.height, typing && keyboard > 0 ? h - 170 * k : most.height) * aspect), ph = pw / aspect;
      // A very narrow screen stands in the middle of its part, all others begin where the name of the program begins.
      final part = max(pw, 230 * k);
      final picture = Rect.fromLTWH(32 * k + (part - pw) / 2, 66 * k, pw, ph);
      final left = 32 * k + part + 28 * k, right = w - 32 * k, cw = right - left;
      final up = figures > 0 || ask && detail || menu;
      // A flat picture leaves the line where it is in the film.
      final below = max(picture.bottom, 296 * k + (h + keyboard - 480 * k) * 0.6);
      final titleTop = up ? 66 * k : (66 * k + below) / 2 - 53 * k;
      final lineHigh = 72 * k + (h - below - 177 * k).clamp(0, 60 * k);
      final line = Rect.fromLTWH(24 * k, below + 8 * k, w - 48 * k, lineHigh);
      return Places(
        shape: shape,
        k: k,
        origin: origin,
        picture: picture,
        radius: 8 * k,
        brand: Rect.fromLTWH(30 * k, 10 * k, 180 * k, 44 * k),
        clock: when(!high, Rect.fromLTWH(w - 152 * k, 12 * k, 120 * k, 40 * k)),
        mode: Rect.fromLTRB(left, 8 * k, right - 156 * k, 56 * k),
        title: Rect.fromLTWH(left, titleTop, cw, up ? 58 * k : 100 * k),
        beside: up,
        nameLines: up ? 1 : 2,
        work: Rect.fromLTWH(left, titleTop + (up ? 56 : 98) * k, cw, 2 * k),
        nameSize: 39 * k,
        stateSize: 24 * k,
        figures: when(figures > 0 && !menu && !(ask && detail), Rect.fromLTWH(left, 131 * k, cw, below - 131 * k)),
        figureColumns: figures > 2 ? 2 : 1,
        line: when(!typing && !menu && !ask, line),
        fits: [(size: 36 * k, lines: 1), (size: 31 * k, lines: 1), (size: 25 * k, lines: 2)],
        acts: when(acts && talkable, Rect.fromLTWH(w * 0.24, below + 4 * k + lineHigh, w * 0.52, touch)),
        talk: when(talkable && controls, mirror(Rect.fromLTWH(18 * k, h - 60 * k, 52 * k, 52 * k))),
        type: when(talkable && controls, mirror(Rect.fromLTWH(74 * k, h - 60 * k, 52 * k, 52 * k))),
        stop: when(busy && !high, mirror(Rect.fromLTWH(right - 148 * k, h - 60 * k, 148 * k, 52 * k))),
        // In the place of the clock, which never turns around either.
        stopHigh: when(high, Rect.fromLTWH(right - 148 * k, 6 * k, 148 * k, 52 * k)),
        aside: menu ? Rect.fromLTRB(left, 126 * k, right, h - 10 * k) : when(ask && detail, Rect.fromLTRB(left, 130 * k, right, below - 2 * k)),
        question: when(ask, Rect.fromLTRB(32 * k, below + 8 * k, right, h - 12 * k)),
        field: when(typing, Rect.fromLTWH(32 * k, keyboard > 0 ? h - 84 * k : below + 14 * k, w - 64 * k, 72 * k)),
        tide: Tide(
          lift:
              low +
              (ask || menu
                  ? -34 * k
                  : acts
                  ? -20 * k
                  : 0),
          scale: k,
          strength: ask ? 0.55 : 1,
          // Loud voices stay under the words, and under the one that can be pressed.
          most: low + (acts ? 66 * k : h - line.center.dy - 26 * k),
          awake: awake,
        ),
      );

    case Shape.upright:
      final top = safe.top + 10 * k, m = 20 * k;
      final titleHigh = 72 * k;
      final fieldTop = h - low - 150 * k;
      final floor = h - low - 14 * k;
      final button = 76 * k, buttonTop = floor - button, actsTop = buttonTop - touch - 14 * k;
      final showFigures = figures > 0 && talkable;
      final rows = figures > 2 ? 2 : figures;
      final figuresHigh = showFigures ? rows * 82 * k : 0.0;
      // On a short screen the picture leaves the line at least two rows.
      final spare = (acts ? actsTop : buttonTop) - (figuresHigh > 0 ? figuresHigh + 14 * k : 0) - 100 * k - top - titleHigh - 12 * k;
      final most = typing
          ? max(h * 0.3, fieldTop - top - titleHigh - 24 * k)
          : ask || menu
          ? h * 0.32
          : min(h * 0.5, max(spare, 90 * k));
      final picture = Rect.fromLTWH(0, top + titleHigh + 12 * k, w, min(w / aspect, most));
      final below = picture.bottom;
      final figuresTop = below + 14 * k;
      final lineTop = (showFigures ? figuresTop + figuresHigh : below) + 10 * k;
      return Places(
        shape: shape,
        k: k,
        picture: picture,
        radius: 0,
        work: Rect.fromLTWH(0, picture.top - 1 * k, w, 2 * k),
        title: Rect.fromLTWH(m, top, w - 2 * m - (high ? 124 * k : 0), titleHigh).shift(Offset(rtl && high ? 124 * k : 0, 0)),
        nameLines: 2,
        nameSize: 31 * k,
        stateSize: 19 * k,
        figures: when(showFigures, Rect.fromLTWH(m, figuresTop, w - 2 * m, figuresHigh)),
        figureColumns: figures > 2 ? 2 : 1,
        line: when(!typing && !menu && !ask, Rect.fromLTRB(m, lineTop, w - m, (acts ? actsTop : buttonTop) - 14 * k)),
        fits: [(size: 33 * k, lines: 3), (size: 28 * k, lines: 5), (size: 23 * k, lines: 7)],
        lineAlign: 0,
        acts: when(acts && talkable, Rect.fromLTWH(m, actsTop, w - 2 * m, touch)),
        talk: when(talkable, Rect.fromLTWH((w - button) / 2, buttonTop, button, button)),
        type: when(talkable, mirror(Rect.fromLTWH(26 * k, buttonTop + (button - 56 * k) / 2, 56 * k, 56 * k))),
        stop: when(busy && !high, mirror(Rect.fromLTWH(w - 26 * k - 108 * k, buttonTop + (button - 56 * k) / 2, 108 * k, 56 * k))),
        stopHigh: when(high, mirror(Rect.fromLTWH(w - m - 116 * k, top + 6 * k, 116 * k, 52 * k))),
        aside: when(menu, Rect.fromLTRB(m, below + 14 * k, w - m, floor)),
        question: when(ask, Rect.fromLTRB(m, below + 18 * k, w - m, floor)),
        field: when(typing, Rect.fromLTRB(m, max(below + 10 * k, fieldTop), w - m, h - low - 14 * k)),
        tide: Tide(
          lift: ask || menu || typing ? -30 * k : 10 * k + low,
          scale: 1.05 * k,
          strength: ask || menu || typing ? 0.5 : 1,
          most: low + (acts ? 98 * k : 124 * k),
          awake: awake,
        ),
      );

    case Shape.side:
      final beside = ask || menu, values = figures > 0 && !beside && !typing;
      final end = w - max(safe.right, 20 * k);
      // Without the waves nothing else says that the microphone is open.
      final mic = controls || listening;
      if (values) {
        // The picture makes room for the values by going to the side. It becomes smaller only when that is not enough.
        final pw = min(w - safe.left - max(safe.right, 20 * k) - 156 * k, h * aspect), ph = pw / aspect;
        final picture = Rect.fromLTWH(safe.left, (h - ph) / 2, pw, ph), column = picture.right + 22 * k;
        return Places(
          shape: shape,
          k: k,
          picture: picture,
          radius: 0,
          title: when(controls, Rect.fromLTRB(picture.left + 18 * k, 10 * k, picture.right - 18 * k, 76 * k)),
          nameSize: 25 * k,
          stateSize: 16 * k,
          line: Rect.fromLTRB(picture.left + (mic ? 74 : 16) * k, h - 104 * k - (acts ? 44 * k : 0), picture.right - 16 * k, h - 12 * k - (acts ? 44 * k : 0)),
          work: Rect.fromLTWH(0, h - 2 * k, w, 2 * k),
          fits: [(size: 30 * k, lines: 1), (size: 25 * k, lines: 2), (size: 21 * k, lines: 3)],
          lineAlign: 1,
          acts: when(acts && talkable, Rect.fromLTRB(picture.left + 74 * k, h - 6 * k - touch, picture.right - 16 * k, h - 6 * k)),
          talk: when(mic, Rect.fromLTWH(picture.left + 10 * k, h - 66 * k, 56 * k, 56 * k)),
          type: when(controls, Rect.fromLTWH(picture.left + 10 * k, h - 126 * k, 56 * k, 56 * k)),
          stop: when(busy, Rect.fromLTWH(end - 56 * k, h - 72 * k, 56 * k, 64 * k)),
          figures: Rect.fromLTRB(column, 18 * k, end, h - (busy ? 82 : 18) * k),
          figureStyle: FigureStyle.column,
          tide: Tide(strength: 0, lift: -20 * k, scale: k, awake: awake),
        );
      }
      final fit = min(w - safe.horizontal, h * aspect);
      final margin = (w - fit) / 2;
      final roomy = margin >= 74 * k;
      final left = safe.left + 14 * k, pw = w * 0.52 - left;
      final column = left + pw + 24 * k;
      final picture = beside ? Rect.fromLTWH(left, 14 * k, pw, h - 28 * k) : Rect.fromLTRB(0, 0, w, typing ? h - 74 * k : h);
      final signs = talkable && (controls || roomy);
      // The signs keep clear of the camera, wherever the phone was turned to.
      final lead = rtl ? safe.right : safe.left, trail = rtl ? safe.left : safe.right;
      double edge(double inset) => max(max(roomy ? (margin - 56 * k) / 2 : 10 * k, 8 * k), inset - 10 * k);
      // The line keeps to the middle of the picture.
      final inside = max(margin, edge(max(lead, trail)) + 64 * k) + 14 * k;
      return Places(
        shape: shape,
        k: k,
        picture: picture,
        radius: beside ? 8 * k : 0,
        title: beside
            ? Rect.fromLTWH(column, 12 * k, end - column - (busy ? 112 * k : 0), 54 * k).shift(Offset(rtl && busy ? 112 * k : 0, 0))
            : when(controls && !typing, mirror(Rect.fromLTWH(max(margin, lead) + 18 * k, 10 * k, w * 0.5, 66 * k))),
        beside: false,
        nameSize: 25 * k,
        stateSize: 16 * k,
        line: when(!typing && !beside, Rect.fromLTRB(inside, h - 104 * k - (acts ? 44 * k : 0), w - inside, h - 12 * k - (acts ? 44 * k : 0))),
        work: beside ? Rect.fromLTWH(column, 73 * k, end - column, 2 * k) : Rect.fromLTWH(0, h - 2 * k, w, 2 * k),
        fits: [(size: 30 * k, lines: 1), (size: 25 * k, lines: 2), (size: 21 * k, lines: 3)],
        lineAlign: 1,
        acts: when(acts && talkable, Rect.fromLTWH(w * 0.25, h - 6 * k - touch, w * 0.5, touch)),
        talk: when(signs || !beside && listening, mirror(Rect.fromLTWH(edge(lead), h - (typing ? 134 : 66) * k, 56 * k, 56 * k))),
        type: when(signs, mirror(Rect.fromLTWH(edge(lead), h - 126 * k, 56 * k, 56 * k))),
        stop: when(busy && !beside, mirror(Rect.fromLTWH(w - edge(trail) - 56 * k, h - 72 * k, 56 * k, 64 * k))),
        stopHigh: when(busy && beside, Rect.fromLTWH(rtl ? column : end - 108 * k, 10 * k, 108 * k, touch)),
        aside: when(menu, Rect.fromLTRB(column, 78 * k, end, h - 8 * k)),
        question: when(ask, Rect.fromLTRB(column, 80 * k, end, h - 14 * k)),
        field: when(typing, mirror(Rect.fromLTRB(max(lead, 16 * k), h - 72 * k, w - (busy ? edge(trail) + 64 * k : max(trail, 16 * k)), h - 4 * k))),
        // No more than a glimpse of it, under the answers.
        tide: Tide(strength: beside ? 0.5 : 0, lift: -46 * k, scale: k, most: 20 * k, awake: awake),
      );

    case Shape.desk:
      final panel = aside == Aside.history || menu ? min(400 * k, w * 0.32) : 0.0;
      final m = 44 * k, wide = w - 2 * m - (panel > 0 ? panel + 36 * k : 0);
      final startX = panel > 0 && rtl ? m + panel + 36 * k : m;
      final foot = ask ? (detail ? 338 * k : 246 * k) : 206 * k;
      final box = Rect.fromLTWH(startX, 98 * k, wide, h - 98 * k - foot);
      final pw = min(box.width, box.height * aspect), ph = pw / aspect;
      final picture = Rect.fromLTWH(box.center.dx - pw / 2, box.top, pw, ph);
      // A narrow picture is no measure for what stands over and under it.
      final measure = pw < 620 * k ? Rect.fromCenter(center: picture.center, width: min(wide, 760 * k), height: ph) : picture;
      final below = picture.bottom;
      final signs = h - 26 * k - 56 * k;
      // Values stand beside the picture. A picture that needs the whole width leaves them the row above it.
      final room = (wide - pw) / 2 - 36 * k, tall = room >= 150 * k, row = figures > 0 && !tall, more = figures > 2 ? 90 * k : 0.0;
      final column = Rect.fromLTWH(rtl ? picture.left - 36 * k - min(room, 210 * k) : picture.right + 36 * k, picture.top, min(room, 210 * k), ph);
      return Places(
        shape: shape,
        k: k,
        origin: origin,
        picture: picture,
        radius: 14 * k,
        title: rtl
            ? Rect.fromLTRB(row ? measure.center.dx + more + 20 * k : measure.left + measure.width * 0.3, 14 * k, measure.right, 86 * k)
            : Rect.fromLTRB(measure.left, 14 * k, row ? measure.center.dx - more - 20 * k : measure.right - measure.width * 0.3, 86 * k),
        nameSize: 32 * k,
        stateSize: 18 * k,
        work: Rect.fromLTRB(
          measure.left + (tall || !rtl || figures == 0 ? 14 * k : measure.width / 2),
          picture.top - 11 * k,
          measure.right - (tall || rtl || figures == 0 ? 14 * k : measure.width / 2),
          picture.top - 9 * k,
        ),
        figures: when(
          figures > 0,
          tall
              ? column
              : rtl
              ? Rect.fromLTRB(measure.left, 16 * k, measure.center.dx + more, 84 * k)
              : Rect.fromLTRB(measure.center.dx - more, 16 * k, measure.right, 84 * k),
        ),
        figureColumns: tall ? 1 : max(figures, 2),
        figureStyle: tall ? FigureStyle.column : FigureStyle.row,
        line: when(!typing && !ask, Rect.fromLTRB(startX + 40 * k, below + 18 * k, startX + wide - 40 * k, below + 118 * k)),
        fits: [(size: 40 * k, lines: 1), (size: 34 * k, lines: 2), (size: 27 * k, lines: 3)],
        acts: when(acts && !ask && !typing, Rect.fromLTRB(startX + wide * 0.2, below + 122 * k, startX + wide * 0.8, below + 122 * k + touch)),
        talk: when(!ask && !typing, mirror(Rect.fromLTWH(m - 14 * k, signs, 56 * k, 56 * k))),
        type: when(!ask && !typing, mirror(Rect.fromLTWH(m + 48 * k, signs, 56 * k, 56 * k))),
        stop: when(busy, mirror(Rect.fromLTWH(w - m - 150 * k, signs, 150 * k, 56 * k))),
        aside: when(panel > 0, rtl ? Rect.fromLTWH(m, 24 * k, panel, h - 120 * k) : Rect.fromLTWH(w - m - panel, 24 * k, panel, h - 120 * k)),
        // As wide as the picture, unless that is no good measure for two answers.
        question: when(
          ask,
          Rect.fromCenter(
            center: Offset(startX + wide / 2, (below + 14 * k + h - 26 * k) / 2),
            width: pw > 560 * k && pw < 940 * k ? pw : min(wide, 760 * k),
            height: h - below - 40 * k,
          ),
        ),
        field: when(typing, Rect.fromLTRB(startX + wide * 0.12, below + 28 * k, startX + wide * 0.88, below + 118 * k)),
        tide: Tide(scale: 1.15 * k, lift: low + (ask || acts ? -30 * k : 0), strength: ask ? 0.55 : 1, most: low + (acts ? 46 * k : h - below - 97 * k), awake: awake),
      );
  }
}
