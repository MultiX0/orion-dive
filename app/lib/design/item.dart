import 'dart:math';

import 'package:flutter/widgets.dart';

import 'glass.dart';
import 'measure.dart';
import 'press.dart';
import 'signs.dart';
import 'tokens.dart';

/// A row of a group: a sign, what it is, a few words about it, and at the other end how it is set.
class Item extends StatelessWidget {
  const Item(
    this.text, {
    super.key,
    this.onTap,
    this.onHold,
    this.note = '',
    this.value = '',
    this.sign,
    this.signSize = 24,
    this.lead,
    this.from = 16,
    this.end,
    this.leads = false,
    this.toggled,
    this.selected,
    this.high = 64,
    this.k = 1,
    this.color = Tone.text,
    this.signColor = Tone.accent,
    this.lines = 1,
    this.autofocus = false,
    this.label,
  });
  final String text, note, value;
  final VoidCallback? onTap;

  /// The finger stays on it.
  final VoidCallback? onHold;
  final IconData? sign;
  final double signSize;

  /// In the place of a sign.
  final Widget? lead;

  /// Where the row begins, counted from the edge of the group.
  final double from;

  /// Something of its own at the other end, before the sign that says that the row leads on.
  final Widget? end;

  /// It opens something else.
  final bool leads;

  /// It is a switch, and this is how it stands.
  final bool? toggled;

  /// One of several that exclude each other. The chosen one is marked.
  final bool? selected;
  final double high, k;
  final Color color, signColor;
  final int lines;
  final bool autofocus;
  final String? label;

  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    onHold: onHold == null ? null : (down) => down ? onHold!() : null,
    autofocus: autofocus,
    keeps: true,
    fades: false,
    toggled: toggled,
    selected: selected,
    label: label ?? [text, value, note].where((t) => t.isNotEmpty).join(', '),
    min: Size(double.infinity, high * k),
    align: Alignment.center,
    builder: (context, t) => AnimatedContainer(
      duration: t.down ? Duration.zero : Motion.short,
      constraints: BoxConstraints(minHeight: high * k),
      color: t.down || t.hover ? Tone.low : const Color(0x00BED8E8),
      foregroundDecoration: t.focus
          ? BoxDecoration(
              border: Border.all(color: Tone.accent, width: 2),
              borderRadius: BorderRadius.circular(20 * k),
            )
          : null,
      padding: EdgeInsetsDirectional.fromSTEB(from * k, 10 * k, 16 * k, 10 * k),
      child: Row(
        children: [
          if (lead != null) ...[lead!, SizedBox(width: 14 * k)] else if (sign != null) ...[Icon(sign, size: signSize * k, color: signColor), SizedBox(width: 14 * k)],
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Named(
                  text,
                  style: type(17 * k, text, color: color, height: 1.3),
                  lines: lines,
                ),
                if (note.isNotEmpty) Text(bound(note), style: small(k, note)),
              ],
            ),
          ),
          if (value.isNotEmpty)
            Padding(
              padding: EdgeInsetsDirectional.only(start: 12 * k),
              child: ConstrainedBox(
                constraints: BoxConstraints(maxWidth: 168 * k),
                child: AnimatedSwitcher(
                  duration: Motion.quick,
                  layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.centerEnd, children: [...before, ?now]),
                  child: Text(
                    value,
                    key: ValueKey(value),
                    style: type(15 * k, value, color: Tone.second),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ),
            ),
          if (end != null)
            Padding(
              padding: EdgeInsetsDirectional.only(start: 12 * k),
              child: end,
            ),
          if (toggled != null)
            Padding(
              padding: EdgeInsetsDirectional.only(start: 12 * k),
              child: Toggle(toggled!, k: k, down: t.down, able: onTap != null),
            ),
          if (selected != null)
            Padding(
              padding: EdgeInsetsDirectional.only(start: 12 * k),
              child: AnimatedOpacity(
                opacity: selected! ? 1 : 0,
                duration: Motion.quick,
                child: Icon(Signs.checkBold, size: 20 * k, color: Tone.accent),
              ),
            ),
          if (leads)
            Padding(
              padding: EdgeInsetsDirectional.only(start: 8 * k),
              child: Chevron(k: k),
            ),
        ],
      ),
    ),
  );
}

/// Says that a row leads on. The drawing has air around it, so its tip stands on the edge of the column.
class Chevron extends StatelessWidget {
  const Chevron({super.key, this.k = 1});
  final double k;
  @override
  Widget build(BuildContext context) => Transform.translate(
    offset: Offset((Directionality.of(context) == TextDirection.rtl ? -5 : 5) * k, 0),
    child: Icon(Signs.caretRight, size: 18 * k, color: Tone.third),
  );
}

/// A switch. The row it stands in is what is pressed.
class Toggle extends StatelessWidget {
  const Toggle(this.on, {super.key, this.k = 1, this.down = false, this.able = true});
  final bool on, down, able;
  final double k;

  @override
  Widget build(BuildContext context) {
    final calm = Calm.of(context), rest = 26 * k, wide = down && !calm ? 31 * k : rest;
    return AnimatedOpacity(
      opacity: able ? 1 : 0.45,
      duration: Motion.quick,
      child: AnimatedContainer(
        duration: Motion.short,
        width: 52 * k,
        height: 32 * k,
        padding: EdgeInsets.all(3 * k),
        decoration: BoxDecoration(borderRadius: BorderRadius.circular(16 * k), color: on ? Tone.accent : const Color(0x2BBED8E8)),
        child: AnimatedAlign(
          duration: calm ? Duration.zero : const Duration(milliseconds: 340),
          curve: const Cubic(0.3, 1.35, 0.5, 1),
          alignment: on ? AlignmentDirectional.centerEnd : AlignmentDirectional.centerStart,
          child: AnimatedContainer(
            duration: Motion.quick,
            width: wide,
            height: rest,
            decoration: BoxDecoration(borderRadius: BorderRadius.circular(13 * k), color: on ? const Color(0xFF0D1A20) : const Color(0xFFC9CED3)),
          ),
        ),
      ),
    );
  }
}

/// A row that is set by one of a few words under it.
class Choice<T> extends StatelessWidget {
  const Choice(this.text, {super.key, required this.values, required this.now, required this.name, required this.onPick, this.k = 1});
  final String text;
  final List<T> values;
  final T now;
  final String Function(T) name;
  final ValueChanged<T> onPick;
  final double k;

  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.fromLTRB(16 * k, 14 * k, 16 * k, 16 * k),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(text, style: type(17 * k, text, height: 22 / 17)),
        SizedBox(height: 10 * k),
        Semantics(
          container: true,
          explicitChildNodes: true,
          label: text,
          child: Segments<T>(values: values, now: now, name: name, onPick: onPick, k: k),
        ),
      ],
    ),
  );
}

/// Which of a few is meant, side by side. The light glides to the one that was pressed.
class Segments<T> extends StatelessWidget {
  const Segments({super.key, required this.values, required this.now, required this.name, required this.onPick, this.k = 1});
  final List<T> values;
  final T now;
  final String Function(T) name;
  final ValueChanged<T>? onPick;
  final double k;

  @override
  Widget build(BuildContext context) {
    final at = values.indexOf(now), n = values.length;
    return DecoratedBox(
      decoration: BoxDecoration(color: const Color(0x52000000), borderRadius: BorderRadius.circular(14 * k)),
      child: IntrinsicHeight(
        child: Stack(
          children: [
            if (at >= 0)
              Positioned.fill(
                left: 3 * k,
                top: 3 * k,
                right: 3 * k,
                bottom: 3 * k,
                child: AnimatedAlign(
                  duration: Calm.of(context) ? Duration.zero : Motion.short,
                  curve: Motion.enter,
                  alignment: AlignmentDirectional(n < 2 ? 0 : at * 2 / (n - 1) - 1, 0),
                  child: FractionallySizedBox(
                    widthFactor: 1 / n,
                    heightFactor: 1,
                    child: Glass(color: const Color(0xFF303C45), radius: 11 * k, edge: const Color(0x1FDEF0FA), child: const SizedBox.expand()),
                  ),
                ),
              ),
            Padding(
              padding: EdgeInsets.symmetric(horizontal: 3 * k),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final v in values)
                    Expanded(
                      child: Press(
                        onTap: onPick == null || v == now ? () {} : () => onPick!(v),
                        haptic: v != now,
                        selected: v == now,
                        label: name(v),
                        fades: false,
                        // The finger has the whole height, also on a small phone.
                        min: Size(0, max(44, 44 * k)),
                        builder: (context, t) => Container(
                          margin: EdgeInsets.symmetric(vertical: 3 * k),
                          padding: EdgeInsets.symmetric(horizontal: 4 * k, vertical: 6 * k),
                          alignment: Alignment.center,
                          foregroundDecoration: t.focus
                              ? BoxDecoration(
                                  borderRadius: BorderRadius.circular(11 * k),
                                  border: Border.all(color: Tone.accent, width: 2),
                                )
                              : null,
                          child: AnimatedDefaultTextStyle(
                            duration: Motion.quick,
                            style: type(
                              15 * k,
                              name(v),
                              weight: v == now ? FontWeight.w600 : FontWeight.w500,
                              color: v == now || t.lit ? Tone.text : Tone.second,
                              height: 1.33,
                            ),
                            child: Text(name(v), textAlign: TextAlign.center, maxLines: 1, overflow: TextOverflow.ellipsis),
                          ),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
