import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/model.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';

/// Digits as a person writes them: no more of them than the number needs.
String numberText(double n) => n == n.roundToDouble() || n.abs() >= 100 ? n.round().toString() : n.toStringAsFixed(n.abs() < 1 && n != 0 ? 2 : 1);

/// How a value stands: its label at the other end of the line, or above it, large in a column of its own or small in a row.
enum FigureStyle { across, column, row }

/// Values as large numerals on the ground with a thin line under each.
class Figures extends StatefulWidget {
  const Figures({super.key, required this.list, required this.columns, required this.k, this.style = FigureStyle.across});
  final List<Figure> list;
  final int columns;
  final double k;
  final FigureStyle style;
  @override
  State<Figures> createState() => _FiguresState();
}

class _FiguresState extends State<Figures> {
  /// How long the first ones wait, until whatever stood here has made room.
  static const _room = Duration(milliseconds: 230);
  late final Timer _cleared;
  bool _wait = true;

  @override
  void initState() {
    super.initState();
    _cleared = Timer(_room, () => _wait = false);
  }

  @override
  void dispose() {
    _cleared.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final Figures(:list, :columns, :k, :style) = widget;
    if (list.isEmpty) return const SizedBox();
    return LayoutBuilder(
      builder: (context, box) {
        final scaler = MediaQuery.textScalerOf(context);
        final row = style == FigureStyle.row, across = style == FigureStyle.across && columns == 1;
        final gap = (columns > 1 ? 20 : 0) * k, rows = max(1, (list.length / columns).ceil());
        final cell = columns == 1 ? box.maxWidth : min((box.maxWidth - gap * (columns - 1)) / columns, row ? 172 * k : double.infinity);
        final labelSize =
            (across
                ? 24
                : style == FigureStyle.column && rows * 112 * k < box.maxHeight
                ? 19
                : 15.5) *
            k;
        final labelHigh = across ? 0.0 : scaler.scale(labelSize) * 1.3;
        // The numbers of one group have one size, the largest at which all of them fit.
        final least = across ? 0.0 : 14 * k;
        final room = min(box.maxHeight / rows, across ? 96 * k : double.infinity) - (rows > 1 ? least * (rows - 1) / rows : 0) - labelHigh - 2 * k;
        var numeral = min(
          across
              ? 68 * k
              : row
              ? 41 * k
              : style == FigureStyle.column
              ? 62 * k
              : 50 * k,
          room / (across ? 1.18 : _Numeral.tall),
        );
        final most = across ? cell * 0.66 : cell;
        final widest = list.map((f) => _Numeral.widthOf(numberText(f.number), f.unit, numeral)).reduce(max);
        if (widest > most) numeral *= most / widest;
        final high = across ? min(box.maxHeight / rows, 96 * k) : labelHigh + numeral * _Numeral.tall + 2 * k;
        // Two rows of two end where the picture beside them ends. Longer columns keep an even distance.
        final between = across || rows < 2 ? 0.0 : ((box.maxHeight - high * rows) / (rows - 1)).clamp(0.0, 30 * k);
        return Align(
          alignment: row ? AlignmentDirectional.topEnd : AlignmentDirectional.topStart,
          child: Wrap(
            spacing: gap,
            runSpacing: between,
            children: [
              for (final f in list)
                SizedBox(
                  key: ValueKey(f.label),
                  width: cell,
                  height: high,
                  child: _Value(f, k: k, across: across, high: high, numeral: numeral, labelSize: labelSize, after: _wait ? _room : Duration.zero),
                ),
            ],
          ),
        );
      },
    );
  }
}

class _Value extends StatefulWidget {
  const _Value(this.figure, {required this.k, required this.across, required this.high, required this.numeral, required this.labelSize, required this.after});
  final Figure figure;
  final double k, high, numeral, labelSize;

  /// The label stands at the other end of the line, otherwise above the number.
  final bool across;
  final Duration after;
  @override
  State<_Value> createState() => _ValueState();
}

class _ValueState extends State<_Value> with SingleTickerProviderStateMixin {
  static const _all = Duration(milliseconds: 1130);
  late final AnimationController _c = AnimationController(vsync: this, duration: _all);
  Timer? _start;
  double _from = 0, _fromPart = 0;
  String? _before;

  @override
  void initState() {
    super.initState();
    widget.after == Duration.zero ? _c.forward() : _start = Timer(widget.after, _c.forward);
  }

  @override
  void didUpdateWidget(_Value old) {
    super.didUpdateWidget(old);
    if (old.figure != widget.figure && !(_start?.isActive ?? false)) {
      final same = old.figure.unit == widget.figure.unit;
      _from = same ? old.figure.number : 0;
      _before = same ? numberText(old.figure.number) : null;
      _fromPart = old.figure.part ?? 0;
      _c.forward(from: 0.12);
    }
  }

  @override
  void dispose() {
    _start?.cancel();
    _c.dispose();
    super.dispose();
  }

  static double _in(double t, double from, double to, Curve c) => c.transform(((t - from) / (to - from)).clamp(0, 1));

  @override
  Widget build(BuildContext context) {
    final f = widget.figure, k = widget.k, calm = Calm.of(context), words = Words.of(context), rtl = Directionality.of(context) == TextDirection.rtl;
    final label = words.valueLabel(f.label), text = numberText(f.number);
    return Semantics(
      label: '$label $text ${f.unit}',
      excludeSemantics: true,
      child: AnimatedBuilder(
        animation: _c,
        builder: (context, _) {
          final t = calm ? 1.0 : _c.value;
          final e = _in(t, 0, 0.52, Motion.enter), count = _in(t, 0, 0.74, Motion.enter), fill = _in(t, 0.12, 1, Motion.move);
          final now = _from + (f.number - _from) * count;
          final close = _in(t, 0.4, 0.8, Motion.move), open = _before == null ? 1.0 : _in(t, 0.12, 0.3, Motion.move);
          final number = CustomPaint(
            painter: _Numeral(
              shown: f.number == f.number.roundToDouble() || f.number.abs() >= 100 ? now.round().toString() : now.toStringAsFixed(f.number.abs() < 1 ? 2 : 1),
              last: text,
              before: _before ?? text,
              loose: open * (1 - close),
              close: close,
              unit: f.unit,
              size: widget.numeral,
              atLeft: widget.across == rtl,
            ),
          );
          final name = Text(
            label,
            style: sans(widget.labelSize, color: Tone.second, height: 1.3),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          );
          return Opacity(
            opacity: calm ? _in(_c.value, 0, 0.4, Curves.easeOut) : min(1, e * 1.3),
            child: Transform.translate(
              offset: Offset(0, (1 - e) * 17 * k),
              child: Column(
                children: [
                  Expanded(
                    child: widget.across
                        ? Row(
                            children: [
                              Expanded(child: name),
                              SizedBox(width: 8 * k),
                              SizedBox(width: _Numeral.widthOf(text, f.unit, widget.numeral), height: widget.high - 4 * k, child: number),
                            ],
                          )
                        : Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              name,
                              Expanded(
                                child: SizedBox(width: double.infinity, child: number),
                              ),
                            ],
                          ),
                  ),
                  SizedBox(
                    height: 2 * k,
                    width: double.infinity,
                    child: CustomPaint(painter: _Share((_fromPart + ((f.part ?? 0) - _fromPart) * fill).toDouble(), rtl)),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

/// The number while it counts. All digits have the same room as long as they change, and come together as the last ones do.
class _Numeral extends CustomPainter {
  _Numeral({
    required this.shown,
    required this.last,
    required this.before,
    required this.loose,
    required this.close,
    required this.unit,
    required this.size,
    required this.atLeft,
  });

  /// The height a number needs under its label, in parts of its size. The empty top of the letters may reach into the label's line.
  static const tall = 0.98;
  final String shown, last, before, unit;

  /// How much of the equal room the digits have, and how far they are on the way from the number before to the last one.
  final double loose, close, size;
  final bool atLeft;

  static final _cache = <(String, double, int), TextPainter>{};
  static TextPainter _glyph(String c, double size, Color color) {
    if (_cache.length > 400) _cache.clear();
    return _cache[(c, size, color.toARGB32())] ??= TextPainter(
      text: TextSpan(
        text: c,
        style: display(size, color: color, height: 1.15),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
  }

  /// A degree sign belongs to the number, every other unit follows it smaller.
  static TextPainter _mark(String unit, double size) =>
      unit.startsWith('°') ? _glyph(unit, size, Tone.text) : _glyph(unit, size * (unit == '%' ? 0.62 : 0.485), Tone.accent);
  static double _gap(String unit, double size) => size * (unit.startsWith('°') || unit == '%' ? 0.02 : 0.1);

  static double widthOf(String text, String unit, double size) {
    final digits = [for (final c in text.characters) _glyph(c, size, Tone.text).width].fold(0.0, (a, b) => a + b);
    return digits + (unit.isEmpty ? 0 : _mark(unit, size).width + _gap(unit, size)) + 1;
  }

  /// The width of the place [i] of a text, counted from its end.
  double _wide(String text, int i) => i < text.length ? _glyph(text[text.length - 1 - i], size, Tone.text).width : 0;

  @override
  void paint(Canvas canvas, Size box) {
    final all = last.characters.toList(), now = shown.characters.toList(), equal = size * 0.55;
    final cells = [
      for (var i = all.length - 1; i >= 0; i--)
        () {
          final own = _wide(before, i) + (_wide(last, i) - _wide(before, i)) * close;
          return '.,-'.contains(all[all.length - 1 - i]) ? own : own + (equal - own) * loose;
        }(),
    ];
    final digits = cells.fold(0.0, (a, b) => a + b);
    final mark = unit.isEmpty ? null : _mark(unit, size);
    final gap = _gap(unit, size);
    final total = digits + (mark == null ? 0 : mark.width + gap);
    var x = atLeft ? 0.0 : box.width - total;
    final sample = _glyph('0', size, Tone.text);
    final y = box.height - sample.height + size * 0.02, line = y + sample.computeDistanceToActualBaseline(TextBaseline.alphabetic);
    for (var i = 0; i < all.length; i++) {
      final j = i - (all.length - now.length);
      if (j >= 0) {
        final g = _glyph(now[j], size, Tone.text);
        g.paint(canvas, Offset(x + (cells[i] - g.width) / 2, y));
      }
      x += cells[i];
    }
    mark?.paint(canvas, Offset(x + gap, line - mark.computeDistanceToActualBaseline(TextBaseline.alphabetic)));
  }

  @override
  bool shouldRepaint(_Numeral old) =>
      old.shown != shown || old.last != last || old.loose != loose || old.close != close || old.unit != unit || old.size != size || old.atLeft != atLeft;
}

/// The thin line, filled as far as the value is a share of something.
class _Share extends CustomPainter {
  _Share(this.part, this.rtl);
  final double part;
  final bool rtl;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0x29A8CCD8));
    final w = size.width * part;
    canvas.drawRect(Rect.fromLTWH(rtl ? size.width - w : 0, 0, w, size.height), Paint()..color = Tone.accent);
  }

  @override
  bool shouldRepaint(_Share old) => old.part != part || old.rtl != rtl;
}
