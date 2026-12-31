import 'package:flutter/widgets.dart';

/// Scrolls what is too long. An edge fades as long as something lies behind it, so that nobody takes a part for the whole.
class SoftScroll extends StatefulWidget {
  const SoftScroll({super.key, required this.child, this.edge = 30});
  final Widget child;
  final double edge;

  @override
  State<SoftScroll> createState() => _SoftScrollState();
}

class _SoftScrollState extends State<SoftScroll> {
  /// How much of each edge is faded, from 0 to 1.
  double _top = 0, _bottom = 0;

  bool _look(ScrollMetrics m) {
    final top = (m.extentBefore / widget.edge).clamp(0.0, 1.0), bottom = (m.extentAfter / widget.edge).clamp(0.0, 1.0);
    if (top == _top && bottom == _bottom) return false;
    setState(() {
      _top = top;
      _bottom = bottom;
    });
    return false;
  }

  @override
  Widget build(BuildContext context) => NotificationListener<ScrollMetricsNotification>(
    onNotification: (n) => _look(n.metrics),
    child: NotificationListener<ScrollUpdateNotification>(
      onNotification: (n) => _look(n.metrics),
      child: ShaderMask(
        blendMode: BlendMode.dstIn,
        shaderCallback: (r) {
          final part = r.height > 0 ? (widget.edge / r.height).clamp(0.0, 0.5) : 0.0;
          Color seen(double hidden) => Color.fromRGBO(255, 255, 255, 1 - hidden);
          return LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            colors: [seen(_top), seen(0), seen(0), seen(_bottom)],
            stops: [0, part, 1 - part, 1],
          ).createShader(Offset.zero & r.size);
        },
        child: SingleChildScrollView(child: widget.child),
      ),
    ),
  );
}
