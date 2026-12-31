import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../words/direction.dart';
import 'glyphs.dart';
import 'tokens.dart';

/// How a control looks right now.
class Touch {
  const Touch({this.down = false, this.hover = false, this.focus = false});
  final bool down, hover, focus;

  /// The user is about to use it.
  bool get lit => hover || focus || down;
}

/// Takes the keyboard when it appears, or once the page on which it stands is the one in front. Flutter's own autofocus does nothing when
/// anything beside it already has the focus.
mixin Eager<T extends StatefulWidget> on State<T> {
  /// Null for something that waits until somebody comes to it.
  FocusNode? get first;
  bool _taken = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final node = _taken ? null : first;
    if (node == null || !(ModalRoute.isCurrentOf(context) ?? true)) return;
    _taken = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) node.requestFocus();
    });
  }
}

/// Something that can be pressed: by finger, mouse, keyboard or screen reader. Never smaller than 44 points.
class Press extends StatefulWidget {
  const Press({
    super.key,
    required this.builder,
    this.onTap,
    this.onHold,
    this.label,
    this.selected,
    this.toggled,
    this.autofocus = false,
    this.keeps = false,
    this.min = const Size(48, 48),
    this.focusNode,
    this.haptic = true,
    this.button = true,
    this.align = Alignment.center,
    this.fades = true,
  });
  final Widget Function(BuildContext context, Touch touch) builder;
  final VoidCallback? onTap;

  /// Down and up of a long press. When it is set, a short press is a tap and a long one is not. After a down there is always an up, also when
  /// the system takes the finger away or this widget goes.
  final ValueChanged<bool>? onHold;

  /// What a screen reader says. Without it the text inside is read.
  final String? label;
  final bool? selected, toggled;
  final bool autofocus, haptic, button;

  /// Pressed with a finger or the mouse it takes the keyboard too. Otherwise two entries of a list would be lit, this one and the one where
  /// the keyboard was before.
  final bool keeps;
  final Size min;
  final FocusNode? focusNode;
  final AlignmentGeometry align;

  /// It becomes paler under the finger. What answers in another way does not.
  final bool fades;

  @override
  State<Press> createState() => _PressState();
}

class _PressState extends State<Press> with Eager {
  bool _down = false, _hover = false, _focus = false;

  /// Who was told of a long press that has not ended yet.
  ValueChanged<bool>? _held;
  FocusNode? _own;
  @override
  FocusNode? get first => widget.autofocus ? _node : null;
  FocusNode? get _node => widget.focusNode ?? (widget.autofocus || widget.keeps ? _own ??= FocusNode() : _own);

  @override
  void didUpdateWidget(Press old) {
    super.didUpdateWidget(old);
    if (widget.onHold == null && old.onHold != null) _lose();
  }

  @override
  void dispose() {
    _lose();
    _own?.dispose();
    super.dispose();
  }

  void _hold(bool on) {
    _set(on);
    final told = on ? widget.onHold : _held;
    _held = on ? told : null;
    if (on) HapticFeedback.mediumImpact();
    told?.call(on);
  }

  /// The finger is still down, but nothing here feels it any more. While widgets are built nobody may be told, so it is said right after.
  void _lose() {
    _down = false;
    final told = _held;
    if (told == null) return;
    _held = null;
    scheduleMicrotask(() => told(false));
  }

  void _tap() {
    if (widget.onTap == null) return;
    if (widget.haptic) HapticFeedback.selectionClick();
    if (widget.keeps) _node?.requestFocus();
    widget.onTap!();
  }

  void _set(bool down) {
    if (_down != down && mounted) setState(() => _down = down);
  }

  @override
  Widget build(BuildContext context) {
    final on = widget.onTap != null || widget.onHold != null;
    final child = widget.builder(context, Touch(down: _down, hover: _hover && on, focus: _focus && on));
    return Semantics(
      button: widget.button && widget.toggled == null,
      enabled: on,
      label: widget.label,
      selected: widget.selected,
      toggled: widget.toggled,
      container: true,
      excludeSemantics: widget.label != null,
      onTap: on ? _tap : null,
      child: FocusableActionDetector(
        enabled: on,
        focusNode: _node,
        mouseCursor: on ? SystemMouseCursors.click : MouseCursor.defer,
        onShowHoverHighlight: (v) => setState(() => _hover = v),
        onShowFocusHighlight: (v) => setState(() => _focus = v),
        actions: {ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) => _tap())},
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          excludeFromSemantics: true,
          onTapDown: on ? (_) => _set(true) : null,
          onTapCancel: () => _set(false),
          onTapUp: on ? (_) => _set(false) : null,
          onTap: on ? _tap : null,
          onLongPressStart: widget.onHold == null ? null : (_) => _hold(true),
          onLongPressEnd: widget.onHold == null ? null : (_) => _hold(false),
          // Comes for every short press as well, when nobody has been told of anything.
          onLongPressCancel: widget.onHold == null ? null : () => _hold(false),
          child: ConstrainedBox(
            constraints: BoxConstraints(minWidth: widget.min.width, minHeight: widget.min.height),
            child: Align(
              alignment: widget.align,
              widthFactor: 1,
              heightFactor: 1,
              child: AnimatedOpacity(duration: _down ? Duration.zero : Motion.quick, opacity: _down && widget.fades ? 0.55 : 1, child: child),
            ),
          ),
        ),
      ),
    );
  }
}

/// A word that does something. Its line says that it can be pressed.
class Word extends StatelessWidget {
  const Word(
    this.text, {
    super.key,
    required this.onTap,
    this.size = 19,
    this.weight = FontWeight.w600,
    this.color = Tone.text,
    this.lined = true,
    this.autofocus = false,
    this.glyph,
    this.label,
    this.align = Alignment.center,
  });
  final String text;
  final VoidCallback? onTap;
  final double size;
  final FontWeight weight;
  final Color color;
  final bool lined, autofocus;
  final Glyph? glyph;
  final String? label;

  /// Where a short word stands in the area that can be pressed, for words at the edge of a column.
  final AlignmentGeometry align;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    autofocus: autofocus,
    label: label ?? text,
    align: align,
    builder: (context, t) {
      final c = onTap == null
          ? Tone.off
          : t.lit
          ? Tone.accent
          : color;
      final word = Text(
        text,
        style: large(size, text, weight: weight, color: c),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
      );
      final body = glyph == null
          ? word
          : Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                GlyphView(glyph!, size: size * 1.15, color: c),
                SizedBox(width: size * 0.45),
                Flexible(child: word),
              ],
            );
      return !lined
          ? body
          : IntrinsicWidth(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  body,
                  const SizedBox(height: 4),
                  Hairline(lit: t.lit),
                ],
              ),
            );
    },
  );
}

/// A sign that does something.
class Sign extends StatelessWidget {
  const Sign(
    this.glyph, {
    super.key,
    required this.label,
    required this.onTap,
    this.onHold,
    this.size = 26,
    this.color = Tone.text,
    this.selected,
    this.min = 52,
    this.align = Alignment.center,
    this.edged = false,
  });
  final Glyph glyph;
  final String label;
  final VoidCallback? onTap;
  final ValueChanged<bool>? onHold;
  final double size, min;
  final Color color;
  final bool? selected;
  final bool edged;

  /// Where the sign stands in the area that can be pressed, for signs at the edge of a column.
  final AlignmentGeometry align;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    onHold: onHold,
    label: label,
    toggled: selected,
    min: Size.square(min),
    align: align,
    builder: (context, t) => Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        // As much as the line takes under it, so that the sign itself is in the middle.
        const SizedBox(height: 6),
        GlyphView(glyph, size: size, color: onTap == null ? Tone.off : (t.lit ? Tone.accent : color), edged: edged),
        const SizedBox(height: 4),
        SizedBox(
          width: size,
          child: Hairline(lit: t.focus, dark: true),
        ),
      ],
    ),
  );
}

/// The thin line of this program. It gets bright when the thing above it is active.
class Hairline extends StatelessWidget {
  const Hairline({super.key, this.lit = false, this.dark = false, this.color = Tone.accent});
  final bool lit;

  /// Not to be seen until it is lit.
  final bool dark;
  final Color color;
  @override
  Widget build(BuildContext context) => SizedBox(
    height: 2,
    child: Align(
      alignment: Alignment.bottomCenter,
      child: AnimatedContainer(duration: Motion.quick, height: lit ? 2 : 1, color: lit ? color : (dark ? const Color(0x00A8CCD8) : Tone.line)),
    ),
  );
}

/// A text in its own direction, whatever the interface runs in, at the side where the interface begins. Too long texts end in dots.
class Named extends StatelessWidget {
  const Named(this.text, {super.key, required this.style, this.lines = 1, this.align, this.direction});
  final String text;
  final TextStyle style;
  final int lines;
  final TextAlign? align;

  /// For texts that always run one way, such as commands.
  final TextDirection? direction;
  @override
  Widget build(BuildContext context) => Text(
    text,
    style: style,
    maxLines: lines,
    overflow: TextOverflow.ellipsis,
    textDirection: direction ?? directionOf(text) ?? Directionality.of(context),
    textAlign: align ?? (Directionality.of(context) == TextDirection.rtl ? TextAlign.right : TextAlign.left),
  );
}

/// Comes in once, from a little lower, when it is first built.
class Rise extends StatefulWidget {
  const Rise({super.key, required this.child, this.after = Duration.zero, this.by = 14});
  final Widget child;
  final Duration after;
  final double by;
  @override
  State<Rise> createState() => _RiseState();
}

class _RiseState extends State<Rise> with SingleTickerProviderStateMixin {
  late final Duration _all = Motion.long + widget.after;
  late final AnimationController _c = AnimationController(vsync: this, duration: _all)..forward();
  late final Animation<double> _t = CurvedAnimation(
    parent: _c,
    curve: Interval(widget.after.inMicroseconds / _all.inMicroseconds, 1, curve: Motion.enter),
  );
  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final by = Calm.of(context) ? 0.0 : widget.by;
    return FadeTransition(
      opacity: _t,
      child: AnimatedBuilder(
        animation: _t,
        builder: (context, child) => Transform.translate(offset: Offset(0, (1 - _t.value) * by), child: child),
        child: widget.child,
      ),
    );
  }
}
