import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/field.dart';
import '../../design/frame.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';

/// Where each provider hands out its keys.
String keyPlace(String provider) => switch (provider) {
  'claude' => 'platform.claude.com',
  'fish' => 'fish.audio',
  'elevenlabs' => 'elevenlabs.io',
  'deepgram' => 'console.deepgram.com',
  _ => 'platform.openai.com',
};

Color keyColor(KeyState s) => switch (s) {
  KeyState.good => Tone.good,
  KeyState.checking => Tone.accent,
  KeyState.none => Tone.line,
  _ => Tone.text,
};

/// The keys of the providers and whether they work.
class KeysSettings extends ConsumerStatefulWidget {
  const KeysSettings({super.key, this.open});
  final String? open;
  @override
  ConsumerState<KeysSettings> createState() => _KeysSettingsState();
}

class _KeysSettingsState extends ConsumerState<KeysSettings> {
  late String? _open = widget.open;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider);
    // A key that was accepted needs no field any more.
    ref.listen(appProvider.select((a) => _open == null ? null : a.key(_open!)), (before, now) {
      if (now == KeyState.good && before == KeyState.checking) setState(() => _open = null);
    });
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final p in keyProviders) ...[
          Entry(
            providerName(p),
            value: w.keyState(app.key(p)),
            dot: keyColor(app.key(p)),
            size: 23 * k,
            high: 50 * k,
            onTap: () => setState(() => _open = _open == p ? null : p),
          ),
          AnimatedSize(
            duration: Calm.of(context) ? Duration.zero : Motion.short,
            curve: Motion.enter,
            alignment: Alignment.topCenter,
            child: _open == p
                ? Padding(
                    padding: EdgeInsets.only(bottom: 14 * k),
                    child: KeyField(p, key: ValueKey(p), removable: app.key(p) != KeyState.none),
                  )
                : const SizedBox(width: double.infinity),
          ),
        ],
        if (app.unsaved)
          Note(
            w.trouble(const Fault(Place.key, Trouble.notStored), machine: '', voice: '', limit: 0),
            top: 14,
            color: Tone.text,
          )
        else
          Note(app.keys.values.any((e) => e.inFile) ? w.keysInFile : w.keysHow, top: 14),
      ],
    );
  }
}

/// A place for one key. It is sent off as soon as it is pasted.
class KeyField extends ConsumerStatefulWidget {
  const KeyField(this.provider, {super.key, this.removable = false, this.autofocus = true});
  final String provider;
  final bool removable, autofocus;
  @override
  ConsumerState<KeyField> createState() => _KeyFieldState();
}

class _KeyFieldState extends ConsumerState<KeyField> {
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
  }

  Future<void> _paste() async {
    final v = (await Clipboard.getData(Clipboard.kTextPlain))?.text?.trim() ?? '';
    if (v.isEmpty || !mounted) return;
    _text.text = v;
    _done(v);
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.baseline,
          textBaseline: TextBaseline.alphabetic,
          children: [
            Expanded(
              child: Field(controller: _text, hint: w.pasteKey, secret: true, autofocus: widget.autofocus, size: 19 * k, onDone: _done, label: w.pasteKey),
            ),
            SizedBox(width: 16 * k),
            Word(w.paste, onTap: _paste, size: 19 * k, color: Tone.accent, lined: false, align: AlignmentDirectional.centerEnd),
          ],
        ),
        SizedBox(height: 4 * k),
        Row(
          children: [
            Expanded(
              child: Text(w.keyFrom(keyPlace(widget.provider)), style: sans(16 * k, color: Tone.second)),
            ),
            if (widget.removable)
              Word(
                w.remove,
                onTap: () => ref.read(appProvider.notifier).setKey(widget.provider, ''),
                size: 17 * k,
                color: Tone.second,
                lined: false,
                align: AlignmentDirectional.centerEnd,
              ),
          ],
        ),
      ],
    );
  }
}
