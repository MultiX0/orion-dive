import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// The Orion star in a square of the given size, from the project's own drawing.
Path starPath(double size) {
  const p = [128.0, 2.0, 153.6, 102.4, 254.0, 128.0, 153.6, 153.6, 128.0, 254.0, 102.4, 153.6, 2.0, 128.0, 102.4, 102.4];
  final k = size / 256;
  final path = Path()..moveTo(p[0] * k, p[1] * k);
  for (var i = 2; i < p.length; i += 2) {
    path.lineTo(p[i] * k, p[i + 1] * k);
  }
  return path..close();
}

class Star extends StatelessWidget {
  const Star(this.size, {super.key, this.color = Tone.text, this.beat});
  final double size;
  final Color color;

  /// Grows a little with this value, from 0 to 1.
  final ValueNotifier<double>? beat;
  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: CustomPaint(size: Size.square(size), painter: _StarPainter(color, beat)),
  );
}

/// Somebody is about to answer.
class BreathingStar extends StatefulWidget {
  const BreathingStar(this.size, {super.key, this.color = Tone.text});
  final double size;
  final Color color;
  @override
  State<BreathingStar> createState() => _BreathingStarState();
}

class _BreathingStarState extends State<BreathingStar> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400));
  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    Calm.of(context) ? _c.value = 0.5 : _c.repeat(reverse: true);
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FadeTransition(
    opacity: _c.drive(CurveTween(curve: Curves.easeInOut)).drive(Tween(begin: 0.25, end: 0.8)),
    child: Star(widget.size, color: widget.color),
  );
}

class _StarPainter extends CustomPainter {
  _StarPainter(this.color, this.beat) : super(repaint: beat);
  final Color color;
  final ValueNotifier<double>? beat;
  @override
  void paint(Canvas canvas, Size size) {
    final k = 1 + 0.12 * (beat?.value ?? 0);
    canvas.translate(size.width / 2 * (1 - k), size.height / 2 * (1 - k));
    canvas.drawPath(starPath(size.width * k), Paint()..color = color);
  }

  @override
  bool shouldRepaint(_StarPainter old) => old.color != color || old.beat != beat;
}
