import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/event.dart';
import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/frame.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import 'code_page.dart';
import 'enter_code.dart';
import 'qr.dart';

class ShowCode extends StatelessWidget {
  const ShowCode({super.key});
  @override
  Widget build(BuildContext context) {
    final title = Words.of(context).showCode;
    final view = CodeView(onDone: () => Navigator.of(context).maybePop(), onEnter: () => Navigator.of(context).pushReplacement(route<void>(const EnterCode())));
    return Room.of(context).wide ? Frame(title: title, child: view) : PhoneFrame(title: title, child: view);
  }
}

/// The code of this device as letters and as a picture, and the time that is left.
class CodeView extends ConsumerStatefulWidget {
  const CodeView({super.key, required this.onDone, this.onEnter});
  final VoidCallback onDone;
  final VoidCallback? onEnter;
  @override
  ConsumerState<CodeView> createState() => _CodeViewState();
}

class _CodeViewState extends ConsumerState<CodeView> {
  late final PairNotifier _pair;
  Timer? _second;

  @override
  void initState() {
    super.initState();
    _pair = ref.read(pairProvider.notifier);
    _second = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted && ref.read(pairProvider).code != null) setState(() {});
    });
    Future.microtask(() {
      if (!mounted) return;
      _pair.begin(this);
      _ask();
    });
  }

  /// A code is only of use when this device lets itself be controlled.
  void _ask() {
    final host = ref.read(appProvider).host;
    if (!host.on && host.possible) ref.read(appProvider.notifier).setHost(on: true);
    _pair.show();
  }

  @override
  void dispose() {
    _second?.cancel();
    Future.microtask(() => _pair.leave(this));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), room = Room.of(context), k = room.k, p = ref.watch(pairProvider), host = ref.watch(appProvider.select((a) => a.host));
    if (!host.possible) {
      final allow = host.reason == HostReason.noAccessibility ? System.openAccessibility : null;
      if (!room.wide) return CodeTold(w.cannotHost(host.reason), yes: w.openSystem, onTap: allow);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Note(w.cannotHost(host.reason), size: 22, color: Tone.text, top: 16, bottom: 14),
          if (allow != null) Word(w.openSystem, onTap: allow, size: 21 * k, color: Tone.accent, align: AlignmentDirectional.centerStart),
        ],
      );
    }
    final code = p.code, fault = p.trouble;
    final left = p.until == null ? 0 : max(0, (p.until!.difference(ref.watch(nowProvider)()).inMilliseconds / 1000).ceil());
    final over = p.over || code != null && left == 0;
    final (stage, body) = p.done != null && p.side == PairSide.guest
        ? (1, _said(w.mayControl(p.done!.name, watches: p.done!.viewOnly), p.done!.name, w.done, widget.onDone))
        : over || p.failed || fault != null
        ? (
            2,
            _said(
              over
                  ? w.codeOver
                  : p.failed
                  ? w.codeFailed
                  : w.trouble(Fault(Place.pair, fault!), machine: '', voice: '', limit: 0),
              null,
              w.newCode,
              _ask,
            ),
          )
        : (3, _code(code, p.link, left, left / max(1, p.whole)));
    return AnimatedSwitcher(
      duration: Motion.long,
      layoutBuilder: (now, before) => Stack(alignment: Alignment.topCenter, children: [...before, ?now]),
      child: KeyedSubtree(key: ValueKey(stage), child: body),
    );
  }

  /// One sentence in the middle and what can be done now.
  Widget _said(String text, String? name, String word, VoidCallback onTap) {
    final w = Words.of(context), room = Room.of(context), k = room.k;
    if (!room.wide) return CodeTold(text, yes: word, onTap: onTap, good: name != null, onOther: name == null ? widget.onEnter : null);
    return Padding(
      padding: EdgeInsets.only(top: room.shape == Shape.side || room.shape == Shape.deck ? 60 * k : MediaQuery.sizeOf(context).height * 0.2),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Center(
            child: Even(text, style: large(32 * k, name ?? text), align: TextAlign.center, lines: 3),
          ),
          SizedBox(height: 24 * k),
          Center(
            child: Word(word, onTap: onTap, size: 24 * k, color: Tone.accent, autofocus: true),
          ),
          if (name == null && widget.onEnter != null) ...[
            SizedBox(height: 14 * k),
            Center(
              child: Word(w.otherWay(shows: true), onTap: widget.onEnter, size: 19 * k, color: Tone.second, lined: false),
            ),
          ],
        ],
      ),
    );
  }

  Widget _code(String? code, String link, int left, double part) {
    final w = Words.of(context), room = Room.of(context), k = room.k;
    final picture = AspectRatio(
      aspectRatio: 1,
      child: AnimatedOpacity(
        opacity: code == null ? 0 : 1,
        duration: Motion.long,
        child: code == null ? const SizedBox() : QrView(link.isEmpty ? 'orion-dive://pair/$code' : link),
      ),
    );
    final time = code == null ? '' : w.left('${left ~/ 60}:${(left % 60).toString().padLeft(2, '0')}');
    if (!room.wide) {
      return ShownCode(
        picture: code == null ? null : QrView(link.isEmpty ? 'orion-dive://pair/$code' : link),
        letters: _Letters(code ?? '', k: k),
        spoken: code?.split('').join(' '),
        time: time,
        part: code == null ? 0 : part,
        onOther: widget.onEnter,
      );
    }
    final words = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          height: 66 * k,
          child: Semantics(
            label: code?.split('').join(' '),
            excludeSemantics: true,
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: _Letters(code ?? '', k: k),
            ),
          ),
        ),
        SizedBox(height: 6 * k),
        SizedBox(
          // As wide as the letters above it.
          width: code == null ? 292 * k : _Letters.wide(code, k),
          height: 2,
          child: CustomPaint(painter: _Left(code == null ? 0 : part, Directionality.of(context) == TextDirection.rtl)),
        ),
        SizedBox(height: 8 * k),
        Text(time, style: sans(18 * k, color: Tone.second)),
        SizedBox(height: 14 * k),
        Note(w.showWhere, size: 17.5, color: Tone.text),
        if (widget.onEnter != null) ...[
          SizedBox(height: 10 * k),
          Word(w.otherWay(shows: true), onTap: widget.onEnter, size: 19 * k, color: Tone.second, lined: false, align: AlignmentDirectional.centerStart),
        ],
      ],
    );
    return Padding(
      padding: EdgeInsets.only(top: 16 * k),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(width: 264 * k, child: picture),
          SizedBox(width: 40 * k),
          Expanded(child: words),
        ],
      ),
    );
  }
}

class _Letters extends StatelessWidget {
  const _Letters(this.code, {required this.k});
  final String code;
  final double k;
  static TextStyle _style(double k) => display(50 * k, height: 1.25);
  static double wide(String code, double k) => code.split('').fold(code.length > 4 ? 30 * k : 0, (w, c) => w + widthOf(c, _style(k)) + 5 * k);
  @override
  Widget build(BuildContext context) => Directionality(
    textDirection: TextDirection.ltr,
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (var i = 0; i < code.length; i++) ...[
          if (i == 4)
            Container(
              width: 12 * k,
              height: 2,
              margin: EdgeInsets.symmetric(horizontal: 9 * k),
              color: Tone.off,
            ),
          Padding(
            padding: EdgeInsets.symmetric(horizontal: 2.5 * k),
            child: Text(code[i], style: _style(k), textScaler: TextScaler.noScaling),
          ),
        ],
      ],
    ),
  );
}

class _Left extends CustomPainter {
  _Left(this.part, this.rtl);
  final double part;
  final bool rtl;
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = Tone.line);
    final w = size.width * part.clamp(0, 1);
    canvas.drawRect(Rect.fromLTWH(rtl ? size.width - w : 0, 0, w, size.height), Paint()..color = Tone.accent);
  }

  @override
  bool shouldRepaint(_Left old) => old.part != part || old.rtl != rtl;
}
