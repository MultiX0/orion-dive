import 'dart:math';

import 'package:flutter/widgets.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/bar.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/measure.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../session/heading.dart';
import '../settings/settings_page.dart';
import 'code.dart';

/// Eight places for the code of a computer, on a phone.
class CodePage extends StatelessWidget {
  const CodePage({
    super.key,
    required this.code,
    required this.pair,
    required this.added,
    required this.asks,
    required this.input,
    this.onNext,
    this.onScan,
    this.onOther,
  });
  final String code;
  final PairState pair;

  /// The computer that has let this phone in.
  final Device? added;

  /// The code came with a link and waits for a press.
  final bool asks;

  /// The real field, as high as the places over which it lies.
  final Widget Function(double high) input;

  /// Null while there is nothing to press.
  final VoidCallback? onNext;
  final VoidCallback? onScan, onOther;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, done = added, fault = pair.trouble;
    final told = asks
        ? w.fromLink
        : fault != null
        ? w.trouble(Fault(Place.pair, fault), machine: '', voice: '', limit: 0)
        : pair.searching
        ? w.searching
        : '';
    final where = Text(
      bound(w.enterWhere),
      style: type(17 * k, w.enterWhere, color: Tone.second, height: 24 / 17),
    );
    return PhoneFrame(
      title: w.enterCode,
      foot: asks && done == null
          ? AnimatedOpacity(
              opacity: onNext == null ? 0 : 1,
              duration: Motion.short,
              child: TalkBar(
                k: k,
                main: WideKey(w.next, k: k, onTap: onNext),
              ),
            )
          : null,
      child: AnimatedSwitcher(
        duration: Motion.long,
        switchInCurve: Motion.enter,
        switchOutCurve: const Interval(0.6, 1),
        layoutBuilder: (now, before) => Stack(alignment: Alignment.topCenter, children: [...before, ?now]),
        child: done != null
            ? Padding(
                key: const ValueKey('done'),
                padding: EdgeInsets.symmetric(horizontal: 8 * k, vertical: 6 * k),
                child: Semantics(
                  liveRegion: true,
                  child: Row(
                    children: [
                      Icon(Signs.checkCircleFill, size: 28 * k, color: Tone.good),
                      SizedBox(width: 12 * k),
                      Expanded(
                        child: Text(
                          bound(w.added(done.name)),
                          style: type(25 * k, done.name, weight: FontWeight.w600, height: 32 / 25),
                        ),
                      ),
                    ],
                  ),
                ),
              )
            : Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Padding(
                    padding: EdgeInsets.symmetric(horizontal: 8 * k),
                    child: where,
                  ),
                  SizedBox(height: 22 * k),
                  LayoutBuilder(
                    builder: (context, box) {
                      final gap = 6 * k, middle = 20 * k, cell = min(48 * k, (box.maxWidth - 6 * gap - middle) / 8), high = 60 * k;
                      return Center(
                        child: SizedBox(
                          width: cell * 8 + 6 * gap + middle,
                          height: high,
                          child: Stack(
                            children: [
                              Positioned.fill(
                                child: ExcludeSemantics(
                                  child: _Places(code: code, cell: cell, gap: gap, middle: middle, k: k, busy: pair.searching, wrong: fault != null),
                                ),
                              ),
                              Positioned.fill(child: input(high)),
                            ],
                          ),
                        ),
                      );
                    },
                  ),
                  SizedBox(height: 10 * k),
                  SizedBox(height: 2, child: BusyLine(on: pair.searching)),
                  AnimatedSize(
                    duration: Calm.of(context) ? Duration.zero : Motion.short,
                    curve: Motion.enter,
                    alignment: Alignment.topCenter,
                    child: Semantics(
                      liveRegion: true,
                      child: told.isEmpty
                          ? const SizedBox(width: double.infinity)
                          : Padding(
                              padding: EdgeInsets.fromLTRB(8 * k, 6 * k, 8 * k, 0),
                              child: Text(
                                bound(told),
                                style: type(15 * k, told, color: fault != null ? Tone.warm : (asks ? Tone.text : Tone.second), height: 21 / 15),
                              ),
                            ),
                    ),
                  ),
                  SizedBox(height: 16 * k),
                  if (onScan != null || onOther != null)
                    Group(
                      k: k,
                      children: [
                        if (onScan != null) Item(w.scan, sign: Signs.scan, signSize: 25, leads: true, high: 62, k: k, onTap: onScan),
                        if (onOther != null)
                          Item(w.otherWay(shows: false), sign: Signs.deviceMobile, signSize: 25, leads: true, high: 62, lines: 2, k: k, onTap: onOther),
                      ],
                    ),
                ],
              ),
      ),
    );
  }
}

/// A code is Latin text, so it runs from the left in every language.
class _Places extends StatelessWidget {
  const _Places({required this.code, required this.cell, required this.gap, required this.middle, required this.k, required this.busy, required this.wrong});
  final String code;
  final double cell, gap, middle, k;
  final bool busy, wrong;

  @override
  Widget build(BuildContext context) => Directionality(
    textDirection: TextDirection.ltr,
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (var i = 0; i < Code.length; i++) ...[
          if (i == 4)
            SizedBox(
              width: middle,
              child: Center(
                child: Container(width: 8 * k, height: 2, color: Tone.third),
              ),
            )
          else if (i > 0)
            SizedBox(width: gap),
          AnimatedContainer(
            duration: Motion.quick,
            width: cell,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: const Color(0x52000000),
              borderRadius: BorderRadius.circular(12 * k),
              border: Border.all(
                color: wrong
                    ? const Color(0x66F0A184)
                    : i == code.length && !busy
                    ? const Color(0x99A8CCD8)
                    : const Color(0x1ADEF0FA),
                width: 1.3 * k,
              ),
            ),
            child: AnimatedSwitcher(
              duration: Motion.quick,
              switchInCurve: Motion.enter,
              transitionBuilder: (child, t) => FadeTransition(
                opacity: t,
                child: SlideTransition(
                  position: t.drive(Tween(begin: Offset(0, Calm.of(context) ? 0 : 0.14), end: Offset.zero)),
                  child: child,
                ),
              ),
              child: Text(
                i < code.length ? code[i] : '',
                key: ValueKey(i < code.length ? code[i] : ''),
                style: display(min(36 * k, cell * 0.86), color: wrong ? Tone.warm : Tone.accent, height: 1.25),
                textScaler: TextScaler.noScaling,
              ),
            ),
          ),
        ],
      ],
    ),
  );
}

/// The code of this phone as letters and as a picture, and the time that is left.
class ShownCode extends StatelessWidget {
  const ShownCode({super.key, required this.picture, required this.letters, required this.spoken, required this.time, required this.part, this.onOther});

  /// The picture for a camera. Null until the code has come.
  final Widget? picture;
  final Widget letters;

  /// The letters one by one, for a screen reader.
  final String? spoken;
  final String time;

  /// How much of its time is left, from 0 to 1.
  final double part;
  final VoidCallback? onOther;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, rtl = Directionality.of(context) == TextDirection.rtl;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Group(
          k: k,
          children: [
            Padding(
              padding: EdgeInsets.fromLTRB(20 * k, 24 * k, 20 * k, 20 * k),
              child: Column(
                children: [
                  SizedBox.square(
                    dimension: 216 * k,
                    child: AnimatedOpacity(opacity: picture == null ? 0 : 1, duration: Motion.long, child: picture),
                  ),
                  SizedBox(height: 16 * k),
                  SizedBox(
                    height: 60 * k,
                    child: Semantics(
                      label: spoken,
                      excludeSemantics: true,
                      child: FittedBox(fit: BoxFit.scaleDown, child: letters),
                    ),
                  ),
                  SizedBox(height: 10 * k),
                  SizedBox(
                    width: 216 * k,
                    height: 3 * k,
                    child: DecoratedBox(
                      decoration: BoxDecoration(color: const Color(0x2EBED8E8), borderRadius: BorderRadius.circular(2 * k)),
                      child: Align(
                        alignment: rtl ? Alignment.centerRight : Alignment.centerLeft,
                        child: FractionallySizedBox(
                          widthFactor: part.clamp(0, 1).toDouble(),
                          heightFactor: 1,
                          child: DecoratedBox(
                            decoration: BoxDecoration(color: Tone.accent, borderRadius: BorderRadius.circular(2 * k)),
                          ),
                        ),
                      ),
                    ),
                  ),
                  SizedBox(height: 8 * k),
                  Text(
                    time,
                    style: type(15 * k, time, color: Tone.second, height: 20 / 15),
                  ),
                ],
              ),
            ),
          ],
        ),
        Footnote(w.showWhere, k: k),
        if (onOther != null) ...[
          SizedBox(height: 16 * k),
          Group(
            k: k,
            children: [Item(w.otherWay(shows: true), sign: Signs.desktop, signSize: 25, leads: true, high: 62, lines: 2, k: k, onTap: onOther)],
          ),
        ],
      ],
    );
  }
}

/// One sentence about a code, and the key for what can be done now.
class CodeTold extends StatelessWidget {
  const CodeTold(this.text, {super.key, required this.yes, required this.onTap, this.good = false, this.onOther});
  final String text, yes;
  final VoidCallback? onTap;

  /// Something has worked.
  final bool good;
  final VoidCallback? onOther;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: EdgeInsets.symmetric(horizontal: 8 * k),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (good)
                Padding(
                  padding: EdgeInsetsDirectional.only(top: 2 * k, end: 12 * k),
                  child: Icon(Signs.checkCircleFill, size: 28 * k, color: Tone.good),
                ),
              Expanded(
                child: Semantics(
                  liveRegion: true,
                  child: Text(
                    bound(text),
                    style: good ? type(25 * k, text, weight: FontWeight.w600, height: 32 / 25) : type(17 * k, text, height: 24 / 17),
                  ),
                ),
              ),
            ],
          ),
        ),
        if (onTap != null) ...[SizedBox(height: 22 * k), WideKey(yes, k: k, high: 62, onTap: onTap, autofocus: true)],
        if (onOther != null) ...[
          SizedBox(height: 14 * k),
          Group(
            k: k,
            children: [Item(w.otherWay(shows: true), sign: Signs.desktop, signSize: 25, leads: true, high: 62, lines: 2, k: k, onTap: onOther)],
          ),
        ],
      ],
    );
  }
}

/// Whether a code of this device can be of any use: it can be controlled, or the user can make that possible himself.
bool canShowCode(HostState host) => host.possible || host.on || host.reason == HostReason.noAccessibility && onAPhone;
