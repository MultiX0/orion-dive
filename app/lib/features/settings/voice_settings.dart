import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/field.dart';
import '../../design/frame.dart';
import '../../design/page.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import 'keys_settings.dart';
import 'voice_page.dart';

/// Who listens and speaks, and how.
class VoiceSettings extends ConsumerWidget {
  const VoiceSettings({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), s = app.settings, notifier = ref.read(appProvider.notifier);
    void voice(Json patch) => notifier.change({'voice': patch});
    final id = s.voiceOf(s.voiceProvider);
    final known = app.voices[s.voiceProvider]?.where((v) => v.id == id).firstOrNull;
    const languages = ['auto', 'ar', 'en'];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final p in voiceProviders)
          Entry(
            providerName(p),
            value: app.key(p) == KeyState.none ? w.keyState(KeyState.none) : w.keyState(app.key(p)),
            dot: keyColor(app.key(p)),
            selected: p == s.voiceProvider,
            size: 22 * k,
            high: 48 * k,
            onTap: () => voice({'provider': p}),
          ),
        SizedBox(height: 12 * k),
        Entry(
          w.voice,
          value: id.isEmpty ? w.usualVoice : known?.name ?? id,
          leads: true,
          size: 22 * k,
          high: 48 * k,
          onTap: app.key(s.voiceProvider) == KeyState.none ? null : () => show<void>(context, VoicesScreen(s.voiceProvider)),
        ),
        Entry(w.speak, note: w.speakHow, value: s.speak ? w.on : w.off, toggled: s.speak, size: 22 * k, onTap: () => voice({'speak': !s.speak})),
        Entry(
          w.openMicrophone,
          note: w.openMicrophoneHow,
          value: s.handsFree ? w.on : w.off,
          toggled: s.handsFree,
          size: 22 * k,
          onTap: () {
            if (!s.handsFree && !System.hears) System.allowMicrophone();
            voice({'hands_free': !s.handsFree});
          },
        ),
        Entry(
          w.speechLanguage,
          value: switch (s.voiceLanguage) {
            'ar' => 'العربية',
            'en' => 'English',
            _ => w.automatic,
          },
          size: 22 * k,
          high: 48 * k,
          onTap: () => voice({'language': languages[(languages.indexOf(s.voiceLanguage) + 1) % languages.length]}),
        ),
      ],
    );
  }
}

/// The voices of one provider, found by typing a part of the name.
class VoicesScreen extends ConsumerStatefulWidget {
  const VoicesScreen(this.provider, {super.key});
  final String provider;
  @override
  ConsumerState<VoicesScreen> createState() => _VoicesScreenState();
}

class _VoicesScreenState extends ConsumerState<VoicesScreen> {
  final _text = TextEditingController();

  @override
  void initState() {
    super.initState();
    Future.microtask(() => ref.read(appProvider.notifier).listVoices(widget.provider));
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), id = app.settings.voiceOf(widget.provider);
    final all = app.voices[widget.provider], wanted = _text.text.trim().toLowerCase();
    final list = [
      for (final v in all ?? const <VoiceName>[])
        if (wanted.isEmpty || v.name.toLowerCase().contains(wanted) || v.languages.any((l) => l.toLowerCase().startsWith(wanted))) v,
    ];
    void choose(String voice) {
      ref.read(appProvider.notifier).change({
        'voice': {
          'ids': {widget.provider: voice},
        },
      });
      Navigator.of(context).maybePop();
    }

    if (!Room.of(context).wide) {
      return VoicesPage(
        provider: widget.provider,
        search: _text,
        onChanged: (_) => setState(() {}),
        list: list,
        waits: all == null,
        now: id,
        wanted: wanted,
        onPick: choose,
      );
    }
    return Frame(
      title: providerName(widget.provider),
      scroll: false,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Field(controller: _text, hint: w.searchVoices, size: 22 * k, onChanged: (_) => setState(() {})),
          SizedBox(height: 8 * k),
          Expanded(
            child: ListView(
              padding: EdgeInsets.only(bottom: 30 * k + MediaQuery.viewInsetsOf(context).bottom),
              children: [
                if (wanted.isEmpty) Entry(w.usualVoice, selected: id.isEmpty, size: 22 * k, high: 50 * k, onTap: () => choose('')),
                for (final v in list)
                  Entry(
                    v.name,
                    value: v.languages.map((l) => l.toUpperCase()).take(4).join(' '),
                    selected: v.id == id,
                    size: 22 * k,
                    high: 50 * k,
                    onTap: () => choose(v.id),
                  ),
                if (all == null)
                  Padding(
                    padding: EdgeInsets.only(top: 10 * k),
                    child: Text(w.keyState(KeyState.checking), style: sans(18 * k, color: Tone.off)),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
