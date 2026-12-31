import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'bar.dart';
import 'tokens.dart';

/// Something that comes up from the lower edge and lies over the page. It is as high as what is in it, and never higher than `most`. Then
/// the middle of it scrolls, and `foot` stays where the thumb is.
class Sheet extends StatefulWidget {
  const Sheet({super.key, required this.child, required this.most, this.foot, this.onClose, this.label, this.k = 1, this.color = Tone.sheet});
  final Widget child;
  final Widget? foot;
  final double most, k;

  /// It was pulled down. Null when it can only be answered.
  final VoidCallback? onClose;
  final String? label;
  final Color color;

  @override
  State<Sheet> createState() => _SheetState();
}

class _SheetState extends State<Sheet> with SingleTickerProviderStateMixin {
  /// How far it has been pulled down, in points.
  late final AnimationController _pull = AnimationController.unbounded(vsync: this, value: 0);
  final _scroll = ScrollController();

  @override
  void dispose() {
    _pull.dispose();
    _scroll.dispose();
    super.dispose();
  }

  void _by(double dy) => _pull.value = max(widget.onClose == null ? -6 : 0, _pull.value + (widget.onClose == null ? dy * 0.2 : dy));

  void _let(double speed) {
    if (widget.onClose != null && (_pull.value > 110 * widget.k || _pull.value > 24 * widget.k && speed > 700)) {
      HapticFeedback.lightImpact();
      return widget.onClose!();
    }
    _pull.animateTo(0, duration: Calm.of(context) ? Duration.zero : Motion.short, curve: Motion.enter);
  }

  @override
  Widget build(BuildContext context) {
    final k = widget.k, safe = MediaQuery.viewPaddingOf(context);
    return AnimatedBuilder(
      animation: _pull,
      builder: (context, child) => Transform.translate(offset: Offset(0, _pull.value), child: child),
      child: Semantics(
        container: true,
        scopesRoute: true,
        namesRoute: widget.label != null,
        explicitChildNodes: true,
        label: widget.label,
        onDismiss: widget.onClose,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          excludeFromSemantics: true,
          onTap: () {},
          onVerticalDragUpdate: (d) => _by(d.delta.dy),
          onVerticalDragEnd: (d) => _let(d.primaryVelocity ?? 0),
          onVerticalDragCancel: () => _let(0),
          child: CustomPaint(
            painter: _SheetPainter(widget.color, 28 * k),
            child: ConstrainedBox(
              constraints: BoxConstraints(maxHeight: widget.most),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  SizedBox(
                    height: 22 * k,
                    child: Center(
                      child: Container(
                        width: 36 * k,
                        height: 5 * k,
                        decoration: BoxDecoration(color: const Color(0x3DF4F4F5), borderRadius: BorderRadius.circular(3 * k)),
                      ),
                    ),
                  ),
                  Flexible(
                    child: NotificationListener<OverscrollNotification>(
                      // Pulled further down at its beginning, the whole sheet comes along.
                      onNotification: (n) {
                        if (n.dragDetails != null && n.overscroll < 0) _by(-n.overscroll);
                        return false;
                      },
                      child: NotificationListener<ScrollEndNotification>(
                        onNotification: (n) {
                          if (_pull.value > 0) _let(n.dragDetails?.primaryVelocity ?? 0);
                          return false;
                        },
                        child: SingleChildScrollView(
                          controller: _scroll,
                          physics: const ClampingScrollPhysics(),
                          padding: EdgeInsets.only(bottom: widget.foot == null ? max(safe.bottom, 12 * k) + 12 * k : 6 * k),
                          child: widget.child,
                        ),
                      ),
                    ),
                  ),
                  if (widget.foot != null)
                    Padding(
                      padding: EdgeInsets.fromLTRB(12 * k, 8 * k, 12 * k, barLow(safe, k)),
                      child: widget.foot,
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _SheetPainter extends CustomPainter {
  const _SheetPainter(this.color, this.radius);
  final Color color;
  final double radius;
  @override
  void paint(Canvas canvas, Size size) {
    // Lower than the screen, so that nothing is seen under it while it springs.
    final r = RRect.fromLTRBAndCorners(0, 0, size.width, size.height + 60, topLeft: Radius.circular(radius), topRight: Radius.circular(radius));
    canvas.drawRRect(
      r.shift(const Offset(0, -8)),
      Paint()
        ..color = const Color(0x8C000000)
        ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 26),
    );
    canvas.drawRRect(r, Paint()..color = color);
    canvas.drawPath(Path.combine(PathOperation.difference, Path()..addRRect(r), Path()..addRRect(r.shift(const Offset(0, 1)))), Paint()..color = const Color(0x12FFFFFF));
  }

  @override
  bool shouldRepaint(_SheetPainter old) => old.color != color || old.radius != radius;
}
