import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// A part of a screen with a place of its own. It glides when the place changes, and fades in and out when it comes or goes.
class Slot extends StatefulWidget {
  const Slot({super.key, required this.at, required this.child, this.jump = false, this.shy = false, this.rise = 10, this.curve = Motion.move});

  /// Null when it is not to be seen.
  final Rect? at;
  final Widget child;

  /// The window itself changes its size, so everything has to follow at once.
  final bool jump;

  /// It takes no finger before it can be seen. The second tap of a double one was meant for what stood here until then.
  final bool shy;
  final double rise;
  final Curve curve;

  @override
  State<Slot> createState() => _SlotState();
}

class _SlotState extends State<Slot> with TickerProviderStateMixin {
  late final AnimationController _glide = AnimationController(vsync: this, duration: const Duration(milliseconds: 420), value: 1);
  late final AnimationController _light = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 450),
    reverseDuration: const Duration(milliseconds: 130),
    value: widget.at == null ? 0 : 1,
  );
  // What was in this place goes first, so that two texts never lie on each other.
  late final Animation<double> _seen = CurvedAnimation(
    parent: _light,
    curve: const Interval(0.2, 1, curve: Motion.enter),
    reverseCurve: Curves.easeOut,
  );
  Rect? _from, _to;
  late Widget _child = widget.child;

  @override
  void initState() {
    super.initState();
    _to = _from = widget.at;
    _light.addStatusListener((s) {
      if (s == AnimationStatus.dismissed) setState(() {});
    });
  }

  Rect? get _now => _to == null ? null : Rect.lerp(_from, _to, widget.curve.transform(_glide.value));

  @override
  void didUpdateWidget(Slot old) {
    super.didUpdateWidget(old);
    final at = widget.at;
    if (at == null) {
      _light.reverse();
      return;
    }
    _child = widget.child;
    if (at != _to) {
      final hidden = _light.value < 0.02;
      _from = hidden || widget.jump || Calm.of(context) ? at : _now ?? at;
      _to = at;
      _from == at ? _glide.value = 1 : _glide.forward(from: 0);
    }
    _light.forward();
  }

  @override
  void dispose() {
    _glide.dispose();
    _light.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final here = widget.at != null, calm = Calm.of(context);
    if (!here && _light.isDismissed || _to == null) return const Positioned(left: 0, top: 0, width: 0, height: 0, child: SizedBox());
    return AnimatedBuilder(
      animation: Listenable.merge([_glide, _light]),
      child: ExcludeSemantics(
        excluding: !here,
        child: ExcludeFocus(excluding: !here, child: _child),
      ),
      builder: (context, child) => Positioned.fromRect(
        rect: _now!.shift(Offset(0, here && !calm ? (1 - _seen.value) * widget.rise : 0)),
        child: IgnorePointer(
          ignoring: !here || widget.shy && _light.value < 0.65,
          child: FadeTransition(opacity: _seen, child: child),
        ),
      ),
    );
  }
}
