import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../devices/home.dart' show letControl;
import 'settings_screen.dart';

/// Whether this runs on a phone. A narrow window of a computer has the same pages.
bool get onAPhone => defaultTargetPlatform == TargetPlatform.android || defaultTargetPlatform == TargetPlatform.iOS;

/// The settings of the phone: what is changed often on one page, everything else one step behind it.
class SettingsPage extends ConsumerStatefulWidget {
  const SettingsPage({super.key});
  @override
  ConsumerState<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends ConsumerState<SettingsPage> {
  @override
  void initState() {
    super.initState();
    // Only the provider knows what the chosen voice is called.
    final a = ref.read(appProvider), p = a.settings.voiceProvider;
    if (a.settings.voiceOf(p).isNotEmpty && a.voices[p] == null && a.key(p) == KeyState.good) {
      Future.microtask(() => ref.read(appProvider.notifier).listVoices(p));
    }
  }

  void _open(Section s) => show<void>(context, SettingsScreen(start: s));

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), s = app.settings, set = ref.read(appProvider.notifier);
    final provider = providerName(s.voiceProvider), id = s.voiceOf(s.voiceProvider);
    final voice = id.isEmpty ? w.usualVoice : app.voices[s.voiceProvider]?.where((v) => v.id == id).firstOrNull?.name;
    Item row(String text, IconData sign, Section to, {String note = '', String value = '', Widget? end, double high = 70}) =>
        Item(text, note: note, value: value, sign: sign, signSize: 25, end: end, leads: true, high: high, k: k, onTap: () => _open(to));
    Item turn(String text, IconData sign, bool on, VoidCallback act, {String note = ''}) =>
        Item(text, note: note, sign: sign, signSize: 25, toggled: on, high: 70, k: k, onTap: act);
    final gap = SizedBox(height: 14 * k);
    return PhoneFrame(
      title: w.settings,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            children: [
              Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  row(w.model, Signs.cpu, Section.model, value: modelName(s.model).replaceFirst('Claude ', ''), high: 62),
                  Padding(
                    padding: EdgeInsetsDirectional.fromSTEB(55 * k, 0, 16 * k, 14 * k),
                    child: Segments<Care?>(
                      values: Care.values,
                      now: Care.of(s),
                      name: (c) => w.care(c!),
                      k: k,
                      onPick: (c) => set.change({'model': c!.model, 'effort': c.effort}),
                    ),
                  ),
                ],
              ),
              row(
                w.keys,
                Signs.key,
                Section.keys,
                note: w.keysWork(keyProviders.where((p) => app.key(p) == KeyState.good).length, keyProviders.length),
                end: _Dots([for (final p in keyProviders) app.key(p) == KeyState.good], k: k),
              ),
            ],
          ),
          gap,
          Group(
            k: k,
            children: [
              row(w.voice, Signs.waveform, Section.voice, note: voice == null ? provider : w.both(voice, provider)),
              turn(
                w.speak,
                Signs.speakerHigh,
                s.speak,
                () => set.change({
                  'voice': {'speak': !s.speak},
                }),
              ),
              turn(
                w.openMicrophone,
                Signs.microphone,
                s.handsFree,
                () {
                  if (!s.handsFree && !System.hears) System.allowMicrophone();
                  set.change({
                    'voice': {'hands_free': !s.handsFree},
                  });
                },
                note: w.listensWhile,
              ),
            ],
          ),
          gap,
          Group(
            k: k,
            children: [
              if (app.host.possible || app.host.on)
                turn(
                  w.controlThis(phone: onAPhone),
                  Signs.deviceMobile,
                  app.host.on,
                  () => letControl(context, ref, on: !app.host.on),
                  note: w.controlFrom,
                ),
              row(w.devices, Signs.desktop, Section.device),
              row(
                w.language,
                Signs.translate,
                Section.language,
                value: switch (s.language) {
                  'en' => 'English',
                  'ar' => 'العربية',
                  _ => w.asSystem,
                },
              ),
              row(w.display, Signs.slidersHorizontal, Section.display),
              row(w.about, Signs.info, Section.about),
            ],
          ),
        ],
      ),
    );
  }
}

/// One light for each key, and the ones that work are on.
class _Dots extends StatelessWidget {
  const _Dots(this.on, {required this.k});
  final List<bool> on;
  final double k;
  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      for (final (i, good) in on.indexed)
        Padding(
          padding: EdgeInsetsDirectional.only(start: i == 0 ? 0 : 5 * k),
          child: AnimatedContainer(
            duration: Motion.short,
            width: 8 * k,
            height: 8 * k,
            decoration: BoxDecoration(shape: BoxShape.circle, color: good ? Tone.good : const Color(0x38BED8E8)),
          ),
        ),
    ],
  );
}
