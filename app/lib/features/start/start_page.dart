import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/bar.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/measure.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../session/heading.dart';
import '../settings/keys_page.dart';

/// The first page that anybody sees on a phone: what this is, and what leaves the computer.
class HelloPage extends StatelessWidget {
  const HelloPage({super.key, required this.other, required this.onOther, required this.onNext});

  /// The other language, in its own words.
  final String other;
  final VoidCallback onOther, onNext;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return PhoneFrame(
      title: w.welcome,
      end: SmallKey(other, onTap: onOther, k: k, size: 17, color: Tone.second),
      foot: TalkBar(
        k: k,
        main: WideKey(w.next, k: k, autofocus: true, onTap: onNext),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: EdgeInsets.symmetric(horizontal: 8 * k),
            child: Text(
              bound(w.welcomeHow),
              style: type(17 * k, w.welcomeHow, color: Tone.second, height: 24 / 17),
            ),
          ),
          Caption(w.whatLeaves, k: k, top: 30),
          Points(k: k, [(Signs.monitor, w.leavesModel), (Signs.waveform, w.leavesVoice), (Signs.lock, w.leavesNothingElse)]),
        ],
      ),
    );
  }
}

/// A few sentences, each with its sign.
class Points extends StatelessWidget {
  const Points(this.all, {super.key, required this.k});
  final List<(IconData, String)> all;
  final double k;

  @override
  Widget build(BuildContext context) => Group(
    k: k,
    children: [
      for (final (sign, text) in all)
        Padding(
          padding: EdgeInsets.symmetric(horizontal: 16 * k, vertical: 14 * k),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Icon(sign, size: 25 * k, color: Tone.accent),
              SizedBox(width: 14 * k),
              Expanded(
                child: Padding(
                  padding: EdgeInsets.only(top: 2 * k),
                  child: Text(bound(text), style: type(15 * k, text, height: 21 / 15)),
                ),
              ),
            ],
          ),
        ),
    ],
  );
}

/// Why it wants the microphone, before the phone asks for it.
class HearPage extends StatelessWidget {
  const HearPage({super.key, required this.onBack, required this.onAllow, required this.onLater});
  final VoidCallback onBack, onAllow, onLater;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return PhoneFrame(
      title: w.letHear,
      onBack: onBack,
      end: SmallKey(w.later, onTap: onLater, k: k, size: 17, color: Tone.second),
      foot: TalkBar(
        k: k,
        main: WideKey(w.allowMicrophone, sign: Signs.microphoneFill, k: k, autofocus: true, onTap: onAllow),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: EdgeInsets.fromLTRB(8 * k, 0, 8 * k, 24 * k),
            child: Text(
              bound(w.letHearHow),
              style: type(17 * k, w.letHearHow, color: Tone.second, height: 24 / 17),
            ),
          ),
          Points(k: k, [(Signs.microphone, w.hearsWhileHeld), (Signs.eye, w.hearsOnlyOn), (Signs.waveform, w.leavesVoice)]),
        ],
      ),
    );
  }
}

/// What the phone is for.
class UsePage extends StatelessWidget {
  const UsePage({super.key, required this.onBack, required this.onControls, required this.onControlled});
  final VoidCallback onBack, onControls, onControlled;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return PhoneFrame(
      title: w.whichUse,
      onBack: onBack,
      child: Group(
        k: k,
        children: [
          Item(w.useControls, note: w.useControlsHow, sign: Signs.deviceMobile, signSize: 25, leads: true, high: 84, lines: 2, k: k, autofocus: true, onTap: onControls),
          Item(w.useControlled, note: w.useControlledHow, sign: Signs.desktop, signSize: 25, leads: true, high: 84, lines: 2, k: k, onTap: onControlled),
        ],
      ),
    );
  }
}

/// The two keys that it needs. Both can wait.
class FirstKeysPage extends ConsumerWidget {
  const FirstKeysPage({super.key, required this.onBack, required this.onDone});
  final VoidCallback onBack, onDone;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), ready = app.key('claude') == KeyState.good;
    Widget one(String provider, String title, String how) {
      final state = app.key(provider), good = state == KeyState.good;
      return Group(
        k: k,
        children: [
          Padding(
            padding: EdgeInsets.fromLTRB(16 * k, 16 * k, 16 * k, good ? 16 * k : 6 * k),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        title,
                        style: type(19 * k, title, weight: FontWeight.w600, height: 24 / 19),
                      ),
                    ),
                    if (state != KeyState.none)
                      Padding(
                        padding: EdgeInsetsDirectional.only(start: 10 * k),
                        child: Row(
                          children: [
                            if (good)
                              Padding(
                                padding: EdgeInsetsDirectional.only(end: 6 * k),
                                child: Icon(Signs.checkBold, size: 16 * k, color: Tone.good),
                              ),
                            Text(
                              w.keyState(state),
                              style: type(15 * k, w.keyState(state), color: good || state == KeyState.checking ? Tone.second : Tone.warm, height: 20 / 15),
                            ),
                          ],
                        ),
                      ),
                  ],
                ),
                SizedBox(height: 4 * k),
                Text(
                  bound(how),
                  style: type(15 * k, how, color: Tone.second, height: 21 / 15),
                ),
                if (!good) ...[
                  SizedBox(height: 14 * k),
                  KeyBox(provider, key: ValueKey(provider), autofocus: false, kept: false, k: k),
                  SizedBox(height: 2, child: BusyLine(on: state == KeyState.checking)),
                ],
              ],
            ),
          ),
        ],
      );
    }

    return PhoneFrame(
      title: w.keys,
      onBack: onBack,
      foot: TalkBar(
        k: k,
        main: WideKey(ready ? w.next : w.later, k: k, onTap: onDone),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          one('claude', w.claudeKey, w.claudeKeyHow),
          SizedBox(height: 14 * k),
          one('fish', w.voiceKey, w.voiceKeyHow),
        ],
      ),
    );
  }
}
