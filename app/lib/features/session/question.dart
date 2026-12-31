import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../design/measure.dart';
import '../../design/press.dart';
import '../../design/soft_scroll.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';

/// What the answers of a question need to know. They count while `open`, and are drawn `pale` as long as somebody may still be busy with
/// something else.
typedef Answers = ({bool open, bool pale, FocusNode no, FocusNode yes, FocusNode always, void Function(bool yes, {bool always}) say});

/// The rules of every question, however it looks. "No" has the focus, so that nothing dangerous happens by accident, and for a moment after it
/// can be seen no key and no finger counts: it was meant for something else. Closing it means no.
class AskedGuard extends StatefulWidget {
  const AskedGuard({
    super.key,
    required this.builder,
    required this.onAnswer,
    this.onKey,
    this.always = false,
    this.sudden = false,
    this.wait = const Duration(milliseconds: 500),
  });
  final Widget Function(BuildContext context, Answers answers) builder;
  final void Function(bool yes, {bool always}) onAnswer;

  /// It came while the user was typing or busy elsewhere. He needs longer to see it, and until then he types on.
  final bool sudden;

  /// Gets the keys that he presses until then.
  final ValueChanged<KeyEvent>? onKey;

  /// There is an answer that holds for more than this step.
  final bool always;

  /// How long nothing counts when he was not busy with anything.
  final Duration wait;

  @override
  State<AskedGuard> createState() => _AskedGuardState();
}

class _AskedGuardState extends State<AskedGuard> with Eager {
  final _no = FocusNode(), _yes = FocusNode(), _always = FocusNode();
  late final AppLifecycleListener _life;
  late bool _sudden = widget.sudden;
  bool _open = false;
  Timer? _wait;

  /// No other page lies over it, and how large the screen is.
  (bool, Size)? _place;

  /// Fingers that came down before the answers counted. They do not count when they go up later either.
  final _early = <int>{};
  @override
  FocusNode get first => _no;

  @override
  void initState() {
    super.initState();
    void again() => setState(_rest);
    // On a desktop the click that brings the window back to the front can be the answer already.
    _life = AppLifecycleListener(onShow: again, onResume: defaultTargetPlatform == TargetPlatform.android ? again : null);
    _rest();
  }

  /// It waits again when a page has gone that lay over it, and when its answers have moved.
  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final was = _place, now = _place = (ModalRoute.isCurrentOf(context) ?? true, MediaQuery.sizeOf(context));
    if (was == null || was == now) return;
    if (now.$1 && !was.$1) _sudden = true;
    _rest();
  }

  /// The answers count once nobody has pressed anything for a moment, which is long enough to see what they are and to stop a finger.
  void _rest() {
    _open = false;
    _wait?.cancel();
    if (_early.isEmpty) _wait = Timer(_sudden ? const Duration(milliseconds: 1200) : widget.wait, () => setState(() => _open = true));
  }

  void _down(PointerDownEvent e) {
    if (_open) return;
    _early.add(e.pointer);
    _rest();
  }

  void _up(PointerEvent e) {
    if (_early.remove(e.pointer) && _early.isEmpty) _rest();
  }

  @override
  void dispose() {
    _life.dispose();
    _wait?.cancel();
    for (final f in [_no, _yes, _always]) {
      f.dispose();
    }
    super.dispose();
  }

  void _say(bool yes, {bool always = false}) {
    if (_open) widget.onAnswer(yes, always: always);
  }

  KeyEventResult _key(FocusNode node, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    if (!_open) {
      _rest();
      widget.onKey?.call(e);
    }
    // A key that is still held down was pressed for something else. Only the system may use it, for the loudness of a phone.
    if (!_open || e is KeyRepeatEvent) return KeyEventResult.skipRemainingHandlers;
    switch (e.logicalKey) {
      case LogicalKeyboardKey.keyY:
        _say(true);
      case LogicalKeyboardKey.keyN || LogicalKeyboardKey.escape:
        _say(false);
      case LogicalKeyboardKey.arrowLeft || LogicalKeyboardKey.arrowRight || LogicalKeyboardKey.arrowUp || LogicalKeyboardKey.arrowDown:
        final all = [_no, _yes, if (widget.always) _always], on = all.indexWhere((f) => f.hasFocus);
        final ahead = switch (e.logicalKey) {
          LogicalKeyboardKey.arrowDown => true,
          LogicalKeyboardKey.arrowUp => false,
          final key => (key == LogicalKeyboardKey.arrowRight) == (Directionality.of(context) == TextDirection.ltr),
        };
        all[(on + (ahead ? 1 : -1)) % all.length].requestFocus();
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: false,
    onPopInvokedWithResult: (popped, _) {
      if (!popped) _say(false);
    },
    child: Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: _down,
      onPointerUp: _up,
      onPointerCancel: _up,
      child: Focus(
        onKeyEvent: _key,
        canRequestFocus: false,
        child: widget.builder(context, (open: _open, pale: !_open && _sudden, no: _no, yes: _yes, always: _always, say: _say)),
      ),
    ),
  );
}

/// A question that Orion waits for, with large answers.
class AskedView extends StatelessWidget {
  const AskedView({
    super.key,
    required this.asked,
    required this.k,
    required this.size,
    required this.onAnswer,
    this.onKey,
    this.sudden = false,
    this.finger = false,
    this.inside = true,
    this.centred = true,
  });
  final Asked asked;
  final double k, size;
  final void Function(bool yes, {bool always}) onAnswer;
  final bool sudden;
  final ValueChanged<KeyEvent>? onKey;

  /// Somebody has said yes, but this one takes a finger.
  final bool finger;

  /// The reasons and the detail stand here too, between the question and the answers.
  final bool inside;
  final bool centred;

  @override
  Widget build(BuildContext context) => AskedGuard(
    onAnswer: onAnswer,
    onKey: onKey,
    always: asked.always.isNotEmpty,
    sudden: sudden,
    builder: (context, answers) => LayoutBuilder(builder: (context, box) => _page(context, box, answers)),
  );

  Widget _page(BuildContext context, BoxConstraints box, Answers answers) {
    final a = asked, scaler = MediaQuery.textScalerOf(context);
    TextStyle style(double s) => sans(s, weight: FontWeight.w600, height: 1.32);
    final star = size * 0.62;
    final letters = sizeFor(a.title, box.maxWidth - star - 14 * k, size, size * 0.8, style, scaler);
    final title = Row(
      mainAxisAlignment: centred ? MainAxisAlignment.center : MainAxisAlignment.start,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: EdgeInsets.only(top: scaler.scale(letters) * 0.66 - star / 2),
          child: Star(star),
        ),
        SizedBox(width: 11 * k),
        Flexible(
          child: Even(a.title, style: style(letters), lines: 4, direction: directionOf(a.title)),
        ),
      ],
    );
    // What takes a finger is more urgent than where it happens.
    final under = finger ? Words.of(context).byHand : a.at;
    final gap = SizedBox(width: 20 * k), third = a.always.isNotEmpty, row = third && box.maxWidth > 600 * k;
    // Pale for as long as they do not count.
    Widget ready(Widget child) => AnimatedOpacity(opacity: answers.pale ? 0.4 : 1, duration: Motion.quick, child: child);
    return Column(
      children: [
        Expanded(
          child: Align(
            alignment: centred ? const Alignment(0, -0.16) : const AlignmentDirectional(-1, -0.3),
            child: SoftScroll(
              edge: 30 * k,
              child: Column(
                crossAxisAlignment: centred ? CrossAxisAlignment.center : CrossAxisAlignment.start,
                children: [
                  Semantics(liveRegion: true, container: true, child: title),
                  if (under.isNotEmpty)
                    Padding(
                      padding: EdgeInsets.only(top: 2 * k),
                      child: Even(
                        under,
                        style: sans(size * 0.58, color: finger ? Tone.accent : Tone.second),
                        lines: finger ? 2 : 1,
                        align: centred ? TextAlign.center : TextAlign.start,
                      ),
                    ),
                  if (inside && (a.why.isNotEmpty || a.detail.isNotEmpty))
                    Padding(
                      padding: EdgeInsets.symmetric(vertical: 12 * k),
                      child: FactsView(asked: a, k: k, centred: centred),
                    ),
                ],
              ),
            ),
          ),
        ),
        if (third && !row)
          ready(
            Press(
              onTap: () => answers.say(true, always: true),
              focusNode: answers.always,
              label: a.always,
              align: centred ? Alignment.center : AlignmentDirectional.centerStart,
              builder: (context, t) => Text(a.always, style: large(19 * k, a.always, color: t.lit ? Tone.accent : Tone.second)),
            ),
          ),
        ready(
          Row(
            children: [
              Expanded(
                child: _Answer(a.no, k: k, focus: answers.no, onTap: () => answers.say(false), color: Tone.text),
              ),
              gap,
              Expanded(
                child: _Answer(a.yes, k: k, focus: answers.yes, onTap: () => answers.say(true), color: Tone.accent, calls: finger),
              ),
              if (row) ...[
                gap,
                Expanded(
                  child: _Answer(a.always, k: k, focus: answers.always, onTap: () => answers.say(true, always: true), color: Tone.second, size: 20),
                ),
              ],
            ],
          ),
        ),
      ],
    );
  }
}

/// What a step does and why it is asked, and under it the exact thing.
class FactsView extends StatelessWidget {
  const FactsView({super.key, required this.asked, required this.k, this.centred = false});
  final Asked asked;
  final double k;
  final bool centred;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: centred ? CrossAxisAlignment.center : CrossAxisAlignment.start,
    mainAxisSize: MainAxisSize.min,
    children: [
      for (final (i, r) in asked.why.indexed)
        Padding(
          padding: EdgeInsets.only(top: i == 0 ? 0 : 3 * k),
          child: Even(
            bound(r.text),
            style: sans(17 * k, color: r.heavy ? Tone.text : Tone.second, height: 1.4),
            align: centred ? TextAlign.center : TextAlign.start,
          ),
        ),
      if (asked.why.isNotEmpty && asked.detail.isNotEmpty) SizedBox(height: 9 * k),
      if (asked.detail.isNotEmpty) DetailView(asked: asked, k: k, centred: centred),
    ],
  );
}

/// The command that would run, or the text that would be sent, in full.
class DetailView extends StatelessWidget {
  const DetailView({super.key, required this.asked, required this.k, this.centred = false});
  final Asked asked;
  final double k;
  final bool centred;

  @override
  Widget build(BuildContext context) {
    final d = asked.detail, code = asked.code;
    return LayoutBuilder(
      builder: (context, box) {
        TextStyle style(double s) => code ? mono(s, height: 1.5) : sans(s, height: 1.45);
        final scaler = MediaQuery.textScalerOf(context);
        // Short ones are set larger.
        final short = !d.contains('\n') && widthOf(d, style(20 * k), scaler) < box.maxWidth;
        return SizedBox(
          width: box.maxWidth,
          child: Text(
            d,
            style: style((short ? 20 : 16.5) * k),
            textDirection: code ? TextDirection.ltr : directionOf(d),
            textAlign: centred && short
                ? TextAlign.center
                : code
                ? TextAlign.left
                : TextAlign.start,
          ),
        );
      },
    );
  }
}

class _Answer extends StatelessWidget {
  const _Answer(this.text, {required this.k, required this.focus, required this.onTap, required this.color, this.size = 27, this.calls = false});
  final String text;
  final double k, size;

  /// It waits for a finger.
  final bool calls;
  final FocusNode focus;
  final VoidCallback onTap;
  final Color color;
  @override
  Widget build(BuildContext context) => Press(
    onTap: onTap,
    focusNode: focus,
    label: text,
    min: Size(double.infinity, 68 * k),
    builder: (context, t) => Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Hairline(lit: t.lit || calls),
        SizedBox(height: 13 * k),
        SizedBox(
          height: MediaQuery.textScalerOf(context).scale(27 * k) * 1.3,
          child: _Pulse(
            on: calls,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Text(text, style: large(size * k, text, color: size < 27 && t.lit ? Tone.accent : color), maxLines: 1),
            ),
          ),
        ),
        SizedBox(height: 13 * k),
      ],
    ),
  );
}

/// Comes and goes slowly.
class _Pulse extends StatefulWidget {
  const _Pulse({required this.on, required this.child});
  final bool on;
  final Widget child;
  @override
  State<_Pulse> createState() => _PulseState();
}

class _PulseState extends State<_Pulse> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: const Duration(milliseconds: 900));
  late final _seen = Tween(begin: 1.0, end: 0.38).animate(CurvedAnimation(parent: _c, curve: Curves.easeInOut));

  void _sync() {
    final on = widget.on && !Calm.of(context);
    if (on == _c.isAnimating) return;
    on ? _c.repeat(reverse: true) : _c.animateBack(0);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(_Pulse old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FadeTransition(opacity: _seen, child: widget.child);
}
