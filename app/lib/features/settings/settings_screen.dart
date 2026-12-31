import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../design/entry.dart';
import '../../design/frame.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import 'about.dart';
import 'about_page.dart';
import 'device_settings.dart';
import 'devices_page.dart';
import 'display_page.dart';
import 'display_settings.dart';
import 'keys_page.dart';
import 'keys_settings.dart';
import 'language_page.dart';
import 'model_page.dart';
import 'model_settings.dart';
import 'settings_page.dart';
import 'voice_page.dart';
import 'voice_settings.dart';

enum Section { model, keys, voice, device, display, language, about }

/// All settings. Beside each other where there is room, one after the other on a phone.
class SettingsScreen extends ConsumerStatefulWidget {
  const SettingsScreen({super.key, this.start, this.provider});
  final Section? start;

  /// The key that is asked for.
  final String? provider;
  @override
  ConsumerState<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends ConsumerState<SettingsScreen> {
  late Section? _now = widget.start;

  /// The ones beside each other. On a phone the language has a page of its own.
  static const _beside = [Section.model, Section.keys, Section.voice, Section.device, Section.display, Section.about];

  static String _name(Words w, Section s) => switch (s) {
    Section.model => w.model,
    Section.keys => w.keys,
    Section.voice => w.voice,
    Section.device => w.thisDevice,
    Section.display || Section.language => w.display,
    Section.about => w.about,
  };

  Widget _content(Section s) => switch (s) {
    Section.model => const ModelSettings(),
    Section.keys => KeysSettings(open: widget.provider),
    Section.voice => const VoiceSettings(),
    Section.device => const DeviceSettings(),
    Section.display || Section.language => const DisplaySettings(),
    Section.about => const About(),
  };

  Widget _page(Section? s) => switch (s) {
    null => const SettingsPage(),
    Section.model => const ModelPage(),
    Section.keys => KeysPage(open: widget.provider),
    Section.voice => const VoicePage(),
    Section.device => const DevicesPage(),
    Section.display => const DisplayPage(),
    Section.language => const LanguagePage(),
    Section.about => const AboutPage(),
  };

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), room = Room.of(context), k = room.k, now = _now;
    if (!room.wide) {
      // Something can be chosen here only while the phone lies on its side. From there "Back" leads to the first page.
      return PopScope(
        canPop: widget.start != null || now == null,
        onPopInvokedWithResult: (popped, _) {
          if (!popped) setState(() => _now = null);
        },
        child: _page(now),
      );
    }
    final chosen = now == Section.language ? Section.display : now ?? Section.model;
    return Frame(
      title: w.settings,
      scroll: false,
      child: Columns(
        share: 0.3,
        first: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final s in _beside)
                Entry(
                  _name(w, s),
                  size: 21 * k,
                  high: 47 * k,
                  autofocus: s == chosen && widget.provider == null,
                  color: s == chosen ? Tone.accent : Tone.second,
                  onTap: () => setState(() => _now = s),
                ),
            ],
          ),
        ),
        second: AnimatedSwitcher(
          duration: Motion.short,
          switchInCurve: const Interval(0.3, 1, curve: Motion.enter),
          switchOutCurve: const Interval(0.7, 1),
          layoutBuilder: (now, before) => Stack(alignment: Alignment.topCenter, children: [...before, ?now]),
          child: SingleChildScrollView(
            key: ValueKey(chosen),
            padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(context).bottom + 40 * k),
            child: _content(chosen),
          ),
        ),
      ),
    );
  }
}
