import 'package:flutter/widgets.dart';

import 'measure.dart';
import 'tokens.dart';

/// A pane that takes its light from the ground under it, with a thin line of light on its upper edge.
class Glass extends StatelessWidget {
  const Glass({super.key, required this.child, this.color = Tone.low, this.radius = 22, this.edge = Tone.edge, this.padding = EdgeInsets.zero});
  final Widget child;
  final Color color, edge;
  final double radius;
  final EdgeInsetsGeometry padding;

  @override
  Widget build(BuildContext context) => TweenAnimationBuilder<Color?>(
    tween: ColorTween(end: color),
    duration: Motion.short,
    builder: (context, c, child) => CustomPaint(painter: _GlassPainter(c!, edge, radius), child: child),
    child: ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: Padding(padding: padding, child: child),
    ),
  );
}

class _GlassPainter extends CustomPainter {
  const _GlassPainter(this.color, this.edge, this.radius);
  final Color color, edge;
  final double radius;
  @override
  void paint(Canvas canvas, Size size) => _paintGlass(canvas, Offset.zero & size, color, edge, radius);

  @override
  bool shouldRepaint(_GlassPainter old) => old.color != color || old.edge != edge || old.radius != radius;
}

void _paintGlass(Canvas canvas, Rect rect, Color color, Color edge, double radius) {
  final r = RRect.fromRectAndRadius(rect, Radius.circular(radius));
  canvas.drawRRect(r, Paint()..color = color);
  if (edge.a == 0) return;
  canvas.drawPath(Path.combine(PathOperation.difference, Path()..addRRect(r), Path()..addRRect(r.shift(const Offset(0, 0.8)))), Paint()..color = edge);
}

/// The same pane under something that is not a box, such as a long list.
class GlassUnder extends Decoration {
  const GlassUnder({this.color = Tone.low, this.edge = Tone.edge, this.radius = 22});
  final Color color, edge;
  final double radius;
  @override
  BoxPainter createBoxPainter([VoidCallback? onChanged]) => _UnderPainter(this);
  @override
  bool operator ==(Object other) => other is GlassUnder && other.color == color && other.edge == edge && other.radius == radius;
  @override
  int get hashCode => Object.hash(color, edge, radius);
}

class _UnderPainter extends BoxPainter {
  _UnderPainter(this.glass);
  final GlassUnder glass;
  @override
  void paint(Canvas canvas, Offset offset, ImageConfiguration configuration) => _paintGlass(canvas, offset & configuration.size!, glass.color, glass.edge, glass.radius);
}

/// Rows that belong together, with a line between every two of them.
class Group extends StatelessWidget {
  const Group({super.key, required this.children, this.k = 1, this.from = 54, this.color = Tone.low});
  final List<Widget> children;
  final double k;

  /// Where the lines begin: under the first letter of the rows.
  final double from;
  final Color color;

  @override
  Widget build(BuildContext context) => Glass(
    color: color,
    radius: 22 * k,
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [for (final (i, child) in children.indexed) i == 0 ? child : _Parted(from: from, k: k, child: child)],
    ),
  );
}

/// A row with the line that parts it from the one over it. The line lies on the row and takes no room of its own, so rows of one height stand
/// at even distances.
class _Parted extends StatelessWidget {
  const _Parted({required this.from, required this.k, required this.child});
  final double from, k;
  final Widget child;
  @override
  Widget build(BuildContext context) => Stack(
    children: [
      child,
      PositionedDirectional(
        start: from * k,
        end: 16 * k,
        top: 0,
        height: 1,
        child: const IgnorePointer(child: ColoredBox(color: Tone.parting)),
      ),
    ],
  );
}

/// A group whose rows are built only when they come into sight.
class LongGroup extends StatelessWidget {
  const LongGroup({super.key, required this.count, required this.row, this.k = 1, this.from = 54});
  final int count;
  final Widget Function(BuildContext context, int i) row;
  final double k, from;

  @override
  Widget build(BuildContext context) => DecoratedSliver(
    decoration: GlassUnder(radius: 22 * k),
    sliver: SliverList.builder(
      itemCount: count,
      itemBuilder: (context, i) {
        final first = i == 0, last = i == count - 1, child = first ? row(context, i) : _Parted(from: from, k: k, child: row(context, i));
        if (!first && !last) return child;
        final round = Radius.circular(22 * k);
        return ClipRRect(
          borderRadius: BorderRadius.vertical(top: first ? round : Radius.zero, bottom: last ? round : Radius.zero),
          child: child,
        );
      },
    ),
  );
}

/// What a group is about, over it.
class Caption extends StatelessWidget {
  const Caption(this.text, {super.key, this.k = 1, this.top = 12});
  final String text;
  final double k, top;
  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.fromLTRB(8 * k, top * k, 8 * k, 8 * k),
    child: Semantics(
      header: true,
      child: Text(
        text,
        style: type(15 * k, text, color: Tone.second, height: 20 / 15),
      ),
    ),
  );
}

/// A sentence under a group.
class Footnote extends StatelessWidget {
  const Footnote(this.text, {super.key, this.k = 1, this.color = Tone.second, this.top = 10});
  final String text;
  final double k, top;
  final Color color;
  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.fromLTRB(8 * k, top * k, 8 * k, 0),
    child: Text(bound(text), style: small(k, text, color: color)),
  );
}
