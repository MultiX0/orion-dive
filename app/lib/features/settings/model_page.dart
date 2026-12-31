import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/glass.dart';
import '../../design/glyphs.dart';
import '../../design/item.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/room.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import 'model_settings.dart';

/// How careful the work is done, and how much it may cost.
class ModelPage extends ConsumerWidget {
  const ModelPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, s = ref.watch(appProvider.select((a) => a.settings)), care = Care.of(s);
    final set = ref.read(appProvider.notifier);
    String how(String model, String effort) => effort == 'high' ? w.both(modelName(model), w.highEffort) : apart(modelName(model));
    return PhoneFrame(
      title: w.model,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            from: 16,
            children: [
              for (final c in Care.values)
                Item(
                  w.care(c),
                  note: '${w.careFor(c)}\n${how(c.model, c.effort)}',
                  selected: c == care,
                  high: 84,
                  k: k,
                  onTap: () => set.change({'model': c.model, 'effort': c.effort}),
                ),
              if (care == null) Item(w.ownChoice, note: how(s.model, s.effort), selected: true, high: 70, k: k, onTap: () {}),
            ],
          ),
          SizedBox(height: 14 * k),
          Group(
            k: k,
            children: [
              Padding(
                padding: EdgeInsets.fromLTRB(16 * k, 14 * k, 16 * k, 16 * k),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(w.limit, style: type(17 * k, w.limit, height: 22 / 17)),
                    Text(w.limitHow, style: small(k, w.limitHow)),
                    SizedBox(height: 12 * k),
                    _Limit(s.limitUsd, onPick: (v) => set.change({'limit_usd': v}), k: k),
                  ],
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// A sum of money with a step down and a step up.
class _Limit extends StatelessWidget {
  const _Limit(this.now, {required this.onPick, required this.k});
  final double now, k;
  final ValueChanged<double> onPick;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context),
        less = ModelSettings.limits.where((l) => l < now - 0.001).lastOrNull,
        more = ModelSettings.limits.where((l) => l > now + 0.001).firstOrNull;
    Widget step(Glyph glyph, String label, double? to) => Press(
      onTap: to == null ? null : () => onPick(to),
      label: label,
      min: Size(64 * k, 52 * k),
      builder: (context, t) => GlyphView(glyph, size: 22 * k, color: to == null ? Tone.off : (t.lit ? Tone.text : Tone.accent)),
    );
    return DecoratedBox(
      decoration: BoxDecoration(color: const Color(0x52000000), borderRadius: BorderRadius.circular(14 * k)),
      child: Row(
        children: [
          step(Glyph.minus, '${w.limit} -', less),
          Expanded(
            child: Semantics(
              liveRegion: true,
              child: AnimatedSwitcher(
                duration: Motion.quick,
                child: FittedBox(
                  key: ValueKey(now),
                  fit: BoxFit.scaleDown,
                  child: Text(
                    w.usd(now),
                    style: display(27 * k, height: 32 / 27),
                    maxLines: 1,
                    textDirection: TextDirection.ltr,
                  ),
                ),
              ),
            ),
          ),
          step(Glyph.plus, '${w.limit} +', more),
        ],
      ),
    );
  }
}
