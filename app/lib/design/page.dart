import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'light.dart';
import 'room.dart';
import 'tokens.dart';
import 'waves.dart';

/// Where the waves of the one background stand. The screen in front says it.
final tideProvider = Provider<ValueNotifier<Tide>>((ref) {
  final tide = ValueNotifier(const Tide(strength: 0));
  ref.onDispose(tide.dispose);
  return tide;
});

/// Moves the waves for as long as this screen is the one in front.
class TideHere extends ConsumerWidget {
  const TideHere(this.tide, {super.key, required this.child});
  final Tide tide;
  final Widget child;
  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final to = ref.read(tideProvider);
    if (Fresh.frontOf(context)) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (context.mounted) to.value = tide;
      });
    }
    return child;
  }
}

/// What lights the wall of a phone. The screen in front says it.
final lampProvider = Provider<Lamps>((ref) {
  final lamps = Lamps();
  ref.onDispose(lamps.dispose);
  return lamps;
});

/// Lights the wall for as long as this screen is the one in front. Without a lamp, or behind another screen, it gives the light back.
class LampHere extends ConsumerStatefulWidget {
  const LampHere(this.lamp, {super.key, required this.child});
  final Lamp? lamp;
  final Widget child;
  @override
  ConsumerState<LampHere> createState() => _LampHereState();
}

class _LampHereState extends ConsumerState<LampHere> {
  late final Lamps _lamps;

  @override
  void initState() {
    super.initState();
    _lamps = ref.read(lampProvider);
  }

  void _say() {
    final front = Fresh.frontOf(context);
    // While widgets are built nobody may be told.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      final lamp = widget.lamp;
      front && lamp != null ? _lamps.hold(this, lamp) : _lamps.release(this);
    });
  }

  @override
  void dispose() {
    final lamps = _lamps;
    WidgetsBinding.instance.addPostFrameCallback((_) => lamps.release(this));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    _say();
    return widget.child;
  }
}

/// What comes in the place of something else that may still be fading out. The keyboard belongs to it at once: something that asks for
/// the focus gets it only as long as nothing else around has it.
class Fresh extends StatelessWidget {
  const Fresh({super.key, this.goes = false, required this.child});

  /// Something else has already taken its place, and it is on its way out.
  final bool goes;
  final Widget child;

  /// Nothing lies over this screen and nothing comes in its place, so the ground is its own.
  static bool frontOf(BuildContext context) =>
      !(context.dependOnInheritedWidgetOfExactType<_Goes>()?.goes ?? false) && (ModalRoute.isCurrentOf(context) ?? true);

  @override
  Widget build(BuildContext context) => _Goes(goes: goes, child: FocusScope(child: child));
}

class _Goes extends InheritedWidget {
  const _Goes({required this.goes, required super.child});
  final bool goes;
  @override
  bool updateShouldNotify(_Goes old) => old.goes != goes;
}

/// One screen goes out before the next one comes in. Both stand on the same ground, so nothing slides.
class Through extends PageTransitionsBuilder {
  const Through();
  @override
  Duration get transitionDuration => const Duration(milliseconds: 340);
  @override
  Duration get reverseTransitionDuration => const Duration(milliseconds: 300);

  @override
  Widget buildTransitions<T>(PageRoute<T> route, BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation, Widget child) {
    if (Navigator.of(context).userGestureInProgress) {
      // A finger takes the page in front away, and the one behind it comes as far as the finger has gone.
      if (!secondaryAnimation.isDismissed) return Opacity(opacity: 1 - secondaryAnimation.value, child: child);
      final gone = 1 - animation.value, side = Directionality.of(context) == TextDirection.rtl ? -1 : 1;
      return FractionalTranslation(
        translation: Offset(Calm.of(context) ? 0 : gone * side, 0),
        child: Opacity(opacity: (1 - 1.4 * gone).clamp(0, 1).toDouble(), child: child),
      );
    }
    final come = CurvedAnimation(
      parent: animation,
      curve: const Interval(0.25, 1, curve: Motion.enter),
      reverseCurve: const Interval(0.45, 1, curve: Curves.easeIn),
    );
    final go = CurvedAnimation(
      parent: secondaryAnimation,
      curve: const Interval(0, 0.35, curve: Curves.easeOut),
      reverseCurve: const Interval(0, 0.7, curve: Curves.easeInCubic),
    );
    final page = FadeTransition(
      opacity: come,
      child: FadeTransition(opacity: ReverseAnimation(go), child: child),
    );
    if (Calm.of(context)) return page;
    return AnimatedBuilder(
      animation: come,
      builder: (context, child) => Transform.translate(offset: Offset(0, 12 * (1 - come.value)), child: child),
      child: page,
    );
  }
}

/// The screen itself is its argument, so that somebody who closes pages sees which ones are open.
Route<T> route<T>(Widget screen) => _Page<T>(
  builder: (_) => _FromTheEdge(child: screen),
  settings: RouteSettings(arguments: screen),
);

/// A page that a finger can take away.
class _Page<T> extends MaterialPageRoute<T> {
  _Page({required super.builder, super.settings});

  void take() => navigator!.didStartUserGesture();
  void move(double by) => controller!.value -= by;

  /// It goes on with the finger's own speed, in widths of the page a second.
  void let(double speed) {
    final c = controller!, nav = navigator!, goes = speed.abs() > 0.8 ? speed > 0 : c.value < 0.55;
    if (goes && isCurrent) {
      nav.pop();
      if (c.isAnimating) c.animateBack(0, duration: Motion.short, curve: Motion.enter);
    } else {
      c.animateTo(1, duration: Motion.short, curve: Motion.enter);
    }
    if (!c.isAnimating) return nav.didStopUserGesture();
    void ended(AnimationStatus _) {
      nav.didStopUserGesture();
      c.removeStatusListener(ended);
    }

    c.addStatusListener(ended);
  }
}

/// On a phone the finger goes back from the edge where a page begins. Where the system does that itself, it takes the edge for itself.
class _FromTheEdge extends StatefulWidget {
  const _FromTheEdge({required this.child});
  final Widget child;
  @override
  State<_FromTheEdge> createState() => _FromTheEdgeState();
}

class _FromTheEdgeState extends State<_FromTheEdge> {
  _Page<Object?>? _taken;

  double _part(double dx) => (Directionality.of(context) == TextDirection.rtl ? -dx : dx) / context.size!.width;

  void _let(double dx) {
    _taken?.let(_part(dx));
    _taken = null;
  }

  @override
  void dispose() {
    // It went for another reason while the finger was on it.
    final taken = _taken;
    if (taken != null) WidgetsBinding.instance.addPostFrameCallback((_) => taken.navigator?.didStopUserGesture());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final edges = MediaQuery.systemGestureInsetsOf(context), system = edges.left > 0 || edges.right > 0;
    return Stack(
      fit: StackFit.passthrough,
      children: [
        widget.child,
        if (!system && shapeOf(MediaQuery.sizeOf(context)) == Shape.upright)
          PositionedDirectional(
            start: 0,
            top: 0,
            bottom: 0,
            width: 20,
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              excludeFromSemantics: true,
              onHorizontalDragStart: (_) {
                final page = ModalRoute.of(context);
                if (page is! _Page || !page.popGestureEnabled) return;
                _taken = page..take();
              },
              onHorizontalDragUpdate: (e) => _taken?.move(_part(e.primaryDelta!)),
              onHorizontalDragEnd: (e) => _let(e.velocity.pixelsPerSecond.dx),
              onHorizontalDragCancel: () => _let(0),
            ),
          ),
      ],
    );
  }
}

/// Opens a screen in front of this one.
Future<T?> show<T>(BuildContext context, Widget screen) => Navigator.of(context).push(route<T>(screen));
