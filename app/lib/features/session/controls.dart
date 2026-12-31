import 'package:flutter/widgets.dart';

import '../../design/glyphs.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';

/// A tap opens or closes the microphone, holding it talks for as long as it is held.
class TalkButton extends StatelessWidget {
  const TalkButton({super.key, required this.on, required this.speech, required this.size, required this.onTap, required this.onHold, this.ringed = false});
  final bool on, speech, ringed;
  final double size;

  /// Null while nobody is there to talk to.
  final VoidCallback? onTap;
  final ValueChanged<bool>? onHold;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return Semantics(
      toggled: on,
      child: Press(
        label: on ? w.microphoneOn : w.talk,
        onTap: onTap,
        onHold: onHold,
        min: Size.square(size),
        builder: (context, t) {
          final live = on || t.down;
          final color = onTap == null
              ? Tone.off
              : speech || t.lit
              ? Tone.accent
              : live
              ? Tone.text
              : Tone.afloat;
          final sign = AnimatedSwitcher(
            duration: Motion.quick,
            child: GlyphView(live ? Glyph.mic : Glyph.micOff, key: ValueKey(live), size: ringed ? size * 0.4 : size * 0.52, color: color, edged: !ringed),
          );
          if (!ringed) {
            return Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const SizedBox(height: 6),
                sign,
                const SizedBox(height: 4),
                SizedBox(
                  width: size * 0.44,
                  child: Hairline(lit: t.focus, dark: true),
                ),
              ],
            );
          }
          return AnimatedContainer(
            duration: Motion.quick,
            width: size,
            height: size,
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              color: speech ? const Color(0x3DA8CCD8) : const Color(0x73090B10),
              border: Border.all(
                color: speech || t.focus
                    ? Tone.accent
                    : live
                    ? const Color(0xB3A8CCD8)
                    : const Color(0x52A8CCD8),
                width: speech || t.focus ? 2 : 1.4,
              ),
            ),
            child: Center(child: sign),
          );
        },
      ),
    );
  }
}

class StopButton extends StatelessWidget {
  const StopButton({super.key, required this.k, required this.onTap, this.tall = false, this.align = AlignmentDirectional.centerEnd});
  final double k;
  final VoidCallback onTap;

  /// The word stands under the sign, where there is no room beside it.
  final bool tall;
  final AlignmentGeometry align;
  @override
  Widget build(BuildContext context) {
    final text = Words.of(context).stop;
    return Press(
      onTap: onTap,
      label: text,
      align: tall ? Alignment.center : align,
      builder: (context, t) {
        final color = t.lit ? Tone.accent : Tone.text;
        final sign = GlyphView(Glyph.stop, size: 26 * k, color: color, edged: true),
            word = Text(
              text,
              style: large((tall ? 14 : 21) * k, text, color: color, height: 1.35).copyWith(shadows: const [Shadow(blurRadius: 7, color: Color(0xE609090B))]),
              maxLines: 1,
            );
        return Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const SizedBox(height: 4),
            tall
                ? Column(mainAxisSize: MainAxisSize.min, children: [sign, word])
                : Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      sign,
                      SizedBox(width: 5 * k),
                      Flexible(child: word),
                    ],
                  ),
            const SizedBox(height: 2),
            SizedBox(
              width: 60 * k,
              child: Hairline(lit: t.focus, dark: true),
            ),
          ],
        );
      },
    );
  }
}
