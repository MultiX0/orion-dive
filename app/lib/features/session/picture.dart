import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import '../../core/live.dart';
import '../../design/measure.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import 'lens.dart';
import 'marks.dart';

/// The other computer's screen with what Orion is about to touch. The picture, the pointer and the marks repaint alone.
class RemoteScreen extends StatelessWidget {
  const RemoteScreen({
    super.key,
    required this.live,
    required this.lens,
    required this.aspect,
    required this.radius,
    this.marks = true,
    this.lost = false,
    this.pointer = true,
    this.focused = false,
    this.why = '',
    this.size = 20,
  });
  final Live live;
  final Lens lens;
  final double aspect, radius;
  final bool marks, lost, pointer;

  /// The user's own hands are on it.
  final bool focused;

  /// Why there is no new picture, in letters of this size. The last one is old then, with everything that was on it.
  final String why;
  final double size;

  @override
  Widget build(BuildContext context) {
    final calm = Calm.of(context), old = why.isNotEmpty;
    return Stack(
      fit: StackFit.expand,
      children: [
        RepaintBoundary(child: CustomPaint(painter: _FramePainter(lens, aspect, radius, focused, old ? 17 * size : 0))),
        ClipRRect(
          clipper: _ScreenClip(lens, aspect, radius),
          child: Stack(
            fit: StackFit.expand,
            children: [
              ValueListenableBuilder(
                valueListenable: live.seen,
                builder: (context, seen, child) => AnimatedOpacity(opacity: seen ? 1 : 0, duration: Motion.long, curve: Curves.easeOut, child: child),
                child: RepaintBoundary(child: CustomPaint(painter: _PicturePainter(live.picture, lens, aspect))),
              ),
              ValueListenableBuilder(
                valueListenable: live.seen,
                builder: (context, seen, _) => seen || old ? const SizedBox() : const Center(child: _Waiting()),
              ),
              if (pointer && !old) RepaintBoundary(child: CustomPaint(painter: _PointerPainter(live.pointer, lens, aspect))),
              if (marks && !old) MarksLayer(marks: live.marks, pointer: live.pointer, lens: lens, aspect: aspect, calm: calm),
              IgnorePointer(
                child: ValueListenableBuilder(
                  valueListenable: live.seen,
                  builder: (context, seen, _) => AnimatedContainer(
                    duration: Motion.long,
                    color: Color(
                      seen && old
                          ? 0xE609090B
                          : lost
                          ? 0x9909090B
                          : 0x0009090B,
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
        IgnorePointer(
          child: _Why(why, size: size, aspect: aspect),
        ),
      ],
    );
  }
}

/// One calm line in the place of the picture. A screen that stands upright is too narrow for it, but there is room at its sides.
class _Why extends StatelessWidget {
  const _Why(this.text, {required this.size, required this.aspect});
  final String text;
  final double size, aspect;
  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final wide = (Lens.fit(box.biggest, aspect).width - 4 * size).clamp(13 * size, 36 * size).toDouble();
      return OverflowBox(
        maxWidth: max(wide, box.maxWidth),
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: SizedBox(
            width: wide,
            child: AnimatedSwitcher(
              duration: Motion.long,
              child: text.isEmpty
                  ? const SizedBox()
                  : Center(
                      key: ValueKey(text),
                      heightFactor: 1,
                      child: Semantics(
                        liveRegion: true,
                        child: Even(bound(text), style: sans(size, height: 1.5), align: TextAlign.center),
                      ),
                    ),
            ),
          ),
        ),
      );
    },
  );
}

/// The picture can be smaller than its place, so the round corners follow the picture.
class _ScreenClip extends CustomClipper<RRect> {
  _ScreenClip(this.lens, this.aspect, this.radius) : super(reclip: lens);
  final Lens lens;
  final double aspect, radius;
  @override
  RRect getClip(Size size) => RRect.fromRectAndRadius(lens.place(size, aspect).intersect(Offset.zero & size), Radius.circular(radius));
  @override
  bool shouldReclip(_ScreenClip old) => old.lens != lens || old.aspect != aspect || old.radius != radius;
}

class _Waiting extends StatefulWidget {
  const _Waiting();
  @override
  State<_Waiting> createState() => _WaitingState();
}

/// The star breathes until the first picture is here.
class _WaitingState extends State<_Waiting> with SingleTickerProviderStateMixin {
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
    child: const Star(34, color: Tone.accent),
  );
}

class _FramePainter extends CustomPainter {
  _FramePainter(this.lens, this.aspect, this.radius, this.focused, this.words) : super(repaint: lens);
  final Lens lens;

  /// What is written on it needs this width.
  final double aspect, radius, words;
  final bool focused;
  @override
  void paint(Canvas canvas, Size size) {
    if (radius <= 0 && !focused) return;
    final r = RRect.fromRectAndRadius(lens.place(size, aspect).intersect(Offset.zero & size), Radius.circular(radius));
    canvas.drawRRect(
      r.shift(Offset(0, size.shortestSide * 0.05)),
      Paint()
        ..color = const Color(0x8C000000)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, size.shortestSide * 0.07),
    );
    canvas.drawRRect(r, Paint()..color = const Color(0xFF0B0E13));
    if (r.width < words) return;
    canvas.drawRRect(
      r.inflate(focused ? 1 : 0.5),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = focused ? 2 : 1
        ..color = focused ? Tone.accent : Tone.frame,
    );
  }

  @override
  bool shouldRepaint(_FramePainter old) => old.lens != lens || old.aspect != aspect || old.radius != radius || old.focused != focused || old.words != words;
}

class _PicturePainter extends CustomPainter {
  _PicturePainter(this.picture, this.lens, this.aspect) : super(repaint: Listenable.merge([picture, lens]));
  final ValueNotifier<ui.Image?> picture;
  final Lens lens;
  final double aspect;
  @override
  void paint(Canvas canvas, Size size) {
    final image = picture.value;
    if (image == null) return;
    final to = lens.place(size, aspect);
    // The host sends the size that is asked for, so usually nothing is scaled. Much smaller needs the better filter.
    final quality = image.width > to.width * 2.5 ? FilterQuality.medium : FilterQuality.low;
    canvas.drawImageRect(image, Offset.zero & Size(image.width.toDouble(), image.height.toDouble()), to, Paint()..filterQuality = quality);
  }

  @override
  bool shouldRepaint(_PicturePainter old) => old.picture != picture || old.lens != lens || old.aspect != aspect;
}

/// The arrow of a pointer with its tip at the origin, in a field of 24.
Path arrowPath(double size) {
  final k = size / 24;
  return Path()
    ..moveTo(0, 0)
    ..lineTo(0, 18.6 * k)
    ..lineTo(4.4 * k, 14.5 * k)
    ..lineTo(7.4 * k, 21.4 * k)
    ..lineTo(10.6 * k, 20 * k)
    ..lineTo(7.7 * k, 13.3 * k)
    ..lineTo(13.6 * k, 13.1 * k)
    ..close();
}

class _PointerPainter extends CustomPainter {
  _PointerPainter(this.pointer, this.lens, this.aspect) : super(repaint: Listenable.merge([pointer, lens]));
  final ValueNotifier<Offset?> pointer;
  final Lens lens;
  final double aspect;
  @override
  void paint(Canvas canvas, Size size) {
    final p = pointer.value;
    if (p == null) return;
    final to = lens.place(size, aspect);
    canvas.translate(to.left + p.dx * to.width, to.top + p.dy * to.height);
    final arrow = arrowPath((to.width * 0.018).clamp(13, 26));
    canvas.drawPath(
      arrow,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeJoin = StrokeJoin.round
        ..strokeWidth = 2
        ..color = const Color(0xE6000000),
    );
    canvas.drawPath(arrow, Paint()..color = const Color(0xFFFFFFFF));
  }

  @override
  bool shouldRepaint(_PointerPainter old) => old.pointer != pointer || old.lens != lens || old.aspect != aspect;
}
