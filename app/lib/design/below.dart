import 'dart:math';

import 'package:flutter/widgets.dart';

import '../words/words.dart';
import 'bar.dart';
import 'measure.dart';
import 'room.dart';
import 'sheet.dart';
import 'slide.dart';
import 'tokens.dart';

/// Brings a sheet up over the whole page, which waits dark behind it.
Future<T?> showBelow<T>(
  BuildContext context, {
  required String label,
  required Widget Function(BuildContext context, double k) builder,
  Widget Function(BuildContext context, double k)? foot,
}) => Navigator.of(context).push(_Below<T>(label: label, builder: builder, foot: foot, away: Words.of(context).close));

class _Below<T> extends PopupRoute<T> {
  _Below({required this.label, required this.builder, required this.foot, required this.away});
  final String label, away;
  final Widget Function(BuildContext, double) builder;
  final Widget Function(BuildContext, double)? foot;

  @override
  Color? get barrierColor => const Color(0xA609090B);
  @override
  bool get barrierDismissible => true;
  @override
  String? get barrierLabel => away;
  @override
  Duration get transitionDuration => Motion.short;
  @override
  Duration get reverseTransitionDuration => Motion.quick;

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) {
    final k = Room.of(context).k, size = MediaQuery.sizeOf(context), safe = MediaQuery.viewPaddingOf(context), keyboard = MediaQuery.viewInsetsOf(context).bottom;
    return Padding(
      padding: EdgeInsets.only(bottom: keyboard),
      child: Align(
        alignment: Alignment.bottomCenter,
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: 560 * k),
          // The line of the system lies under the keyboard, so nothing has to stay free of it.
          child: MediaQuery(
            data: MediaQuery.of(context).copyWith(viewPadding: safe.copyWith(bottom: max(0, safe.bottom - keyboard))),
            child: Sheet(
              label: label,
              k: k,
              most: size.height - keyboard - safe.top - 24 * k,
              onClose: () => Navigator.of(context).maybePop(),
              foot: foot?.call(context, k),
              child: builder(context, k),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget buildTransitions(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation, Widget child) {
    final t = CurvedAnimation(parent: animation, curve: Motion.enter, reverseCurve: Curves.easeInCubic);
    return Calm.of(context)
        ? FadeTransition(opacity: animation, child: child)
        : SlideTransition(
            position: Tween(begin: const Offset(0, 1), end: Offset.zero).animate(t),
            child: child,
          );
  }
}

/// Asks something that changes more than one can see. What cannot be taken back has to be pulled with `slide`, everything else is a key. Closing
/// the question in any other way means no.
Future<bool> askBelow(BuildContext context, {required String title, String text = '', required String yes, required String no, IconData? slide}) async {
  final answer = await showBelow<bool>(
    context,
    label: title,
    builder: (context, k) => Padding(
      padding: EdgeInsets.fromLTRB(20 * k, 14 * k, 20 * k, 14 * k),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Even(
              title,
              style: type(25 * k, title, weight: FontWeight.w600, height: 32 / 25),
            ),
          ),
          if (text.isNotEmpty)
            Padding(
              padding: EdgeInsets.only(top: 8 * k),
              child: Text(bound(text), style: type(17 * k, text, color: Tone.second)),
            ),
        ],
      ),
    ),
    foot: (context, k) => Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (slide != null)
          SlideTo(yes, sign: slide, k: k, onDone: () => Navigator.of(context).pop(true))
        else
          WideKey(yes, k: k, high: 62, onTap: () => Navigator.of(context).pop(true)),
        SizedBox(height: 10 * k),
        WhiteKey(no, k: k, onTap: () => Navigator.of(context).pop(false)),
      ],
    ),
  );
  return answer ?? false;
}
