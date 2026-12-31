import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../design/glyphs.dart';
import '../../design/measure.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';

/// The name of the device with its state. The name opens everything that is not talking, typing or stopping.
class Heading extends StatelessWidget {
  const Heading({
    super.key,
    required this.name,
    required this.state,
    this.mode = '',
    this.free = false,
    required this.dot,
    required this.beside,
    this.lines = 1,
    required this.nameSize,
    required this.stateSize,
    required this.open,
    required this.onTap,
  });
  final String name, state;

  /// How freely Orion works here, behind the state. `free` when hardly anything holds it.
  final String mode;
  final bool free;
  final Color dot;
  final bool beside, open;

  /// Lines that a name may take when it is too long for one.
  final int lines;
  final double nameSize, stateSize;
  final VoidCallback? onTap;

  TextStyle _style(double size, {double height = 1.34}) => large(size, name, weight: FontWeight.w700, height: height);
  static TextStyle _small(double size) => sans(size, color: Tone.second, height: 1.38);
  static double _mark(double name) => name * 0.6;
  double _stateWide(double size, TextScaler scaler) => widthOf(state, _small(size), scaler) + size * 0.88 + 2;

  /// The room that the mode takes behind the state.
  static double modeWide(String mode, double size, TextScaler scaler) => mode.isEmpty ? 0 : widthOf(mode, _small(size), scaler) + size * 1.24 + 1;

  /// How large both are, and whether the state stands beside the name. Side by side they shrink together, so that the name stays
  /// the larger one. A name that is too long for that gets the line for itself.
  _Look _look(double width, TextScaler scaler) {
    final chevron = onTap == null ? 0.0 : _mark(nameSize);
    if (!beside) {
      final least = nameSize * 0.62;
      if (lines > 1 && widthOf(name, _style(least), scaler) > width - chevron) return _Look(least, stateSize, 0, rows: 2);
      return _Look(sizeFor(name, width - chevron, nameSize, least, _style, scaler), stateSize, 0);
    }
    final all = widthOf(name, _style(nameSize), scaler) + chevron + _stateWide(stateSize, scaler) + stateSize * 0.8;
    final k = min(1.0, width / all * 0.99);
    if (k > 0.72) return _Look(nameSize * k, stateSize * k, 1);
    return _Look(sizeFor(name, width - chevron, nameSize * 0.64, nameSize * 0.5, _style, scaler), stateSize * 0.7, 0);
  }

  @override
  Widget build(BuildContext context) {
    final scaler = MediaQuery.textScalerOf(context), rtl = Directionality.of(context) == TextDirection.rtl, calm = Calm.of(context);
    return LayoutBuilder(
      builder: (context, box) => Press(
        onTap: onTap,
        label: [name, state, if (mode.isNotEmpty) mode].join(', '),
        align: Alignment.topCenter,
        builder: (context, t) => SizedBox(
          width: box.maxWidth,
          height: box.maxHeight,
          child: TweenAnimationBuilder(
            tween: _LookTween(_look(box.maxWidth, scaler)),
            duration: calm ? Duration.zero : const Duration(milliseconds: 420),
            curve: Motion.move,
            builder: (context, look, _) {
              final nameHigh = scaler.scale(look.name) * (0.24 + 1.1 * look.rows),
                  stateHigh = scaler.scale(look.state) * 1.38,
                  dotSize = look.state * 0.46,
                  mark = _mark(look.name);
              // Both stand in the middle of the first line when they stand side by side.
              final line = max(nameHigh, scaler.scale(nameSize) * 1.34 * look.up);
              // The state goes to the side first and up after that, around the name.
              final aside = 1 - pow(1 - look.up, 2.4).toDouble(), up = pow(look.up, 2.4).toDouble();
              final slack = max(0.0, box.maxWidth - _stateWide(look.state, scaler)) * aside;
              final color = t.lit || open ? Tone.accent : Tone.text;
              return Stack(
                clipBehavior: Clip.none,
                children: [
                  Positioned(
                    left: rtl ? null : 0,
                    right: rtl ? 0 : null,
                    top: (line - nameHigh) / 2,
                    height: nameHigh,
                    width: box.maxWidth,
                    child: Row(
                      children: [
                        Flexible(
                          child: TweenAnimationBuilder(
                            tween: ColorTween(end: color),
                            duration: Motion.quick,
                            builder: (context, c, _) => look.rows > 1.5
                                ? Even(
                                    name,
                                    style: _style(look.name, height: 1.2).copyWith(color: c),
                                    lines: 2,
                                    direction: directionOf(name),
                                  )
                                : Text(
                                    name,
                                    style: _style(look.name).copyWith(color: c),
                                    maxLines: 1,
                                    softWrap: false,
                                    overflow: TextOverflow.ellipsis,
                                    textDirection: directionOf(name),
                                  ),
                          ),
                        ),
                        if (onTap != null)
                          Padding(
                            padding: EdgeInsetsDirectional.only(start: mark * 0.3, top: look.name * 0.14),
                            child: AnimatedRotation(
                              turns: open ? 0.5 : 0,
                              duration: Motion.short,
                              child: GlyphView(Glyph.down, size: mark * 0.7, color: t.lit || open ? Tone.accent : Tone.off, weight: 2.1),
                            ),
                          ),
                      ],
                    ),
                  ),
                  Positioned(
                    left: rtl ? null : slack,
                    right: rtl ? slack : null,
                    top: (nameHigh + 1) * (1 - up) + (line - stateHigh) / 2 * up,
                    height: stateHigh,
                    child: Row(
                      children: [
                        _Dot(dotSize, dot),
                        SizedBox(width: look.state * 0.42),
                        AnimatedSwitcher(
                          duration: Motion.short,
                          // One after the other, because two words in one place cannot be read.
                          switchOutCurve: const Interval(0.6, 1),
                          switchInCurve: const Interval(0.4, 1),
                          layoutBuilder: (now, before) => Stack(
                            alignment: AlignmentDirectional.centerStart,
                            clipBehavior: Clip.none,
                            children: [
                              for (final b in before) Positioned(left: rtl ? null : 0, right: rtl ? 0 : null, child: b),
                              ?now,
                            ],
                          ),
                          child: Text(state, key: ValueKey(state), style: _small(look.state), maxLines: 1, softWrap: false),
                        ),
                        if (mode.isNotEmpty && _stateWide(look.state, scaler) + modeWide(mode, look.state, scaler) <= box.maxWidth) ...[
                          Container(width: 1, height: look.state * 0.86, margin: EdgeInsets.symmetric(horizontal: look.state * 0.62), color: Tone.off),
                          Text(mode, style: _small(look.state).copyWith(color: free ? Tone.accent : null), maxLines: 1, softWrap: false),
                        ],
                      ],
                    ),
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }
}

/// The sizes of the name and the state, how far the state has gone up beside the name, and the lines of the name.
class _Look {
  const _Look(this.name, this.state, this.up, {this.rows = 1});
  final double name, state, up, rows;
  @override
  bool operator ==(Object other) => other is _Look && other.name == name && other.state == state && other.up == up && other.rows == rows;
  @override
  int get hashCode => Object.hash(name, state, up, rows);
}

class _LookTween extends Tween<_Look> {
  _LookTween(_Look to) : super(end: to);
  @override
  _Look lerp(double t) {
    double mix(double a, double b) => a + (b - a) * t;
    final (a, b) = (begin!, end!);
    return _Look(mix(a.name, b.name), mix(a.state, b.state), mix(a.up, b.up), rows: mix(a.rows, b.rows));
  }
}

class _Dot extends StatelessWidget {
  const _Dot(this.size, this.color);
  final double size;
  final Color color;
  @override
  Widget build(BuildContext context) => AnimatedContainer(
    duration: Motion.short,
    width: size,
    height: size,
    decoration: BoxDecoration(
      shape: BoxShape.circle,
      color: color,
      boxShadow: [
        BoxShadow(
          color: color.withValues(alpha: color == Tone.off ? 0 : 0.75),
          blurRadius: size * 0.8,
        ),
      ],
    ),
  );
}

/// A piece of light that runs along a thin line while something is being done.
class BusyLine extends StatefulWidget {
  const BusyLine({super.key, required this.on});
  final bool on;
  @override
  State<BusyLine> createState() => _BusyLineState();
}

class _BusyLineState extends State<BusyLine> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1900));

  void _sync() => widget.on && !Calm.of(context) ? (_c.isAnimating ? null : _c.repeat()) : null;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(BusyLine old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AnimatedOpacity(
    opacity: widget.on ? 1 : 0,
    duration: Motion.short,
    onEnd: () {
      if (!widget.on) _c.stop();
    },
    child: RepaintBoundary(
      child: CustomPaint(size: Size.infinite, painter: _BusyPainter(_c, Directionality.of(context) == TextDirection.rtl, Calm.of(context))),
    ),
  );
}

class _BusyPainter extends CustomPainter {
  _BusyPainter(this.t, this.rtl, this.calm) : super(repaint: t);
  final Animation<double> t;
  final bool rtl, calm;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0x2EA8CCD8));
    final piece = size.width * 0.3;
    // It is slower in the middle than at the ends, like something that is carried.
    final x = calm ? (size.width - piece) / 2 : (size.width + piece) * Curves.easeInOut.transform(t.value) - piece;
    final r = Rect.fromLTWH(rtl ? size.width - x - piece : x, 0, piece, size.height).intersect(Offset.zero & size);
    if (r.width > 0) canvas.drawRect(r, Paint()..color = Tone.accent);
  }

  @override
  bool shouldRepaint(_BusyPainter old) => old.rtl != rtl || old.calm != calm;
}
