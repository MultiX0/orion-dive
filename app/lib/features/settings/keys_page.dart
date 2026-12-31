import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import 'keys_settings.dart';

/// The keys of the providers, and whether they work. A row opens where it stands.
class KeysPage extends ConsumerStatefulWidget {
  const KeysPage({super.key, this.open});
  final String? open;
  @override
  ConsumerState<KeysPage> createState() => _KeysPageState();
}

class _KeysPageState extends ConsumerState<KeysPage> {
  late String? _open = widget.open;

  static Color _light(KeyState s) => switch (s) {
    KeyState.good => Tone.good,
    KeyState.checking => Tone.accent,
    KeyState.none => const Color(0x38BED8E8),
    _ => Tone.warm,
  };

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider);
    // A key that was accepted needs no field any more.
    ref.listen(appProvider.select((a) => _open == null ? null : a.key(_open!)), (before, now) {
      if (now == KeyState.good && before == KeyState.checking) setState(() => _open = null);
    });
    return PhoneFrame(
      title: w.keys,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            from: 40,
            children: [
              for (final p in keyProviders)
                Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Item(
                      providerName(p),
                      value: w.keyState(app.key(p)),
                      lead: AnimatedContainer(
                        duration: Motion.short,
                        width: 10 * k,
                        height: 10 * k,
                        decoration: BoxDecoration(shape: BoxShape.circle, color: _light(app.key(p))),
                      ),
                      end: AnimatedRotation(
                        turns: _open == p ? 0.5 : 0,
                        duration: Calm.of(context) ? Duration.zero : Motion.short,
                        curve: Motion.enter,
                        child: Icon(Signs.caretDownBold, size: 13 * k, color: Tone.third),
                      ),
                      high: 64,
                      k: k,
                      onTap: () => setState(() => _open = _open == p ? null : p),
                    ),
                    AnimatedSize(
                      duration: Calm.of(context) ? Duration.zero : Motion.short,
                      curve: Motion.enter,
                      alignment: Alignment.topCenter,
                      child: _open == p
                          ? Padding(
                              padding: EdgeInsets.fromLTRB(16 * k, 0, 16 * k, 8 * k),
                              child: KeyBox(p, key: ValueKey(p), k: k),
                            )
                          : const SizedBox(width: double.infinity),
                    ),
                  ],
                ),
            ],
          ),
          Footnote(
            app.unsaved
                ? w.trouble(const Fault(Place.key, Trouble.notStored), machine: '', voice: '', limit: 0)
                : app.keys.values.any((e) => e.inFile)
                ? w.keysInFile
                : w.keysHow,
            color: app.unsaved ? Tone.warm : Tone.second,
            k: k,
          ),
        ],
      ),
    );
  }
}

/// A place for one key. It is sent off as soon as it is pasted.
class KeyBox extends ConsumerStatefulWidget {
  const KeyBox(this.provider, {super.key, this.autofocus = true, this.kept = true, required this.k});
  final String provider;
  final bool autofocus;

  /// A key that is there can be checked again, and removed.
  final bool kept;
  final double k;
  @override
  ConsumerState<KeyBox> createState() => _KeyBoxState();
}

class _KeyBoxState extends ConsumerState<KeyBox> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _done(String value) {
    final v = value.trim();
    if (v.isEmpty) return;
    ref.read(appProvider.notifier).setKey(widget.provider, v);
    FocusScope.of(context).unfocus();
  }

  Future<void> _paste() async {
    final v = (await Clipboard.getData(Clipboard.kTextPlain))?.text?.trim() ?? '';
    if (v.isEmpty || !mounted) return;
    _text.text = v;
    _done(v);
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = widget.k, state = ref.watch(appProvider.select((a) => a.key(widget.provider))), set = ref.read(appProvider.notifier);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        WriteBox(
          controller: _text,
          hint: w.pasteKey,
          secret: true,
          autofocus: widget.autofocus,
          onDone: _done,
          end: SmallKey(w.paste, onTap: _paste, k: k),
          k: k,
        ),
        // Who has a key that works knows where it is from.
        if (!widget.kept || state != KeyState.good && state != KeyState.checking)
          Container(
            constraints: BoxConstraints(minHeight: 40 * k),
            padding: EdgeInsets.fromLTRB(14 * k, 8 * k, 14 * k, 4 * k),
            alignment: AlignmentDirectional.centerStart,
            child: Text(w.keyFrom(keyPlace(widget.provider)), style: small(k, w.back)),
          ),
        if (widget.kept && state != KeyState.none)
          Padding(
            padding: EdgeInsets.symmetric(horizontal: 4 * k),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                SmallKey(w.checkAgain, onTap: state == KeyState.checking ? null : () => set.checkKey(widget.provider), k: k),
                SmallKey(w.remove, onTap: () => set.setKey(widget.provider, ''), color: Tone.warm, k: k),
              ],
            ),
          ),
      ],
    );
  }
}
