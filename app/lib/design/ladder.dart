import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// A few steps from little to much on one line. The finger pulls the button and it falls into the nearest step.
class Ladder extends StatefulWidget {
  const Ladder({super.key, required this.names, required this.at, required this.label, required this.onPick, this.warm = -1, this.k = 1});
  final List<String> names;
  final int at;
  final String label;

  /// Null while it cannot be changed.
  final ValueChanged<int>? onPick;

  /// From this step on the line is warm. None by itself.
  final int warm;
  final double k;

  @override
  State<Ladder> createState() => _LadderState();
}

class _LadderState extends State<Ladder> with SingleTickerProviderStateMixin {
  /// Where the button is, counted in steps.
  late final AnimationController _c = AnimationController(vsync: this, lowerBound: 0, upperBound: (widget.names.length - 1).toDouble(), value: widget.at.toDouble());
  bool _pulls = false, _down = false;
  int _felt = -1;

  @override
  void didUpdateWidget(Ladder old) {
    super.didUpdateWidget(old);
    if (!_pulls) _fall(widget.at);
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  void _fall(int to) {
    if (_c.value == to && !_c.isAnimating) return;
    Calm.of(context) ? _c.value = to.toDouble() : _c.animateTo(to.toDouble(), duration: const Duration(milliseconds: 320), curve: const Cubic(0.25, 1.25, 0.5, 1));
  }

  double _stepAt(Offset p, double first, double step) {
    final x = Directionality.of(context) == TextDirection.rtl ? context.size!.width - p.dx : p.dx;
    return ((x - first) / step).clamp(0, widget.names.length - 1).toDouble();
  }

  void _pull(double to) {
    _c.value = to;
    final near = to.round();
    if (near == _felt) return;
    if (_felt >= 0) HapticFeedback.selectionClick();
    setState(() => _felt = near);
  }

  void _let() {
    if (!_pulls) return;
    final to = _felt;
    setState(() {
      _pulls = false;
      _down = false;
      _felt = -1;
    });
    _pick(to);
  }

  void _pick(int to) {
    if (to != widget.at) widget.onPick?.call(to);
    // It goes back by itself when the answer is no.
    _fall(to == widget.at || widget.onPick == null ? widget.at : to);
  }

  @override
  Widget build(BuildContext context) {
    final k = widget.k, n = widget.names.length, able = widget.onPick != null, near = _pulls ? _felt : widget.at;
    return Semantics(
      container: true,
      slider: true,
      enabled: able,
      label: widget.label,
      value: widget.names[widget.at],
      increasedValue: widget.at < n - 1 ? widget.names[widget.at + 1] : null,
      decreasedValue: widget.at > 0 ? widget.names[widget.at - 1] : null,
      onIncrease: able && widget.at < n - 1 ? () => _pick(widget.at + 1) : null,
      onDecrease: able && widget.at > 0 ? () => _pick(widget.at - 1) : null,
      child: ExcludeSemantics(
        child: FocusableActionDetector(
          enabled: able,
          shortcuts: const {
            SingleActivator(LogicalKeyboardKey.arrowLeft): _Go(-1),
            SingleActivator(LogicalKeyboardKey.arrowRight): _Go(1),
          },
          actions: {
            _Go: CallbackAction<_Go>(
              onInvoke: (go) {
                final to = widget.at + go.by * (Directionality.of(context) == TextDirection.rtl ? -1 : 1);
                if (to >= 0 && to < n) _pick(to);
                return null;
              },
            ),
          },
          child: LayoutBuilder(
            builder: (context, box) {
              final step = box.maxWidth / n, first = step / 2;
              return GestureDetector(
                behavior: HitTestBehavior.opaque,
                excludeFromSemantics: true,
                onTapUp: able ? (d) => _pick(_stepAt(d.localPosition, first, step).round()) : null,
                onHorizontalDragDown: able ? (_) => setState(() => _down = true) : null,
                onHorizontalDragStart: able
                    ? (d) {
                        _pulls = true;
                        _felt = widget.at;
                        _pull(_stepAt(d.localPosition, first, step));
                      }
                    : null,
                onHorizontalDragUpdate: able ? (d) => _pull(_stepAt(d.localPosition, first, step)) : null,
                onHorizontalDragEnd: able ? (_) => _let() : null,
                onHorizontalDragCancel: able ? () => setState(() => _down = false) : null,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    SizedBox(
                      height: 44 * k,
                      width: double.infinity,
                      child: CustomPaint(
                        painter: _LadderPainter(
                          _c,
                          n: n,
                          warm: widget.warm,
                          k: k,
                          down: _down || _pulls,
                          rtl: Directionality.of(context) == TextDirection.rtl,
                        ),
                      ),
                    ),
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        for (final (i, name) in widget.names.indexed)
                          Expanded(
                            child: Padding(
                              padding: EdgeInsets.symmetric(horizontal: 2 * k),
                              child: AnimatedDefaultTextStyle(
                                duration: Motion.quick,
                                style: type(
                                  13 * k,
                                  name,
                                  weight: i == near ? FontWeight.w600 : FontWeight.w500,
                                  color: i != near
                                      ? Tone.second
                                      : i >= widget.warm && widget.warm >= 0
                                      ? Tone.warm
                                      : Tone.text,
                                  height: 1.36,
                                ),
                                child: Text(name, textAlign: TextAlign.center, maxLines: 2),
                              ),
                            ),
                          ),
                      ],
                    ),
                  ],
                ),
              );
            },
          ),
        ),
      ),
    );
  }
}

class _Go extends Intent {
  const _Go(this.by);
  final int by;
}

class _LadderPainter extends CustomPainter {
  _LadderPainter(this.at, {required this.n, required this.warm, required this.k, required this.down, required this.rtl}) : super(repaint: at);
  final Animation<double> at;
  final int n, warm;
  final double k;
  final bool down, rtl;

  @override
  void paint(Canvas canvas, Size size) {
    if (rtl) {
      canvas.translate(size.width, 0);
      canvas.scale(-1, 1);
    }
    final step = size.width / n, y = size.height / 2;
    double x(double i) => step * (i + 0.5);
    final heat = warm < 0 ? 0.0 : (at.value - warm + 1).clamp(0.0, 1.0), light = Color.lerp(Tone.accent, Tone.warm, heat)!;
    RRect line(double to) => RRect.fromLTRBR(x(0) - 4 * k, y - 4 * k, to, y + 4 * k, Radius.circular(4 * k));
    canvas.drawRRect(line(x(n - 1) + 4 * k), Paint()..color = Tone.high);
    canvas.drawRRect(line(x(at.value)), Paint()..color = light);
    for (var i = 0; i < n; i++) {
      canvas.drawCircle(Offset(x(i.toDouble()), y), 2 * k, Paint()..color = i <= at.value ? const Color(0xFF0D1A20) : Tone.second);
    }
    final c = Offset(x(at.value), y), r = (down ? 18.5 : 16) * k;
    canvas.drawCircle(
      c.translate(0, 3 * k),
      r,
      Paint()
        ..color = const Color(0x73000000)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, 5 * k),
    );
    canvas.drawCircle(c, r, Paint()..color = Tone.text);
  }

  @override
  bool shouldRepaint(_LadderPainter old) => old.n != n || old.warm != warm || old.k != k || old.down != down || old.rtl != rtl;
}
