import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import 'settings_screen.dart';
import 'voice_settings.dart';

/// Who listens and speaks, with which voice, and in which language.
class VoicePage extends ConsumerWidget {
  const VoicePage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), s = app.settings, set = ref.read(appProvider.notifier);
    void voice(Json patch) => set.change({'voice': patch});
    final p = s.voiceProvider, id = s.voiceOf(p), name = app.voices[p]?.where((v) => v.id == id).firstOrNull?.name;
    final missing = Fault(Place.voice, app.key(p) == KeyState.none ? Trouble.noKey : Trouble.keyRefused),
        silent = app.key(p) == KeyState.none || app.key(p) == KeyState.refused;
    return PhoneFrame(
      title: w.voice,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            from: 16,
            children: [
              for (final v in voiceProviders)
                Item(
                  providerName(v),
                  note: app.key(v) == KeyState.good ? '' : w.keyState(app.key(v)),
                  selected: v == p,
                  high: 62,
                  k: k,
                  onTap: () => voice({'provider': v}),
                ),
            ],
          ),
          if (silent)
            Row(
              children: [
                Expanded(
                  child: Footnote(
                    w.trouble(missing, machine: '', voice: providerName(p), limit: 0),
                    color: Tone.warm,
                    k: k,
                  ),
                ),
                Padding(
                  padding: EdgeInsets.only(top: 10 * k),
                  child: SmallKey(
                    w.remedy(missing)!,
                    k: k,
                    onTap: () => show<void>(context, SettingsScreen(start: Section.keys, provider: p)),
                  ),
                ),
              ],
            ),
          SizedBox(height: 14 * k),
          Group(
            k: k,
            from: 16,
            children: [
              Item(
                w.voice,
                value: id.isEmpty ? w.usualVoice : name ?? '',
                leads: true,
                high: 62,
                k: k,
                color: silent ? Tone.third : Tone.text,
                onTap: silent ? null : () => show<void>(context, VoicesScreen(p)),
              ),
              Choice(
                w.speechLanguage,
                values: const ['auto', 'ar', 'en'],
                now: s.voiceLanguage,
                name: (l) => switch (l) {
                  'ar' => 'العربية',
                  'en' => 'English',
                  _ => w.automatic,
                },
                k: k,
                onPick: (l) => voice({'language': l}),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// The voices of one provider on a phone.
class VoicesPage extends StatelessWidget {
  const VoicesPage({
    super.key,
    required this.provider,
    required this.search,
    required this.onChanged,
    required this.list,
    required this.waits,
    required this.now,
    required this.wanted,
    required this.onPick,
  });
  final String provider, now, wanted;
  final TextEditingController search;
  final ValueChanged<String> onChanged, onPick;
  final List<VoiceName> list;

  /// The provider has not answered yet.
  final bool waits;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, usual = wanted.isEmpty ? 1 : 0, count = usual + list.length;
    Widget note(String text) => SliverToBoxAdapter(child: Footnote(text, k: k, top: 14));
    return PhoneFrame(
      title: w.voice,
      slivers: [
        SliverToBoxAdapter(
          child: Padding(
            padding: EdgeInsets.only(bottom: 14 * k),
            child: WriteBox(controller: search, hint: w.searchVoices, sign: Signs.magnifyingGlass, autofocus: false, onChanged: onChanged, k: k),
          ),
        ),
        if (count > 0)
          LongGroup(
            k: k,
            from: 16,
            count: count,
            row: (context, i) {
              if (i < usual) return Item(w.usualVoice, selected: now.isEmpty, high: 58, k: k, onTap: () => onPick(''));
              final v = list[i - usual];
              return Item(v.name, value: _languages(v), selected: v.id == now, high: 58, k: k, onTap: () => onPick(v.id));
            },
          ),
        if (waits) note(w.keyState(KeyState.checking)) else if (list.isEmpty && wanted.isNotEmpty) note(w.noVoice),
      ],
    );
  }

  static String _languages(VoiceName v) => apart(v.languages.map((l) => l.toUpperCase()).take(3).join(' '));
}
