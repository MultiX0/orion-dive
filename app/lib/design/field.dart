import 'dart:math';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../words/direction.dart';
import 'press.dart';
import 'tokens.dart';

/// A place to write, with nothing around it but the thin line under it.
class Field extends StatefulWidget {
  const Field({
    super.key,
    required this.controller,
    this.hint = '',
    this.onDone,
    this.onChanged,
    this.focus,
    this.autofocus = true,
    this.size = 24,
    this.color = Tone.text,
    this.align = TextAlign.start,
    this.lines = 1,
    this.secret = false,
    this.action = TextInputAction.done,
    this.code = false,
    this.label,
    this.plain = false,
    this.most,
  });
  final TextEditingController controller;
  final String hint;
  final ValueChanged<String>? onDone, onChanged;
  final FocusNode? focus;
  final bool autofocus, secret, code;
  final double size;
  final Color color;
  final TextAlign align;
  final int lines;
  final TextInputAction action;
  final String? label;

  /// It stands in a box, which shows by itself where one writes: no line under it, and the text in the middle.
  final bool plain;

  /// More letters than this it does not take.
  final int? most;

  @override
  State<Field> createState() => _FieldState();
}

class _FieldState extends State<Field> with Eager {
  FocusNode? _own;
  FocusNode get _focus => widget.focus ?? (_own ??= FocusNode());
  @override
  FocusNode? get first => widget.autofocus ? _focus : null;

  @override
  void initState() {
    super.initState();
    _focus.addListener(_changed);
    widget.controller.addListener(_changed);
    // Somebody is writing already, and this field takes the place of another one: the phone was turned. Nothing would ask for the keyboard then.
    if (!_focus.hasFocus) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _focus.hasFocus) _focus.context?.findAncestorStateOfType<EditableTextState>()?.requestKeyboard();
    });
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _focus.removeListener(_changed);
    widget.controller.removeListener(_changed);
    _own?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final text = widget.controller.text, rtl = Directionality.of(context) == TextDirection.rtl;
    final style = widget.code || widget.secret
        ? mono(widget.size, color: widget.color, height: 1.36)
        : widget.plain
        ? type(widget.size, text, color: widget.color, height: 1.36)
        : large(widget.size, text, color: widget.color, height: 1.36);
    // The place of a text follows the interface, its direction the letters.
    final align = widget.align == TextAlign.start ? (rtl ? TextAlign.right : TextAlign.left) : widget.align;
    final line = MediaQuery.textScalerOf(context).scale(widget.size) * 1.36, spare = max(0.0, 46 - line);
    return Material(
      type: MaterialType.transparency,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Semantics(
            label: widget.label,
            // Flutter keeps 3 points at the right for the cursor.
            child: Transform.translate(
              offset: Offset(align == TextAlign.right && text.isNotEmpty ? 3 : 0, 0),
              child: TextField(
                controller: widget.controller,
                focusNode: _focus,
                obscureText: widget.secret,
                obscuringCharacter: '•',
                autocorrect: !widget.secret && !widget.code,
                enableSuggestions: !widget.secret && !widget.code,
                minLines: 1,
                maxLines: widget.secret ? 1 : widget.lines,
                style: style,
                strutStyle: StrutStyle.disabled,
                textAlign: align,
                textDirection: widget.code || widget.secret ? TextDirection.ltr : directionOf(text),
                textInputAction: widget.action,
                keyboardAppearance: Brightness.dark,
                inputFormatters: [
                  if (widget.lines == 1) FilteringTextInputFormatter.singleLineFormatter,
                  if (widget.most != null) LengthLimitingTextInputFormatter(widget.most),
                ],
                cursorColor: Tone.accent,
                cursorWidth: 2,
                cursorRadius: const Radius.circular(1),
                onChanged: widget.onChanged,
                onSubmitted: widget.onDone,
                // The keyboard stays when the text was not good enough to go on.
                onEditingComplete: () {},
                decoration: InputDecoration(
                  isCollapsed: true,
                  border: InputBorder.none,
                  // A finger needs 44 points, and the letters alone are not that high.
                  contentPadding: widget.plain ? EdgeInsets.symmetric(vertical: spare / 2) : EdgeInsets.only(top: max(0, 38 - line), bottom: 6),
                  hint: ExcludeSemantics(
                    excluding: widget.label != null,
                    child: Text(
                      widget.hint,
                      style: sans(widget.size, color: widget.plain ? Tone.third : Tone.off, height: 1.36),
                      textAlign: align,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                ),
              ),
            ),
          ),
          if (!widget.plain) Hairline(lit: _focus.hasFocus),
        ],
      ),
    );
  }
}

/// The box in which one writes on the pages of the phone, sunk into the glass like the choice between segments.
class WriteBox extends StatefulWidget {
  const WriteBox({
    super.key,
    required this.controller,
    this.hint = '',
    this.label,
    this.sign,
    this.end,
    this.onDone,
    this.onChanged,
    this.focus,
    this.autofocus = true,
    this.secret = false,
    this.lines = 1,
    this.most,
    this.k = 1,
  });
  final TextEditingController controller;
  final String hint;
  final String? label;

  /// Before the text, and something to press after it.
  final IconData? sign;
  final Widget? end;
  final ValueChanged<String>? onDone, onChanged;
  final FocusNode? focus;
  final bool autofocus, secret;
  final int lines;
  final int? most;
  final double k;

  @override
  State<WriteBox> createState() => _WriteBoxState();
}

class _WriteBoxState extends State<WriteBox> {
  late final FocusNode _focus = widget.focus ?? FocusNode();
  bool _on = false;

  @override
  void initState() {
    super.initState();
    _focus.addListener(_changed);
  }

  void _changed() {
    if (mounted && _on != _focus.hasFocus) setState(() => _on = _focus.hasFocus);
  }

  @override
  void dispose() {
    _focus.removeListener(_changed);
    if (widget.focus == null) _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final k = widget.k, many = widget.lines > 1;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      excludeFromSemantics: true,
      onTap: _focus.requestFocus,
      child: AnimatedContainer(
        duration: Motion.quick,
        constraints: BoxConstraints(minHeight: 50 * k),
        padding: EdgeInsetsDirectional.fromSTEB(14 * k, many ? 9 * k : 3 * k, widget.end == null ? 14 * k : 4 * k, many ? 9 * k : 3 * k),
        decoration: BoxDecoration(
          color: const Color(0x52000000),
          borderRadius: BorderRadius.circular(14 * k),
          border: Border.all(color: _on ? const Color(0x80A8CCD8) : const Color(0x00A8CCD8), width: 1.3 * k),
        ),
        child: Row(
          children: [
            if (widget.sign != null)
              Padding(
                padding: EdgeInsetsDirectional.only(end: 10 * k),
                child: Icon(widget.sign, size: 21 * k, color: Tone.third),
              ),
            Expanded(
              child: Field(
                controller: widget.controller,
                hint: widget.hint,
                label: widget.label ?? widget.hint,
                focus: _focus,
                autofocus: widget.autofocus,
                size: widget.secret ? 16 * k : 17 * k,
                plain: true,
                secret: widget.secret,
                lines: widget.lines,
                most: widget.most,
                action: many ? TextInputAction.newline : TextInputAction.done,
                onDone: widget.onDone,
                onChanged: widget.onChanged,
              ),
            ),
            ?widget.end,
          ],
        ),
      ),
    );
  }
}

/// A word that does something, in or under a box and beside a sentence.
class SmallKey extends StatelessWidget {
  const SmallKey(this.text, {super.key, required this.onTap, this.color = Tone.accent, this.size = 15, this.k = 1, this.align = AlignmentDirectional.center, this.label});
  final String text;
  final VoidCallback? onTap;
  final Color color;
  final double size, k;
  final AlignmentGeometry align;
  final String? label;
  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    label: label ?? text,
    min: Size(44 * k, max(44, 44 * k)),
    align: align,
    builder: (context, t) => Container(
      padding: EdgeInsets.symmetric(horizontal: 10 * k, vertical: 5 * k),
      decoration: BoxDecoration(borderRadius: BorderRadius.circular(10 * k), color: t.focus ? Tone.mid : const Color(0x00BED8E8)),
      child: Text(
        text,
        style: type(size * k, text, weight: FontWeight.w600, color: onTap == null ? Tone.off : (t.lit ? Tone.text : color), height: 20 / 15),
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
      ),
    ),
  );
}

/// A row of a group whose value is written where it stands, such as a name. It counts when the user goes somewhere else.
class WriteRow extends StatefulWidget {
  const WriteRow(this.label, {super.key, required this.text, required this.onDone, this.most = 60, this.k = 1});
  final String label, text;
  final ValueChanged<String> onDone;
  final int most;
  final double k;

  @override
  State<WriteRow> createState() => _WriteRowState();
}

class _WriteRowState extends State<WriteRow> {
  late final _text = TextEditingController(text: widget.text);
  final _focus = FocusNode();

  @override
  void initState() {
    super.initState();
    _focus.addListener(_left);
  }

  @override
  void didUpdateWidget(WriteRow old) {
    super.didUpdateWidget(old);
    if (!_focus.hasFocus && widget.text != old.text && widget.text != _text.text) _text.text = widget.text;
  }

  @override
  void dispose() {
    _focus.dispose();
    _text.dispose();
    super.dispose();
  }

  void _left() {
    if (!mounted) return;
    if (!_focus.hasFocus) {
      final now = _text.text.trim();
      if (now.isEmpty) {
        _text.text = widget.text;
      } else if (now != widget.text) {
        widget.onDone(now);
      }
    }
    setState(() {});
  }

  @override
  Widget build(BuildContext context) {
    final k = widget.k, rtl = Directionality.of(context) == TextDirection.rtl;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      excludeFromSemantics: true,
      onTap: _focus.requestFocus,
      child: AnimatedContainer(
        duration: Motion.short,
        constraints: BoxConstraints(minHeight: 62 * k),
        color: _focus.hasFocus ? Tone.low : const Color(0x00BED8E8),
        padding: EdgeInsets.symmetric(horizontal: 16 * k, vertical: 6 * k),
        child: Row(
          children: [
            ExcludeSemantics(
              child: Text(widget.label, style: type(17 * k, widget.label, height: 22 / 17)),
            ),
            SizedBox(width: 16 * k),
            Expanded(
              child: Field(
                controller: _text,
                label: widget.label,
                focus: _focus,
                autofocus: false,
                plain: true,
                size: 17 * k,
                most: widget.most,
                color: _focus.hasFocus ? Tone.text : Tone.second,
                align: rtl ? TextAlign.left : TextAlign.right,
                onDone: (_) => _focus.unfocus(),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
