import 'package:flutter/widgets.dart';

import 'glyphs.dart';
import 'measure.dart';
import 'press.dart';
import 'tokens.dart';

/// One entry of a plain list: what it is, a few words about it, and at the other end how it is set.
class Entry extends StatelessWidget {
  const Entry(
    this.text, {
    super.key,
    required this.onTap,
    this.note,
    this.value,
    this.dot,
    this.size = 21,
    this.high = 48,
    this.autofocus = false,
    this.color = Tone.text,
    this.toggled,
    this.selected,
    this.leads = false,
    this.focusNode,
    this.lines = 1,
  });
  final String text;
  final String? note, value;

  /// A point of light before the value.
  final Color? dot;
  final VoidCallback? onTap;
  final double size, high;
  final bool autofocus;
  final Color color;
  final bool? toggled;

  /// One of several that exclude each other. The chosen one is marked.
  final bool? selected;

  /// It opens another screen.
  final bool leads;
  final FocusNode? focusNode;
  final int lines;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    autofocus: autofocus,
    keeps: true,
    focusNode: focusNode,
    toggled: toggled,
    selected: selected,
    label: [text, ?value, ?note].join(', '),
    min: Size(double.infinity, high),
    align: AlignmentDirectional.centerStart,
    builder: (context, t) {
      final chosen = selected ?? false, c = t.lit || chosen ? Tone.accent : (onTap == null && toggled == null ? Tone.second : color);
      return Padding(
        padding: EdgeInsets.symmetric(vertical: note == null ? 0 : size * 0.34),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Named(
                    text,
                    style: large(size, text, color: c),
                    lines: lines,
                  ),
                  if (note != null) Text(bound(note!), style: sans(size * 0.74, color: Tone.second, height: 1.4)),
                ],
              ),
            ),
            if (dot != null) ...[
              SizedBox(width: size * 0.6),
              AnimatedContainer(
                duration: Motion.short,
                width: size * 0.4,
                height: size * 0.4,
                decoration: BoxDecoration(shape: BoxShape.circle, color: dot),
              ),
            ],
            if (value != null) ...[
              SizedBox(width: size * (dot == null ? 0.7 : 0.4)),
              ConstrainedBox(
                constraints: BoxConstraints(maxWidth: size * 11),
                child: AnimatedSwitcher(
                  duration: Motion.quick,
                  layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.centerEnd, children: [...before, ?now]),
                  child: Text(
                    value!,
                    key: ValueKey(value),
                    style: sans(size * 0.8, color: toggled ?? false ? Tone.accent : Tone.second),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ),
            ],
            if (selected != null)
              Padding(
                padding: EdgeInsetsDirectional.only(start: size * 0.5),
                child: AnimatedOpacity(
                  opacity: chosen ? 1 : 0,
                  duration: Motion.quick,
                  child: GlyphView(Glyph.check, size: size, color: Tone.accent, weight: 2),
                ),
              ),
            if (leads)
              Padding(
                padding: EdgeInsetsDirectional.only(start: size * 0.35),
                // The sign has air around it. Its tip belongs on the edge of the column.
                child: Transform.translate(
                  offset: Offset(Directionality.of(context) == TextDirection.rtl ? -size * 0.27 : size * 0.27, 0),
                  child: GlyphView(Glyph.forward, size: size * 0.86, color: t.lit ? Tone.accent : Tone.off),
                ),
              ),
          ],
        ),
      );
    },
  );
}
