import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'signs.dart';
import 'tokens.dart';

/// Something that nobody does by mistake: the button has to be pulled to the other end. A screen reader and the keyboard press it.
class SlideTo extends StatefulWidget {
  const SlideTo(this.text, {super.key, required this.sign, required this.onDone, this.color = Tone.warm, this.focus, this.k = 1});
  final String text;
  final IconData sign;

  /// Null while it does not count yet. Then the button does not move.
  final VoidCallback? onDone;
  final Color color;
  final FocusNode? focus;
  final double k;

  @override
  State<SlideTo> createState() => _SlideToState();
}

class _SlideToState extends State<SlideTo> with TickerProviderStateMixin {
  /// From here on it counts, also when the finger stays on it.
  static const _enough = 0.85;

  /// How far the button is, from 0 to 1.
  late final AnimationController _c = AnimationController(vsync: this);
  late final AnimationController _hint = AnimationController(vsync: this, duration: const Duration(milliseconds: 2200));
  bool _done = false, _focus = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    Calm.of(context) ? _hint.stop() : _hint.repeat();
  }

  @override
  void dispose() {
    _c.dispose();
    _hint.dispose();
    super.dispose();
  }

  void _finish() {
    if (_done || widget.onDone == null) return;
    _done = true;
    HapticFeedback.heavyImpact();
    _c.animateTo(1, duration: Motion.quick, curve: Curves.easeOut).whenComplete(() {
      if (!mounted) return;
      if (widget.onDone != null) return widget.onDone!();
      // It does not count in this moment, because another window has come in front. The button goes back and can be pulled again.
      _done = false;
      _c.animateBack(0, duration: Motion.short, curve: Motion.enter);
    });
  }

  @override
  Widget build(BuildContext context) {
    final k = widget.k, rtl = Directionality.of(context) == TextDirection.rtl, ink = Color.lerp(widget.color, const Color(0xFF1A0803), 0.82)!;
    return Semantics(
      container: true,
      button: true,
      enabled: widget.onDone != null,
      label: widget.text,
      onTap: _finish,
      child: ExcludeSemantics(
        child: FocusableActionDetector(
          focusNode: widget.focus,
          onShowFocusHighlight: (on) => setState(() => _focus = on),
          actions: {ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) => _finish())},
          child: LayoutBuilder(
            builder: (context, box) {
              final way = box.maxWidth - 86 * k;
              return GestureDetector(
                behavior: HitTestBehavior.opaque,
                excludeFromSemantics: true,
                onHorizontalDragStart: (_) => _done ? null : HapticFeedback.selectionClick(),
                onHorizontalDragUpdate: (d) {
                  if (_done || widget.onDone == null) return;
                  _c.value += (rtl ? -1 : 1) * d.delta.dx / way;
                  if (_c.value >= _enough) _finish();
                },
                onHorizontalDragEnd: (_) => _done ? null : _c.animateBack(0, duration: Motion.short, curve: Motion.enter),
                onHorizontalDragCancel: () => _done ? null : _c.animateBack(0, duration: Motion.short, curve: Motion.enter),
                // A tap says what is wanted instead.
                onTap: () {
                  if (_done || _c.value > 0 || widget.onDone == null) return;
                  _c.animateTo(0.09, duration: const Duration(milliseconds: 140), curve: Curves.easeOut).whenComplete(() {
                    if (mounted && !_done) _c.animateBack(0, duration: const Duration(milliseconds: 300), curve: Curves.easeInOut);
                  });
                },
                child: Container(
                  height: 62 * k,
                  padding: EdgeInsets.all(5 * k),
                  foregroundDecoration: _focus
                      ? BoxDecoration(
                          border: Border.all(color: widget.color, width: 2),
                          borderRadius: BorderRadius.circular(31 * k),
                        )
                      : null,
                  decoration: BoxDecoration(color: Color.lerp(const Color(0xFF14171A), widget.color, 0.145), borderRadius: BorderRadius.circular(31 * k)),
                  child: AnimatedBuilder(
                    animation: _c,
                    builder: (context, _) => Stack(
                      children: [
                        PositionedDirectional(
                          start: 76 * k,
                          end: 0,
                          top: 0,
                          bottom: 0,
                          child: Opacity(
                            opacity: (1 - _c.value * 1.9).clamp(0, 1),
                            child: Row(
                              children: [
                                Expanded(
                                  child: Text(
                                    widget.text,
                                    textAlign: TextAlign.center,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: type(17 * k, widget.text, weight: FontWeight.w600, color: widget.color),
                                  ),
                                ),
                                _Way(_hint, color: widget.color, k: k),
                                SizedBox(width: 14 * k),
                              ],
                            ),
                          ),
                        ),
                        PositionedDirectional(
                          start: _c.value * way,
                          top: 0,
                          bottom: 0,
                          width: 76 * k,
                          child: DecoratedBox(
                            decoration: BoxDecoration(color: widget.color, borderRadius: BorderRadius.circular(26 * k)),
                            child: Icon(_c.value > 0.985 ? Signs.checkBold : widget.sign, size: 25 * k, color: ink),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ),
    );
  }
}

/// Two signs whose light runs in the direction in which the button is pulled.
class _Way extends StatelessWidget {
  const _Way(this.t, {required this.color, required this.k});
  final Animation<double> t;
  final Color color;
  final double k;
  @override
  Widget build(BuildContext context) => AnimatedBuilder(
    animation: t,
    builder: (context, _) => Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (var i = 0; i < 2; i++)
          Transform.translate(
            offset: Offset(i * (Directionality.of(context) == TextDirection.rtl ? 7 : -7) * k, 0),
            child: Icon(
              Signs.caretRightBold,
              size: 16 * k,
              color: color.withValues(alpha: _light(i)),
            ),
          ),
      ],
    ),
  );

  double _light(int i) {
    if (!t.isAnimating) return i == 0 ? 0.35 : 0.7;
    final at = (t.value * 2.2 - i * 0.22).clamp(0.0, 1.0);
    return 0.3 + 0.6 * Curves.easeInOut.transform(at < 0.5 ? at * 2 : 2 - at * 2);
  }
}
