import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/event.dart';
import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../hands/keys.dart';
import '../session/heading.dart';
import '../session/session_state.dart';
import 'code.dart';
import 'code_page.dart';
import 'scan.dart';
import 'show_code.dart';

/// Eight places for the code of the other computer. The eighth letter sends it off.
class EnterCode extends ConsumerStatefulWidget {
  const EnterCode({super.key, this.code});

  /// From a link that was opened. Anybody can write a link, so it is not sent off by itself.
  final String? code;
  @override
  ConsumerState<EnterCode> createState() => _EnterCodeState();
}

class _EnterCodeState extends ConsumerState<EnterCode> {
  final _text = TextEditingController(), _focus = FocusNode();
  late final PairNotifier _pair;
  Timer? _open, _calm;

  /// The code of a link stands there and waits for a press.
  late bool _asks = widget.code != null;

  /// The word to press comes a moment later, so that a second tap on the page with the link does not land on it.
  bool _offers = false;

  @override
  void initState() {
    super.initState();
    _pair = ref.read(pairProvider.notifier);
    _text.text = widget.code ?? '';
    if (_asks) _calm = Timer(const Duration(milliseconds: 800), () => setState(() => _offers = true));
    Future.microtask(() => _pair.begin(this));
  }

  @override
  void dispose() {
    _open?.cancel();
    _calm?.cancel();
    Future.microtask(() => _pair.leave(this));
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _set(String code) {
    if (!mounted) return;
    _text.text = code;
    _changed(code);
  }

  void _changed(String code) {
    _asks = false;
    if (code.length == Code.length) {
      if (!ref.read(pairProvider).searching) _pair.enter(code);
    } else {
      _pair.forgetTrouble();
    }
    setState(() {});
  }

  /// A key of an Arabic keyboard stands for the Latin letter that is printed on the same key.
  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    final c = e.character;
    if (c == null || c.isEmpty || c.codeUnitAt(0) < 0x80 || Code.of(c).isNotEmpty) return KeyEventResult.ignored;
    final latin = Keys.latin[e.physicalKey];
    if (latin == null) return KeyEventResult.ignored;
    final now = _text.value;
    final next = CodeFormatter(over: () => ref.read(pairProvider).trouble != null).formatEditUpdate(now, TextEditingValue(text: now.text + latin));
    if (next.text != now.text) _set(next.text);
    return KeyEventResult.handled;
  }

  void _joined(PairState p) {
    HapticFeedback.mediumImpact();
    _open = Timer(const Duration(milliseconds: 1300), () {
      if (!mounted) return;
      final device = p.done!, open = ref.read(sessionProvider), session = ref.read(sessionProvider.notifier);
      Navigator.of(context).popUntil((r) => r.isFirst);
      // What another computer is working on is not broken off for it. The new one stands on the list.
      if (open == null || !open.busy || open.device.id == device.id) session.open(device);
    });
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), room = Room.of(context), k = room.k, pair = ref.watch(pairProvider);
    ref.listen(pairProvider, (before, now) {
      if (now.done != null && now.side == PairSide.controls && before?.done == null) _joined(now);
    });
    final done = pair.done != null && pair.side == PairSide.controls ? pair.done : null;
    final code = _text.text, desk = room.shape == Shape.desk;
    if (!room.wide) {
      return CodePage(
        code: code,
        pair: pair,
        added: done,
        asks: _asks,
        input: (high) => _input(w, high),
        onNext: _offers ? () => _changed(_text.text) : null,
        onScan: defaultTargetPlatform == TargetPlatform.android ? _scan : null,
        onOther: canShowCode(ref.watch(appProvider.select((a) => a.host))) ? _other : null,
      );
    }
    final high = 168 * k;
    return Frame(
      title: w.enterCode,
      child: LayoutBuilder(
        builder: (context, box) {
          final cell = min(66 * k, (box.maxWidth - 26 * k) / 8);
          return Column(
            children: [
              SizedBox(height: desk ? MediaQuery.sizeOf(context).height * 0.1 : 22 * k),
              AnimatedSwitcher(
                duration: Motion.long,
                switchInCurve: Motion.enter,
                switchOutCurve: const Interval(0.6, 1),
                child: done != null
                    ? SizedBox(
                        key: const ValueKey('done'),
                        height: high,
                        child: Center(
                          child: Even(w.added(done.name), style: large(34 * k, done.name), align: TextAlign.center, lines: 2),
                        ),
                      )
                    : SizedBox(
                        height: high,
                        child: Column(
                          children: [
                            SizedBox(
                              height: 92 * k,
                              width: cell * 8 + 26 * k,
                              child: Stack(
                                children: [
                                  Positioned.fill(
                                    child: ExcludeSemantics(
                                      child: _Places(code: code, cell: cell, k: k, busy: pair.searching, wrong: pair.trouble != null),
                                    ),
                                  ),
                                  // One line in the place of the eight.
                                  Positioned(
                                    left: 4 * k,
                                    right: 4 * k,
                                    bottom: 0,
                                    height: 2,
                                    child: BusyLine(on: pair.searching),
                                  ),
                                  Positioned.fill(child: _input(w, 92 * k)),
                                ],
                              ),
                            ),
                            Expanded(
                              child: Center(
                                child: AnimatedSwitcher(
                                  duration: Motion.short,
                                  child: Semantics(
                                    liveRegion: true,
                                    key: ValueKey((pair.trouble, pair.searching, _asks)),
                                    child: Even(
                                      _asks
                                          ? w.fromLink
                                          : pair.trouble != null
                                          ? w.trouble(Fault(Place.pair, pair.trouble!), machine: '', voice: '', limit: 0)
                                          : pair.searching
                                          ? w.searching
                                          : '',
                                      style: sans(19 * k, color: _asks || pair.trouble != null ? Tone.text : Tone.second),
                                      align: TextAlign.center,
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
              ),
              // Once the device is there, nothing else is to be done here.
              AnimatedOpacity(
                opacity: done == null ? 1 : 0,
                duration: Motion.short,
                child: IgnorePointer(
                  ignoring: done != null,
                  child: ExcludeFocus(
                    excluding: done != null,
                    child: ExcludeSemantics(excluding: done != null, child: _around(w, k)),
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  Future<void> _scan() async {
    final found = await show<String>(context, const Scan());
    if (found != null) _set(found);
  }

  void _other() => Navigator.of(context).pushReplacement(route<void>(const ShowCode()));

  /// Where the code comes from, and the other ways.
  Widget _around(Words w, double k) => Column(
    children: [
      if (_asks) ...[
        AnimatedOpacity(
          opacity: _offers ? 1 : 0,
          duration: Motion.short,
          child: Word(w.next, size: 24 * k, color: Tone.accent, onTap: _offers ? () => _changed(_text.text) : null),
        ),
        SizedBox(height: 22 * k),
      ],
      Note(w.enterWhere, size: 18, align: TextAlign.center),
      SizedBox(height: 14 * k),
      if (defaultTargetPlatform == TargetPlatform.android) Word(w.scan, glyph: Glyph.scan, size: 21 * k, color: Tone.accent, lined: false, onTap: _scan),
      Word(w.otherWay(shows: false), size: 19 * k, color: Tone.second, lined: false, onTap: _other),
    ],
  );

  /// The real field lies unseen over the eight places, so that every keyboard, pasting and screen readers work as everywhere.
  Widget _input(Words w, double high) => Focus(
    canRequestFocus: false,
    onKeyEvent: _key,
    child: Semantics(
      label: w.enterCode,
      child: MouseRegion(
        cursor: SystemMouseCursors.text,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: () {
            _focus.requestFocus();
            // The keyboard of the phone may have been closed while the focus stayed.
            SystemChannels.textInput.invokeMethod<void>('TextInput.show');
          },
          child: IgnorePointer(
            child: Opacity(
              opacity: 0,
              alwaysIncludeSemantics: true,
              child: EditableText(
                controller: _text,
                focusNode: _focus,
                autofocus: widget.code == null,
                style: mono(20),
                textDirection: TextDirection.ltr,
                cursorColor: Tone.accent,
                backgroundCursorColor: Tone.ground,
                autocorrect: false,
                enableSuggestions: false,
                textCapitalization: TextCapitalization.characters,
                keyboardType: TextInputType.visiblePassword,
                textInputAction: TextInputAction.done,
                keyboardAppearance: Brightness.dark,
                inputFormatters: [CodeFormatter(over: () => ref.read(pairProvider).trouble != null)],
                onChanged: _changed,
                onEditingComplete: () {},
              ),
            ),
          ),
        ),
      ),
    ),
  );
}

/// The eight places. A code is Latin text, so it runs from the left in every language.
class _Places extends StatelessWidget {
  const _Places({required this.code, required this.cell, required this.k, required this.busy, required this.wrong});
  final String code;
  final double cell, k;
  final bool busy, wrong;

  @override
  Widget build(BuildContext context) => Directionality(
    textDirection: TextDirection.ltr,
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.end,
      children: [
        for (var i = 0; i < Code.length; i++) ...[
          if (i == 4)
            SizedBox(
              width: 26 * k,
              height: 74 * k,
              child: Center(
                child: Container(width: 10 * k, height: 2, color: Tone.off),
              ),
            ),
          SizedBox(
            width: cell,
            child: Column(
              mainAxisAlignment: MainAxisAlignment.end,
              children: [
                SizedBox(
                  height: 70 * k,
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
                      style: display(min(52 * k, cell * 0.98), color: wrong ? Tone.second : Tone.accent, height: 1.3),
                      textScaler: TextScaler.noScaling,
                    ),
                  ),
                ),
                SizedBox(height: 6 * k),
                Padding(
                  padding: EdgeInsets.symmetric(horizontal: 4 * k),
                  child: Hairline(lit: i == code.length && !busy, dark: busy),
                ),
              ],
            ),
          ),
        ],
      ],
    ),
  );
}
