import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/state.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../words/words.dart';

/// How good the picture is, what is drawn over it, and how much moves.
class DisplayPage extends ConsumerWidget {
  const DisplayPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, s = ref.watch(appProvider.select((a) => a.settings)), set = ref.read(appProvider.notifier);
    return PhoneFrame(
      title: w.display,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            children: [
              Choice(w.picture, values: const ['auto', 'sharp', 'saving'], now: s.picture, name: w.pictureKind, k: k, onPick: (p) => set.change({'picture': p})),
            ],
          ),
          SizedBox(height: 14 * k),
          Group(
            k: k,
            from: 16,
            children: [
              Item(w.marks, note: w.marksHow, toggled: s.marks, high: 70, lines: 2, k: k, onTap: () => set.change({'marks': !s.marks})),
              Item(w.calm, note: w.calmHow, toggled: s.calm, high: 70, lines: 2, k: k, onTap: () => set.change({'calm': !s.calm})),
            ],
          ),
        ],
      ),
    );
  }
}
