import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../pairing/code_page.dart';
import '../pairing/enter_code.dart';
import '../pairing/show_code.dart';
import '../session/heading.dart';
import '../settings/about.dart';
import '../settings/keys_settings.dart';
import 'start_page.dart';

enum _At { hello, use, keys, code, hear }

/// Quiet steps: what this is and what leaves the computer, what this device is for, and what it needs for that. A phone also asks for the microphone.
class FirstStart extends ConsumerStatefulWidget {
  const FirstStart({super.key, required this.onDone, this.short = false});
  final VoidCallback onDone;

  /// Somebody has opened the link of a code, so what this device is for is already known.
  final bool short;
  @override
  ConsumerState<FirstStart> createState() => _FirstStartState();
}

class _FirstStartState extends ConsumerState<FirstStart> {
  _At _at = _At.hello;
  void _go(_At at) => setState(() => _at = at);

  /// A phone that nobody can control is for one thing only, so nobody is asked what it is for.
  bool get _onlyControls => !Room.of(context).wide && !canShowCode(ref.read(appProvider).host);

  void _next() => widget.short ? _finish(pair: false) : _go(_onlyControls ? _At.keys : _At.use);

  /// Where one gets back to.
  _At get _before => switch (_at) {
    _At.hear when !widget.short => _At.keys,
    _At.keys || _At.code when !_onlyControls => _At.use,
    _ => _At.hello,
  };

  /// Whoever talks with this device is asked for the microphone last. Without it the button for talking asks again.
  void _finish({required bool pair}) {
    if (!System.hears && _at != _At.hear && _at != _At.code) return _go(_At.hear);
    final navigator = Navigator.of(context);
    widget.onDone();
    // The code of a link has its page already.
    if (pair && !widget.short) navigator.push(route<void>(const EnterCode()));
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return PopScope(
      canPop: _at == _At.hello,
      onPopInvokedWithResult: (popped, _) {
        if (!popped) _go(_before);
      },
      child: AnimatedSwitcher(
        duration: const Duration(milliseconds: 420),
        switchInCurve: const Interval(0.3, 1, curve: Motion.enter),
        switchOutCurve: const Interval(0.65, 1),
        child: Fresh(
          key: ValueKey(_at),
          child: switch (_at) {
            _At.hello => _hello(w),
            _At.use => _use(w),
            _At.keys => _keys(w),
            _At.code => _code(w),
            _At.hear => _hear(w),
          },
        ),
      ),
    );
  }

  /// The language is the one thing that has to be right before anything can be read.
  static String _other(Words w) => w.locale.languageCode == 'ar' ? 'English' : 'العربية';
  void _speakOther(Words w) => ref.read(appProvider.notifier).change({'language': w.locale.languageCode == 'ar' ? 'en' : 'ar'});

  Widget _hello(Words w) {
    final room = Room.of(context), k = room.k, desk = room.shape == Shape.desk;
    if (!room.wide) return HelloPage(other: _other(w), onOther: () => _speakOther(w), onNext: _next);
    final text = Padding(
      padding: EdgeInsets.only(top: desk ? MediaQuery.sizeOf(context).height * 0.12 : 18 * k),
      child: Columns(
        share: 0.46,
        first: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(w.welcome, style: heading(43 * k, w.welcome).copyWith(height: 1.16)),
            Note(w.welcomeHow, size: 21, color: Tone.text, top: 14, bottom: 22),
            Word(w.next, onTap: _next, size: 26 * k, color: Tone.accent, autofocus: true, align: AlignmentDirectional.centerStart),
          ],
        ),
        second: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Label(w.whatLeaves, top: 10),
            SizedBox(height: 4 * k),
            Leaves(size: 18 * k),
          ],
        ),
      ),
    );
    return Frame(
      end: Word(_other(w), onTap: () => _speakOther(w), size: 20 * k, color: Tone.second, lined: false),
      child: text,
    );
  }

  Widget _code(Words w) {
    final view = CodeView(onDone: () => _finish(pair: false));
    void back() => _go(_At.use);
    return Room.of(context).wide ? Frame(title: w.showCode, onBack: back, child: view) : PhoneFrame(title: w.showCode, onBack: back, child: view);
  }

  Widget _hear(Words w) {
    void back() => _go(_before);
    void later() => _finish(pair: true);
    void allow() => System.allowMicrophone().then((_) {
      if (mounted && _at == _At.hear) later();
    });
    final room = Room.of(context), k = room.k;
    if (!room.wide) return HearPage(onBack: back, onAllow: allow, onLater: later);
    return Frame(
      title: w.letHear,
      onBack: back,
      end: Word(w.later, onTap: later, size: 23 * k, color: Tone.second, lined: false),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Note(w.letHearHow, size: 21, color: Tone.text, top: 18, bottom: 14),
          Note(w.hearsWhileHeld, bottom: 6),
          Note(w.hearsOnlyOn, bottom: 6),
          Note(w.leavesVoice, bottom: 20),
          Word(w.allowMicrophone, onTap: allow, size: 26 * k, color: Tone.accent, autofocus: true, align: AlignmentDirectional.centerStart),
        ],
      ),
    );
  }

  Widget _use(Words w) {
    final room = Room.of(context), k = room.k, size = 29 * k;
    if (!room.wide) return UsePage(onBack: () => _go(_At.hello), onControls: () => _go(_At.keys), onControlled: () => _go(_At.code));
    return Frame(
      title: w.whichUse,
      onBack: () => _go(_At.hello),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(height: 24 * k),
          Entry(w.useControls, note: w.useControlsHow, leads: true, size: size, lines: 2, high: 104 * k, autofocus: true, onTap: () => _go(_At.keys)),
          const Hairline(),
          Entry(w.useControlled, note: w.useControlledHow, leads: true, size: size, lines: 2, high: 104 * k, onTap: () => _go(_At.code)),
        ],
      ),
    );
  }

  Widget _keys(Words w) {
    final room = Room.of(context), k = room.k, app = ref.watch(appProvider);
    if (!room.wide) return FirstKeysPage(onBack: () => _go(_onlyControls ? _At.hello : _At.use), onDone: () => _finish(pair: true));
    final ready = app.key('claude') == KeyState.good;
    Widget one(String provider, String title, String how, {bool first = false}) {
      final state = app.key(provider), good = state == KeyState.good;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Text(title, style: large(24 * k, title), maxLines: 1, overflow: TextOverflow.ellipsis),
              ),
              if (state != KeyState.none) ...[
                if (good) GlyphView(Glyph.check, size: 20 * k, color: Tone.good, weight: 2.2),
                SizedBox(width: 8 * k),
                Text(w.keyState(state), style: sans(17 * k, color: good || state == KeyState.checking ? Tone.second : Tone.text)),
              ],
            ],
          ),
          Note(how, size: 16.5, bottom: 10),
          if (good) const Hairline() else KeyField(provider, autofocus: first, key: ValueKey(provider)),
          if (state == KeyState.checking) const SizedBox(height: 2, child: BusyLine(on: true)),
        ],
      );
    }

    return Frame(
      title: w.keys,
      onBack: () => _go(_At.use),
      end: Word(ready ? w.next : w.later, onTap: () => _finish(pair: true), size: 23 * k, color: ready ? Tone.accent : Tone.second, lined: false, autofocus: ready),
      child: Padding(
        padding: EdgeInsets.only(top: 18 * k),
        child: Columns(share: 0.5, gap: 44, first: one('claude', w.claudeKey, w.claudeKeyHow, first: true), second: one('fish', w.voiceKey, w.voiceKeyHow)),
      ),
    );
  }
}
