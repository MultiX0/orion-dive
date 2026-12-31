import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../core/state.dart';
import '../words/words.dart';
import 'glyphs.dart';
import 'measure.dart';
import 'page.dart';
import 'press.dart';
import 'room.dart';
import 'star.dart';
import 'tokens.dart';
import 'waves.dart';

export 'room.dart';

/// Titles: Orion Display for Latin letters, bold Plex for Arabic ones.
TextStyle heading(double size, String text, {Color color = Tone.text}) =>
    Words.arabic(text) ? sans(size * 0.94, weight: FontWeight.w700, color: color, height: 1.36) : display(size, color: color, height: 1.3);

/// The star and the name. They never turn around.
class Brand extends ConsumerWidget {
  const Brand({super.key, required this.k});
  final double k;
  @override
  Widget build(BuildContext context, WidgetRef ref) => ExcludeSemantics(
    child: Directionality(
      textDirection: TextDirection.ltr,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Star(28 * k, beat: ref.watch(liveProvider).beat),
          SizedBox(width: 9 * k),
          Text('Orion', style: display(31 * k, height: 1.3), textScaler: TextScaler.noScaling),
        ],
      ),
    ),
  );
}

/// The time, on screens that fill a small device where nothing else shows it.
class Clock extends ConsumerStatefulWidget {
  const Clock({super.key, required this.size});
  final double size;
  @override
  ConsumerState<Clock> createState() => _ClockState();
}

class _ClockState extends ConsumerState<Clock> {
  Timer? _next;
  @override
  void dispose() {
    _next?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final now = ref.watch(nowProvider)();
    _next?.cancel();
    _next = Timer(Duration(milliseconds: 60000 - now.second * 1000 - now.millisecond + 20), () {
      if (mounted) setState(() {});
    });
    return Text(
      Words.of(context).clock(now),
      style: sans(widget.size, color: Tone.second),
      textScaler: TextScaler.noScaling,
    );
  }
}

/// Every screen that is not a session: a way back, a title, and what it is about.
class Frame extends StatelessWidget {
  const Frame({super.key, this.title, required this.child, this.onBack, this.scroll = true, this.end, this.tide});

  /// Without a title the star and the name stand there.
  final String? title;
  final Widget child;
  final VoidCallback? onBack;

  /// The child is as tall as it needs. Otherwise it gets the height that there is.
  final bool scroll;
  final Widget? end;
  final Tide? tide;

  @override
  Widget build(BuildContext context) {
    final room = Room.of(context), k = room.k, words = Words.of(context), safe = MediaQuery.viewPaddingOf(context), keyboard = MediaQuery.viewInsetsOf(context).bottom;
    final back = onBack ?? (Navigator.of(context).canPop() ? () => Navigator.of(context).maybePop() : null);
    final desk = room.shape == Shape.desk, rtl = Directionality.of(context) == TextDirection.rtl;
    // The star and the clock stand where they stand in a session, so that nothing changes places when a device is opened.
    final fixed = title == null && room.shape == Shape.deck;
    final top = safe.top + (desk ? 54 : 6) * k, low = keyboard > 0 ? keyboard : safe.bottom;
    final sides = EdgeInsets.only(left: room.side + safe.left, right: room.side + safe.right), over = (desk ? 36 : 10) * k;
    final body = scroll
        ? SingleChildScrollView(
            padding: sides + EdgeInsets.only(top: over, bottom: low + 24 * k),
            child: child,
          )
        : Padding(
            padding: sides + EdgeInsets.only(top: over, bottom: low),
            child: child,
          );
    return TideHere(
      tide ?? Tide(lift: room.shape == Shape.upright ? -34 * k + safe.bottom : -46 * k, scale: room.shape == Shape.desk ? 1.2 * k : k, strength: 0.75),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            height: top + 52 * k,
            child: Padding(
              padding: EdgeInsets.only(top: top, left: sides.left, right: sides.right),
              child: Row(
                textDirection: fixed ? TextDirection.ltr : null,
                children: [
                  if (title == null) ...[
                    Transform.translate(
                      offset: Offset(fixed ? -2 * k : 0, 0),
                      child: Brand(k: k),
                    ),
                    const Spacer(),
                  ] else ...[
                    if (back != null)
                      Transform.translate(
                        offset: Offset((rtl ? 1 : -1) * 15 * k, 0),
                        child: Sign(Glyph.back, label: words.back, onTap: back, size: 28 * k),
                      ),
                    Expanded(
                      child: Transform.translate(
                        offset: Offset(back == null ? 0 : (rtl ? 1 : -1) * 10 * k, 0),
                        child: Semantics(
                          header: true,
                          child: LayoutBuilder(
                            builder: (context, box) {
                              final size = sizeFor(title!, box.maxWidth, 31 * k, 22 * k, (s) => heading(s, title!), MediaQuery.textScalerOf(context));
                              return Named(title!, style: heading(size, title!));
                            },
                          ),
                        ),
                      ),
                    ),
                  ],
                  if (end != null)
                    Padding(
                      padding: fixed ? EdgeInsets.only(left: 16 * k) : EdgeInsetsDirectional.only(start: 16 * k),
                      child: end,
                    ),
                  if (end == null && room.shape == Shape.deck) Clock(size: 24 * k),
                ],
              ),
            ),
          ),
          Expanded(child: body),
        ],
      ),
    );
  }
}

/// Two columns where there is room, one under the other where there is not.
class Columns extends StatelessWidget {
  const Columns({super.key, required this.first, required this.second, this.share = 0.565, this.gap = 28});
  final Widget first, second;

  /// The part of the width that the first one gets.
  final double share, gap;
  @override
  Widget build(BuildContext context) {
    final room = Room.of(context);
    if (!room.wide) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          first,
          SizedBox(height: 26 * room.k),
          second,
        ],
      );
    }
    final a = (share * 1000).round();
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(flex: a, child: first),
        SizedBox(width: gap * room.k * (room.shape == Shape.desk ? 2 : 1)),
        Expanded(flex: 1000 - a, child: second),
      ],
    );
  }
}

/// A quiet line over a group.
class Label extends StatelessWidget {
  const Label(this.text, {super.key, this.top = 0});
  final String text;
  final double top;
  @override
  Widget build(BuildContext context) {
    final k = Room.of(context).k;
    return Padding(
      padding: EdgeInsets.only(top: top * k, bottom: 4 * k),
      child: Semantics(
        header: true,
        child: Text(text, style: sans(16 * k, color: Tone.second)),
      ),
    );
  }
}

/// A sentence that explains something.
class Note extends StatelessWidget {
  const Note(this.text, {super.key, this.color = Tone.second, this.size = 16.5, this.top = 0, this.bottom = 0, this.align});
  final String text;
  final Color color;
  final double size, top, bottom;
  final TextAlign? align;
  @override
  Widget build(BuildContext context) {
    final k = Room.of(context).k, style = sans(size * k, color: color, height: 1.45);
    return Padding(
      padding: EdgeInsets.only(top: top * k, bottom: bottom * k),
      child: align == TextAlign.center || size > 20 ? Even(text, style: style, align: align ?? TextAlign.start) : Text(bound(text), style: style, textAlign: align),
    );
  }
}
