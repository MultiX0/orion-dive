import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/field.dart';
import '../../design/frame.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../history/history_screen.dart';
import '../memory/memory_screen.dart';
import '../session/modes.dart';
import 'computer_page.dart';

/// One other device: its name here, and what is known or allowed.
class DeviceScreen extends ConsumerStatefulWidget {
  const DeviceScreen(this.id, {super.key, this.guest = false});
  final String id;

  /// It controls this device, not the other way round.
  final bool guest;
  @override
  ConsumerState<DeviceScreen> createState() => _DeviceScreenState();
}

class _DeviceScreenState extends ConsumerState<DeviceScreen> {
  final _name = TextEditingController();
  bool _sure = false;

  @override
  void initState() {
    super.initState();
    final a = ref.read(appProvider);
    _name.text = (widget.guest ? a.guests : a.devices).where((d) => d.id == widget.id).firstOrNull?.name ?? '';
  }

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _rename(String name) => ref.read(appProvider.notifier).rename(widget.id, name);

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), notifier = ref.read(appProvider.notifier);
    final d = (widget.guest ? app.guests : app.devices).where((d) => d.id == widget.id).firstOrNull;
    final wide = Room.of(context).wide;
    if (d == null) return wide ? Frame(title: _name.text, child: const SizedBox()) : PhoneFrame(title: _name.text, child: const SizedBox());
    if (!wide) return ComputerPage(d, guest: widget.guest);
    final now = ref.watch(nowProvider)(), starts = app.settings.startWith == d.id;
    return Frame(
      title: d.name,
      child: Columns(
        share: 0.62,
        first: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Label(w.name, top: 6),
            Focus(
              canRequestFocus: false,
              onFocusChange: (on) {
                if (!on) _rename(_name.text);
              },
              child: Field(controller: _name, size: 26 * k, autofocus: false, onDone: _rename, label: w.name),
            ),
            SizedBox(height: 14 * k),
            if (widget.guest)
              Entry(
                w.viewOnly,
                value: d.viewOnly ? w.on : w.off,
                toggled: d.viewOnly,
                size: 22 * k,
                high: 50 * k,
                onTap: () => notifier.setGuest(d.id, viewOnly: !d.viewOnly),
              )
            else ...[
              Entry(w.mode, value: w.modeName(d.mode), leads: true, size: 22 * k, high: 50 * k, onTap: () => show<void>(context, ModeScreen(d.id))),
              Entry(w.history, leads: true, size: 22 * k, high: 50 * k, onTap: () => show<void>(context, HistoryScreen(d.id))),
              Entry(
                w.memory,
                leads: true,
                size: 22 * k,
                high: 50 * k,
                onTap: () => show<void>(context, MemoryScreen(device: d)),
              ),
              Entry(
                w.startWith,
                value: starts ? w.on : w.off,
                toggled: starts,
                size: 22 * k,
                high: 50 * k,
                onTap: () => notifier.change({'start_with': starts ? '' : d.id}),
              ),
            ],
          ],
        ),
        second: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Note(d.seen == null ? w.neverSeen : w.seen(w.ago(d.seen!, now)), size: 18, top: 6, bottom: 10),
            AnimatedSwitcher(
              duration: Motion.quick,
              layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.centerStart, children: [...before, ?now]),
              child: _sure
                  ? Row(
                      key: const ValueKey(true),
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        // Under the finger that has just asked for it, so that a second touch changes nothing.
                        Word(w.cancel, size: 22 * k, autofocus: true, align: AlignmentDirectional.centerStart, onTap: () => setState(() => _sure = false)),
                        SizedBox(width: 32 * k),
                        Word(
                          w.remove,
                          size: 22 * k,
                          color: Tone.accent,
                          onTap: () {
                            notifier.forget(d.id);
                            Navigator.of(context).maybePop();
                          },
                        ),
                      ],
                    )
                  : Word(
                      w.remove,
                      key: const ValueKey(false),
                      size: 22 * k,
                      color: Tone.second,
                      lined: false,
                      align: AlignmentDirectional.centerStart,
                      onTap: () => setState(() => _sure = true),
                    ),
            ),
            // The same computer can stand in both lists, and nothing here knows it.
            if (_sure && !widget.guest && app.guests.isNotEmpty) Note(w.guestsWhere, size: 18, top: 8),
          ],
        ),
      ),
    );
  }
}

/// How freely Orion works on one computer. Full access is not among it: that is given while it is connected.
class ModeScreen extends ConsumerWidget {
  const ModeScreen(this.id, {super.key});
  final String id;
  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), room = Room.of(context), k = room.k, d = ref.watch(appProvider.select((a) => a.devices.where((d) => d.id == id).firstOrNull));
    void pick(Mode m) => ref.read(appProvider.notifier).setMode(id, m);
    if (!room.wide) return ModePage(now: d?.mode ?? Mode.ask, onPick: pick);
    return Frame(
      title: w.mode,
      child: Columns(
        share: 0.62,
        first: Modes(mode: d?.mode ?? Mode.ask, all: Modes.kept, roomy: true, size: 23 * k, high: 50 * k, onPick: pick),
        second: Note(w.fullHow, top: 8),
      ),
    );
  }
}
