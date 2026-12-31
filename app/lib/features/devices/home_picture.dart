import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/state.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../session/places.dart';
import 'dark_screen.dart';
import 'news.dart';

/// The screen of the computer at the top of home: alive, or its last picture in the dark, or only dark.
class HomePicture extends ConsumerWidget {
  const HomePicture({super.key, required this.id, required this.open, required this.lit, required this.waits, required this.sign, required this.k});
  final String id;

  /// It is the one that is open, so the picture that comes now is its own.
  final bool open;

  /// There is somebody. Otherwise the picture is old.
  final bool lit;

  /// Somebody is about to answer.
  final bool waits;

  /// Stands on a dark screen that never had a picture. Null when words stand there.
  final IconData? sign;
  final double k;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final live = ref.watch(liveProvider), still = ref.watch(stillProvider), radius = corner * k;
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: ListenableBuilder(
        // Not with every picture, only when there is one or none.
        listenable: live.seen,
        builder: (context, picture) {
          final old = still.id == id && still.image.value != null, seen = open && live.seen.value, some = seen || old;
          return Stack(
            fit: StackFit.expand,
            children: [
              CustomPaint(painter: _Dark(radius)),
              AnimatedSwitcher(
                duration: Motion.short,
                child: some
                    ? const SizedBox()
                    : waits
                    ? const Center(child: BreathingStar(34, color: Tone.accent))
                    : Center(
                        key: ValueKey(sign),
                        child: sign == null ? null : Icon(sign, size: 34 * k, color: Tone.second),
                      ),
              ),
              AnimatedOpacity(
                opacity: some ? 1 : 0,
                duration: Motion.long,
                curve: Curves.easeOut,
                child: RepaintBoundary(child: CustomPaint(painter: _Picture(open ? live.picture : null, still, id))),
              ),
              AnimatedContainer(duration: Motion.long, color: Color(some && !(lit && seen) ? 0xA609090B : 0x0009090B)),
              CustomPaint(painter: _Edge(radius, some)),
            ],
          );
        },
      ),
    );
  }
}

class _Dark extends CustomPainter {
  const _Dark(this.radius);
  final double radius;
  @override
  void paint(Canvas canvas, Size size) => paintDark(canvas, Offset.zero & size, radius);
  @override
  bool shouldRepaint(_Dark old) => old.radius != radius;
}

class _Picture extends CustomPainter {
  _Picture(this.live, this.still, this.id) : super(repaint: Listenable.merge([live, still.image]));
  final ValueNotifier<ui.Image?>? live;
  final Still still;
  final String id;
  @override
  void paint(Canvas canvas, Size size) {
    final image = live?.value ?? (still.id == id ? still.image.value : null);
    if (image == null) return;
    canvas.drawImageRect(image, Offset.zero & Size(image.width.toDouble(), image.height.toDouble()), Offset.zero & size, Paint()..filterQuality = FilterQuality.medium);
  }

  @override
  bool shouldRepaint(_Picture old) => old.live != live || old.still != still || old.id != id;
}

/// The thin line of light around every picture.
class _Edge extends CustomPainter {
  const _Edge(this.radius, this.bright);
  final double radius;
  final bool bright;
  @override
  void paint(Canvas canvas, Size size) {
    if (!bright) return;
    canvas.drawRRect(
      RRect.fromRectAndRadius((Offset.zero & size).deflate(0.35), Radius.circular(radius - 0.35)),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.7
        ..color = const Color(0x24FFFFFF),
    );
  }

  @override
  bool shouldRepaint(_Edge old) => old.radius != radius || old.bright != bright;
}
