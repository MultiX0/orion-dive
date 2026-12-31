import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/state.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../words/words.dart';

/// In which language everything is written.
class LanguagePage extends ConsumerWidget {
  const LanguagePage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, now = ref.watch(appProvider.select((a) => a.settings.language));
    return PhoneFrame(
      title: w.language,
      child: Group(
        k: k,
        from: 16,
        children: [
          for (final (l, name) in [('system', w.asSystem), ('en', 'English'), ('ar', 'العربية')])
            Item(name, selected: l == now, high: 62, k: k, onTap: () => ref.read(appProvider.notifier).change({'language': l})),
        ],
      ),
    );
  }
}
