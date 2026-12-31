import 'dart:async';

import 'package:flutter/gestures.dart' show kPrimaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'glass.dart';
import 'press.dart';
import 'signs.dart';
import 'measure.dart';
import 'tokens.dart';

/// What the wide key of the bar is made of.
enum KeyLook {
  /// Something can be begun.
  quiet,

  /// The finger is on it, or it is on by itself.
  lit,

  /// It stands on the water of a voice.
  wet,

  /// Nothing more happens after it. Stop and No look like this, and nothing else does.
  white,
}

/// How high the lowest key of a page stands over the edge of the screen: a little over the line of the system.
double barLow(EdgeInsets safe, double k) => safe.bottom > 0 ? safe.bottom + 10 * k : 16 * k;

/// The one bar at the lower edge: a sign at the side and a wide key. What the key says and does changes, its place does not.
class TalkBar extends StatelessWidget {
  const TalkBar({super.key, required this.main, this.side, this.wet = false, this.k = 1});
  final Widget main;

  /// Left of the key, in Arabic right of it.
  final Widget? side;

  /// The water of a voice stands behind it.
  final bool wet;
  final double k;

  @override
  Widget build(BuildContext context) => Glass(
    color: wet ? const Color(0xFF14273A) : Tone.bar,
    radius: 32 * k,
    child: Padding(
      padding: EdgeInsets.all(6 * k),
      child: Row(
        children: [
          AnimatedSize(
            duration: Calm.of(context) ? Duration.zero : Motion.short,
            curve: Motion.enter,
            child: SizedBox(
              width: side == null ? 0 : 58 * k,
              height: 52 * k,
              child: AnimatedSwitcher(duration: Motion.quick, child: side ?? const SizedBox()),
            ),
          ),
          Expanded(child: main),
        ],
      ),
    ),
  );
}

/// The sign at the side of the bar.
class SideKey extends StatelessWidget {
  const SideKey(
    this.sign, {
    super.key,
    required this.label,
    required this.onTap,
    this.onHold,
    this.toggled,
    this.color = const Color(0xFFD4D4DA),
    this.size = 25,
    this.k = 1,
  });
  final IconData sign;
  final String label;
  final VoidCallback? onTap;

  /// The finger stays on it, as on the wide key.
  final ValueChanged<bool>? onHold;
  final bool? toggled;
  final Color color;
  final double size, k;

  @override
  Widget build(BuildContext context) {
    Widget icon({required bool lit}) => Icon(sign, size: size * k, color: onTap == null ? Tone.off : (lit ? Tone.accent : color));
    if (onHold == null) {
      return Press(
        onTap: onTap,
        label: label,
        toggled: toggled,
        min: Size(58 * k, 52 * k),
        builder: (context, t) => icon(lit: t.lit),
      );
    }
    return _Grip(
      onTap: onTap,
      onHold: onHold,
      label: label,
      toggled: toggled,
      builder: (context, g) => AnimatedContainer(
        duration: Motion.quick,
        width: 58 * k,
        height: 52 * k,
        alignment: Alignment.center,
        decoration: BoxDecoration(color: g.down || g.focus ? Tone.mid : const Color(0x00BED8E8), borderRadius: BorderRadius.circular(26 * k)),
        child: icon(lit: g.down || g.focus),
      ),
    );
  }
}

/// How a finger or the keyboard is on something that can be held. `off` when it would throw away what was said.
typedef _Hold = ({bool down, bool off, bool focus});

/// Something that can be pressed and held. With `onHold` it answers the moment it is touched: nobody waits for a program before he speaks.
class _Grip extends StatefulWidget {
  const _Grip({
    required this.builder,
    required this.label,
    this.onTap,
    this.onHold,
    this.onAway,
    this.away = 0,
    this.atOnce = false,
    this.autofocus = false,
    this.focus,
    this.toggled,
  });
  final Widget Function(BuildContext context, _Hold hold) builder;
  final String label;
  final VoidCallback? onTap;
  final ValueChanged<bool>? onHold;
  final VoidCallback? onAway;
  final double away;
  final bool atOnce, autofocus;
  final FocusNode? focus;
  final bool? toggled;

  @override
  State<_Grip> createState() => _GripState();
}

class _GripState extends State<_Grip> with Eager {
  /// A finger that stays this long wants to be heard as long as it stays. A shorter touch is a tap.
  static const _long = Duration(milliseconds: 260);

  /// The finger that has just let go of the key before must not press this one.
  static const _rest = Duration(milliseconds: 250);

  /// What stood on the key when the finger came down.
  String _began = '';

  FocusNode? _own;
  FocusNode get _node => widget.focus ?? (_own ??= FocusNode());
  int? _finger;
  Duration _since = Duration.zero;
  ValueChanged<bool>? _told;
  Timer? _rests;
  bool _down = false, _focus = false, _off = false;

  @override
  FocusNode? get first => widget.autofocus ? _node : null;

  @override
  void didUpdateWidget(_Grip old) {
    super.didUpdateWidget(old);
    // It is another key now. Whoever touches it in this moment means the one before.
    if (widget.label == old.label || widget.onHold != null && old.onHold != null) return;
    _rests?.cancel();
    _rests = Timer(_rest, () => _rests = null);
  }

  @override
  void dispose() {
    final told = _told;
    _told = null;
    _rests?.cancel();
    if (told != null) WidgetsBinding.instance.addPostFrameCallback((_) => told(false));
    _own?.dispose();
    super.dispose();
  }

  void _press(PointerDownEvent e) {
    if (_finger != null || _rests != null || e.buttons & kPrimaryButton == 0) return;
    _finger = e.pointer;
    _since = e.timeStamp;
    _began = widget.label;
    setState(() {
      _down = true;
      _off = false;
    });
    if (widget.atOnce) return _act();
    if (widget.onHold == null) return;
    HapticFeedback.mediumImpact();
    _told = widget.onHold;
    _told!(true);
  }

  bool _over(Offset p) {
    if (widget.away <= 0) return false;
    final w = context.size!.width, x = Directionality.of(context) == TextDirection.rtl ? p.dx - w : -p.dx;
    return x > widget.away;
  }

  void _move(PointerMoveEvent e) {
    if (e.pointer != _finger || widget.onAway == null || !mounted) return;
    final off = _over(e.localPosition);
    if (off == _off) return;
    HapticFeedback.selectionClick();
    setState(() => _off = off);
  }

  void _lift(PointerEvent e) {
    if (e.pointer != _finger || !mounted) return;
    _finger = null;
    final told = _told, off = _off, inside = (Offset.zero & context.size!).inflate(24).contains(e.localPosition), short = e.timeStamp - _since < _long;
    _told = null;
    setState(() => _down = _off = false);
    // It has done what it does already, or another key has come under the finger. What the finger has begun ends, and it begins nothing new.
    final other = told == null ? widget.label != _began : widget.onHold == null;
    if (e is PointerCancelEvent || widget.atOnce || other) return told?.call(false);
    if (off && told != null) return widget.onAway != null ? widget.onAway!() : told(false);
    told?.call(false);
    if (inside && widget.onTap != null && (told == null || short)) {
      if (told == null) HapticFeedback.lightImpact();
      widget.onTap!();
    }
  }

  void _act() {
    if (widget.onTap == null || _rests != null) return;
    widget.atOnce ? HapticFeedback.mediumImpact() : HapticFeedback.lightImpact();
    widget.onTap!();
  }

  @override
  Widget build(BuildContext context) {
    final able = widget.onTap != null || widget.onHold != null;
    return Semantics(
      container: true,
      button: widget.toggled == null,
      toggled: widget.toggled,
      enabled: able,
      label: widget.label,
      onTap: able ? _act : null,
      child: ExcludeSemantics(
        child: FocusableActionDetector(
          enabled: able,
          focusNode: _node,
          mouseCursor: able ? SystemMouseCursors.click : MouseCursor.defer,
          onShowFocusHighlight: (on) => setState(() => _focus = on),
          actions: {ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) => _act())},
          child: Listener(
            behavior: HitTestBehavior.opaque,
            onPointerDown: able ? _press : null,
            onPointerMove: _move,
            onPointerUp: _lift,
            onPointerCancel: _lift,
            // The page around it must not take the finger away, and a long press is not a scroll.
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              excludeFromSemantics: true,
              onTap: able ? () {} : null,
              onVerticalDragStart: widget.onHold == null ? null : (_) {},
              onHorizontalDragStart: widget.onHold == null ? null : (_) {},
              child: widget.builder(context, (down: _down, off: _off, focus: _focus)),
            ),
          ),
        ),
      ),
    );
  }
}

/// The wide key.
class WideKey extends StatelessWidget {
  const WideKey(
    this.text, {
    super.key,
    this.sign,
    this.look = KeyLook.quiet,
    this.onTap,
    this.onHold,
    this.onAway,
    this.away = 0,
    this.atOnce = false,
    this.k = 1,
    this.label,
    this.high = 52,
    this.autofocus = false,
    this.focus,
  });
  final String text;
  final IconData? sign;
  final KeyLook look;
  final VoidCallback? onTap;

  /// The finger is on it, or has left it. After a down there is always an up.
  final ValueChanged<bool>? onHold;

  /// The finger was lifted over the sign at the side. What was said is thrown away, and `onHold` hears nothing more.
  final VoidCallback? onAway;

  /// From here on, counted from the leading edge of the key outwards, the finger is over the sign at the side. 0 for none.
  final double away;

  /// It acts when it is touched, and not only when the finger goes up. Nobody who wants to stop something waits for that.
  final bool atOnce;
  final double k, high;
  final String? label;
  final bool autofocus;
  final FocusNode? focus;

  @override
  Widget build(BuildContext context) =>
      _Grip(label: label ?? text, onTap: onTap, onHold: onHold, onAway: onAway, away: away, atOnce: atOnce, autofocus: autofocus, focus: focus, builder: _face);

  /// How wide a white key with a sign has to be for its words.
  static double whiteFor(BuildContext context, String text, double k) =>
      57 * k + 2 + widthOf(text, type(19 * k, text, weight: FontWeight.w600, height: 1.3), MediaQuery.textScalerOf(context)).ceilToDouble();

  Widget _face(BuildContext context, _Hold hold) {
    final able = onTap != null || onHold != null, white = look == KeyLook.white;
    final (ground, ink) = switch (look) {
      _ when !able => (const Color(0xFF202529), Tone.off),
      KeyLook.quiet => (const Color(0xFF27363E), const Color(0xFFD6EAF1)),
      KeyLook.lit => (hold.off ? const Color(0xFF4B5A62) : Tone.accent, Tone.ink),
      KeyLook.wet => (const Color(0xFF264A63), const Color(0xFFE2F1F6)),
      KeyLook.white => (Tone.text, const Color(0xFF0C0D0F)),
    };
    final pressed = hold.down && onHold == null, size = (white ? 19 : 17) * k;
    return AnimatedScale(
      scale: pressed && !Calm.of(context) ? 0.985 : 1,
      duration: pressed ? Duration.zero : Motion.quick,
      child: AnimatedContainer(
        duration: Motion.quick,
        height: high * k,
        alignment: Alignment.center,
        padding: EdgeInsets.symmetric(horizontal: 14 * k),
        foregroundDecoration: hold.focus
            ? BoxDecoration(
                border: Border.all(color: white ? Tone.accent : Tone.text, width: 2.5 * k),
                borderRadius: BorderRadius.circular(high * k / 2),
              )
            : null,
        decoration: BoxDecoration(color: pressed ? Color.lerp(ground, white ? Tone.ground : Tone.text, 0.12) : ground, borderRadius: BorderRadius.circular(high * k / 2)),
        child: AnimatedSwitcher(
          duration: Motion.quick,
          child: Row(
            key: ValueKey((text, sign)),
            mainAxisSize: MainAxisSize.min,
            children: [
              if (sign != null) ...[Icon(sign, size: (white ? 20 : (look == KeyLook.lit ? 22 : 21)) * k, color: ink), SizedBox(width: 9 * k)],
              Flexible(
                child: Text(
                  text,
                  style: type(size, text, weight: FontWeight.w600, color: ink, height: 1.3),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// The white key of a question, wider and higher than the ones in the bar. It means that nothing happens.
class WhiteKey extends StatelessWidget {
  const WhiteKey(this.text, {super.key, required this.onTap, this.k = 1, this.autofocus = false, this.focus});
  final String text;
  final VoidCallback? onTap;
  final double k;
  final bool autofocus;
  final FocusNode? focus;
  @override
  Widget build(BuildContext context) => WideKey(text, look: KeyLook.white, onTap: onTap, k: k, high: 64, autofocus: autofocus, focus: focus);
}

/// The sign of the microphone, as it stands on the keys.
const mic = Signs.microphoneFill;
