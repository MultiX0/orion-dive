import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/page.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import 'modes.dart';
import 'session_state.dart';

/// Everything that is not talking, typing or stopping, behind the name of the device.
class DeviceMenu extends ConsumerStatefulWidget {
  const DeviceMenu({
    super.key,
    required this.k,
    required this.high,
    required this.keyboard,
    this.modes = false,
    required this.onClose,
    required this.onHands,
    required this.onPick,
    required this.onHistory,
    this.onMemory,
    required this.onSettings,
    required this.onDisconnect,
  });

  /// Height of one entry.
  final double k, high;

  /// Opened with a key, so the next key belongs to the first entry.
  final bool keyboard;

  /// It begins with the list of modes.
  final bool modes;
  final VoidCallback onClose, onHands, onHistory, onSettings, onDisconnect;

  /// Only where there is room for one more entry. Elsewhere the earlier requests lead to it.
  final VoidCallback? onMemory;

  /// A mode that needs a yes.
  final ValueChanged<Mode> onPick;
  @override
  ConsumerState<DeviceMenu> createState() => _DeviceMenuState();
}

class _DeviceMenuState extends ConsumerState<DeviceMenu> {
  late bool _modes = widget.modes;

  /// The next key belongs to the page that has just come.
  late bool _key = widget.keyboard;

  void _turn(bool modes) => setState(() {
    _modes = modes;
    _key = FocusManager.instance.highlightMode == FocusHighlightMode.traditional;
  });

  Widget _list(SessionState s, Words w) {
    final k = widget.k, notifier = ref.read(sessionProvider.notifier);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Press(
          onTap: () => _turn(false),
          label: '${w.back}, ${w.mode}',
          align: AlignmentDirectional.centerStart,
          builder: (context, t) => Row(
            children: [
              Transform.translate(
                offset: Offset((Directionality.of(context) == TextDirection.rtl ? 1 : -1) * 6 * k, 0),
                child: GlyphView(Glyph.back, size: 20 * k, color: t.lit ? Tone.accent : Tone.second),
              ),
              Text(w.mode, style: sans(17 * k, color: t.lit ? Tone.accent : Tone.second)),
            ],
          ),
        ),
        Modes(
          mode: s.mode,
          all: s.connected ? Mode.values : Modes.kept,
          autofocus: _key,
          roomy: switch (Room.of(context).shape) {
            Shape.upright || Shape.desk => true,
            _ => false,
          },
          size: 21 * k,
          high: widget.high,
          onPick: (m) => m == Mode.full && s.mode != m ? widget.onPick(m) : notifier.setMode(m),
        ),
        SizedBox(height: 8 * k),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), s = ref.watch(sessionProvider), settings = ref.watch(appProvider.select((a) => a.settings));
    if (s == null) return const SizedBox();
    final k = widget.k, high = widget.high, app = ref.read(appProvider.notifier), free = !s.watches, hands = s.connected && s.sight == Sight.clear;
    final entries = [
      if (free) ...[
        Entry(w.takeOver, onTap: hands ? widget.onHands : null, size: 21 * k, high: high, autofocus: _key && hands),
        Entry(w.mode, value: w.modeName(s.mode), onTap: () => _turn(true), leads: true, size: 21 * k, high: high, autofocus: _key && !hands),
      ] else
        Entry(w.viewOnly, onTap: null, size: 21 * k, high: high),
      Entry(w.history, onTap: widget.onHistory, size: 21 * k, high: high, autofocus: _key && !free),
      if (widget.onMemory != null && free) Entry(w.memory, onTap: widget.onMemory, size: 21 * k, high: high),
      Entry(w.marks, value: settings.marks ? w.on : w.off, toggled: settings.marks, onTap: () => app.change({'marks': !settings.marks}), size: 21 * k, high: high),
      Entry(
        w.picture,
        value: w.pictureKind(settings.picture),
        onTap: () => app.change({
          'picture': switch (settings.picture) {
            'auto' => 'sharp',
            'sharp' => 'saving',
            _ => 'auto',
          },
        }),
        size: 21 * k,
        high: high,
      ),
      Entry(w.settings, onTap: widget.onSettings, size: 21 * k, high: high),
      Entry(w.disconnect, onTap: widget.onDisconnect, size: 21 * k, high: high, color: Tone.accent),
    ];
    final cost = s.spending;
    return CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.escape): _modes && !widget.modes ? () => _turn(false) : widget.onClose},
      child: AnimatedSwitcher(
        duration: Motion.quick,
        layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.topStart, children: [...before, ?now]),
        child: Fresh(
          key: ValueKey(_modes),
          child: SingleChildScrollView(
            child: _modes
                ? _list(s, w)
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      ...entries,
                      SizedBox(height: 14 * k),
                      Text(w.way(s.link, s.ms), style: sans(16 * k, color: Tone.second, height: 1.5)),
                      if (cost != null && cost.total > 0)
                        Text(w.spent(cost.total, cost.limit > 0 ? cost.limit : settings.limitUsd), style: sans(16 * k, color: Tone.second, height: 1.5)),
                      SizedBox(height: 8 * k),
                    ],
                  ),
          ),
        ),
      ),
    );
  }
}
