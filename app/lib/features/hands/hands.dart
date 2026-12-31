import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../core/command.dart';
import '../../design/glyphs.dart';
import '../../design/press.dart';
import '../../design/measure.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../session/lens.dart';
import 'keys.dart';
import 'touchpad.dart';

/// Lies over the picture while the user works on the other computer with his own hands. Everything that arrives here goes there.
class HandPad extends StatefulWidget {
  const HandPad({
    super.key,
    required this.lens,
    required this.keys,
    required this.send,
    required this.remoteWidth,
    required this.onPointer,
    required this.focus,
    this.grabs = true,
    this.idle = false,
    required this.child,
  });
  final Lens lens;
  final Keys keys;
  final void Function(Hand) send;
  final double remoteWidth;
  final void Function(Offset at) onPointer;
  final FocusNode focus;

  /// A touch brings the keys back here. Not while the keyboard on the screen is open, which would close.
  final bool grabs;

  /// There is nothing to work on. The pointer is only the one of this device, and the keyboard only leads out.
  final bool idle;
  final Widget child;

  @override
  State<HandPad> createState() => HandPadState();
}

class HandPadState extends State<HandPad> with SingleTickerProviderStateMixin, Eager {
  late final Touchpad pad = Touchpad(
    lens: widget.lens,
    send: widget.send,
    onPointer: widget.onPointer,
    onHold: HapticFeedback.mediumImpact,
    wake: _wake,
    wheel: defaultTargetPlatform == TargetPlatform.windows ? 100 : 53,
  );
  late final Ticker _ticker;
  Duration _last = Duration.zero;
  Size _box = Size.zero;
  @override
  FocusNode get first => widget.focus;

  @override
  void initState() {
    super.initState();
    _ticker = createTicker(_tick);
  }

  void _wake() {
    if (_ticker.isActive) return;
    _last = Duration.zero;
    _ticker.start();
  }

  void _tick(Duration now) {
    final dt = _last == Duration.zero ? 1 / 60 : (now - _last).inMicroseconds / 1e6;
    _last = now;
    if (!pad.tick(dt.clamp(0, 0.05), _box)) _ticker.stop();
  }

  @override
  void didUpdateWidget(HandPad oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.idle && !oldWidget.idle) pad.letGo();
  }

  @override
  void dispose() {
    pad.letGo();
    widget.keys.letGo();
    _ticker.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    pad.remoteWidth = widget.remoteWidth;
    return LayoutBuilder(
      builder: (context, box) {
        _box = box.biggest;
        return Focus(
          focusNode: widget.focus,
          onKeyEvent: (_, e) => widget.keys.event(e, HardwareKeyboard.instance) ? KeyEventResult.handled : KeyEventResult.ignored,
          child: MouseRegion(
            cursor: widget.idle ? MouseCursor.defer : SystemMouseCursors.none,
            onExit: (_) => pad.exit(),
            child: AbsorbPointer(
              absorbing: widget.idle,
              child: Listener(
                behavior: HitTestBehavior.opaque,
                onPointerDown: (e) {
                  if (widget.grabs && !widget.focus.hasFocus) widget.focus.requestFocus();
                  pad.down(e);
                },
                onPointerMove: pad.move,
                onPointerUp: pad.up,
                onPointerCancel: pad.cancel,
                onPointerHover: pad.hover,
                onPointerSignal: (e) {
                  if (e is PointerScrollEvent) pad.wheel(e, zoom: HardwareKeyboard.instance.isControlPressed);
                },
                onPointerPanZoomStart: pad.panStart,
                onPointerPanZoomUpdate: pad.pan,
                child: widget.child,
              ),
            ),
          ),
        );
      },
    );
  }
}

/// The way out, always to be seen. On a real keyboard Escape belongs to the other computer, so it has to be held.
class HandBar extends StatelessWidget {
  const HandBar({super.key, required this.k, required this.onDone, required this.real, this.onKeyboard, this.keyboard = false, this.keys});
  final double k;
  final VoidCallback onDone;

  /// There is a real keyboard.
  final bool real, keyboard;
  final VoidCallback? onKeyboard;

  /// The row of keys, when it stands in the same bar.
  final Widget? keys;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return Padding(
      padding: EdgeInsets.symmetric(horizontal: 14 * k),
      child: LayoutBuilder(
        builder: (context, box) => Row(
          children: [
            Expanded(
              child: Row(
                children: [
                  Word(w.done, onTap: onDone, size: 20 * k, lined: false, color: Tone.accent, glyph: Glyph.check),
                  if (real) ...[
                    SizedBox(width: 10 * k),
                    Flexible(
                      child: Text(
                        w.orHoldEscape,
                        style: sans(16 * k, color: Tone.off),
                        maxLines: 1,
                        overflow: TextOverflow.fade,
                        softWrap: false,
                      ),
                    ),
                  ],
                ],
              ),
            ),
            if (keys != null) SizedBox(width: min(box.maxWidth * 0.64, 9 * 62 * k), child: keys),
            if (onKeyboard != null)
              Sign(Glyph.keyboard, label: w.keyboard, onTap: onKeyboard, size: 26 * k, color: keyboard ? Tone.accent : Tone.text, selected: keyboard),
          ],
        ),
      ),
    );
  }
}

/// The keys that a phone does not have. Keyboards look the same in every language, so this row never turns around.
class KeyRow extends StatelessWidget {
  const KeyRow({super.key, required this.keys, this.size = 16, this.min = 44});
  final Keys keys;
  final double size, min;

  @override
  Widget build(BuildContext context) => Directionality(
    textDirection: TextDirection.ltr,
    child: ListenableBuilder(
      listenable: keys,
      builder: (context, _) => LayoutBuilder(
        builder: (context, box) {
          final cell = (box.maxWidth / 9).clamp(0.0, 76.0).toDouble();
          // All four words keep one size. Where the longest has no room they all get smaller.
          final wide = widthOf('Ctrl', sans(size, weight: FontWeight.w600), MediaQuery.textScalerOf(context)) + 1, fits = wide > cell ? cell / wide : 1.0;
          Widget key(String label, String name, {Glyph? glyph, bool holds = false}) {
            final on = keys.waiting.contains(name);
            return SizedBox(
              width: cell,
              child: Press(
                label: label,
                toggled: holds ? on : null,
                min: Size(cell, min),
                onTap: () => holds ? keys.toggle(name) : keys.press(name),
                builder: (context, t) {
                  final color = on || t.lit ? Tone.accent : Tone.text;
                  return Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      // As much as the line takes under it, so that these words stand in line with the ones beside them.
                      const SizedBox(height: 5),
                      SizedBox(
                        height: max(size, MediaQuery.textScalerOf(context).scale(size * fits)) * 1.5,
                        child: Center(
                          child: glyph == null
                              ? Text(
                                  label,
                                  style: sans(size * fits, weight: FontWeight.w600, color: color),
                                  maxLines: 1,
                                )
                              : GlyphView(glyph, size: size * 1.3, color: color),
                        ),
                      ),
                      const SizedBox(height: 3),
                      SizedBox(
                        width: cell * 0.5,
                        child: Hairline(lit: on, dark: true),
                      ),
                    ],
                  );
                },
              ),
            );
          }

          return Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              key('Esc', 'esc'),
              key('Tab', 'tab'),
              key('Ctrl', 'ctrl', holds: true),
              key('Alt', 'alt', holds: true),
              key('Super', 'super', glyph: Glyph.logo, holds: true),
              key('Left', 'left', glyph: Glyph.arrowLeft),
              key('Down', 'down', glyph: Glyph.arrowDown),
              key('Up', 'up', glyph: Glyph.arrowUp),
              key('Right', 'right', glyph: Glyph.arrowRight),
            ],
          );
        },
      ),
    ),
  );
}

/// An invisible field that holds the keyboard of a phone open and hands on what is written.
class ScreenKeyboard extends StatefulWidget {
  const ScreenKeyboard({super.key, required this.keys, required this.focus});
  final Keys keys;
  final FocusNode focus;
  @override
  State<ScreenKeyboard> createState() => _ScreenKeyboardState();
}

class _ScreenKeyboardState extends State<ScreenKeyboard> {
  late final _text = TextEditingController.fromValue(Keys.seed)..addListener(_changed);
  String _before = Keys.seed.text;

  void _changed() {
    if (_text.text == _before) return;
    final next = widget.keys.written(_text.value);
    _before = next.text;
    if (next != _text.value) _text.value = next;
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Opacity(
      opacity: 0,
      child: EditableText(
        controller: _text,
        focusNode: widget.focus,
        style: sans(16),
        cursorColor: Tone.accent,
        backgroundCursorColor: Tone.ground,
        keyboardType: TextInputType.multiline,
        textInputAction: TextInputAction.newline,
        maxLines: null,
        autocorrect: false,
        enableSuggestions: false,
        showCursor: false,
        keyboardAppearance: Brightness.dark,
      ),
    ),
  );
}
