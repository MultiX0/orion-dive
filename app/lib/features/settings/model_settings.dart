import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/measure.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';

/// How careful the work is done, and how much it may cost.
class ModelSettings extends ConsumerWidget {
  const ModelSettings({super.key});
  static const limits = [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 20.0, 50.0];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), room = Room.of(context), k = room.k, s = ref.watch(appProvider.select((a) => a.settings)), app = ref.read(appProvider.notifier);
    final care = Care.of(s);
    String exact(String model, String effort) => effort == 'high' ? w.both(modelName(model), w.highEffort) : apart(modelName(model));
    final how = Text(bound(w.limitHow), style: sans(17 * k, color: Tone.second));
    void limit(double v) => app.change({'limit_usd': v});
    final less = limits.where((l) => l < s.limitUsd - 0.001), more = limits.where((l) => l > s.limitUsd + 0.001);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final c in Care.values)
          Entry(
            w.care(c),
            note: '${w.careFor(c)}\n${exact(c.model, c.effort)}',
            selected: c == care,
            size: 23 * k,
            onTap: () => app.change({'model': c.model, 'effort': c.effort}),
          ),
        if (care == null) Entry(w.ownChoice, note: exact(s.model, s.effort), selected: true, size: 23 * k, onTap: () {}),
        SizedBox(height: 18 * k),
        Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(w.limit, style: large(23 * k, w.limit)),
                  if (room.wide) how,
                ],
              ),
            ),
            SizedBox(width: 12 * k),
            // A price is written the same way round in both languages.
            Directionality(
              textDirection: TextDirection.ltr,
              child: Row(
                children: [
                  Sign(Glyph.minus, label: '${w.limit} -', onTap: less.isEmpty ? null : () => limit(less.last), size: 24 * k),
                  SizedBox(
                    width: 96 * k,
                    child: Semantics(
                      liveRegion: true,
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Text(w.usd(s.limitUsd), style: display(36 * k), maxLines: 1),
                      ),
                    ),
                  ),
                  Sign(Glyph.plus, label: '${w.limit} +', onTap: more.isEmpty ? null : () => limit(more.first), size: 24 * k),
                ],
              ),
            ),
          ],
        ),
        if (!room.wide) how,
      ],
    );
  }
}
