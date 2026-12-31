import 'package:flutter/widgets.dart';

import '../../core/model.dart';
import '../../design/entry.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';

/// The modes, from the strictest to the freest. The chosen one says what it means, and the others too where there is room.
class Modes extends StatelessWidget {
  const Modes({super.key, required this.mode, required this.all, required this.onPick, required this.size, required this.high, required this.roomy, this.autofocus = false});
  final Mode mode;
  final List<Mode> all;
  final ValueChanged<Mode> onPick;
  final double size, high;
  final bool roomy, autofocus;

  /// Full access is given only to a computer that is connected, and never kept.
  static final kept = [
    for (final m in Mode.values)
      if (m != Mode.full) m,
  ];

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final m in all)
          AnimatedSize(
            duration: Calm.of(context) ? Duration.zero : Motion.short,
            curve: Motion.enter,
            alignment: Alignment.topCenter,
            child: Entry(
              w.modeName(m),
              note: roomy || m == mode ? w.modeHow(m) : null,
              selected: m == mode,
              autofocus: autofocus && m == mode,
              size: size,
              high: high,
              onTap: () => onPick(m),
            ),
          ),
      ],
    );
  }
}
