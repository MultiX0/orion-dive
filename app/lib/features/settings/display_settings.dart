import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/frame.dart';
import '../../words/words.dart';

/// The language and the look.
class DisplaySettings extends ConsumerWidget {
  const DisplaySettings({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, s = ref.watch(appProvider.select((a) => a.settings)), devices = ref.watch(appProvider.select((a) => a.devices));
    final app = ref.read(appProvider.notifier);
    const languages = ['system', 'en', 'ar'], pictures = ['auto', 'sharp', 'saving'];
    T after<T>(List<T> all, T now) => all[(all.indexOf(now) + 1) % all.length];
    final starts = ['', for (final d in devices) d.id];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final l in languages)
          Entry(
            switch (l) {
              'en' => 'English',
              'ar' => 'العربية',
              _ => w.asSystem,
            },
            selected: s.language == l,
            size: 22 * k,
            high: 47 * k,
            onTap: () => app.change({'language': l}),
          ),
        SizedBox(height: 10 * k),
        Entry(w.calm, note: w.calmHow, value: s.calm ? w.on : w.off, toggled: s.calm, size: 22 * k, onTap: () => app.change({'calm': !s.calm})),
        Entry(w.marks, note: w.marksHow, value: s.marks ? w.on : w.off, toggled: s.marks, size: 22 * k, onTap: () => app.change({'marks': !s.marks})),
        Entry(w.picture, value: w.pictureKind(s.picture), size: 22 * k, high: 48 * k, onTap: () => app.change({'picture': after(pictures, s.picture)})),
        if (devices.isNotEmpty)
          Entry(
            w.startWith,
            value: devices.where((d) => d.id == s.startWith).firstOrNull?.name ?? w.nothing,
            size: 22 * k,
            high: 48 * k,
            onTap: () => app.change({'start_with': after(starts, s.startWith)}),
          ),
      ],
    );
  }
}
