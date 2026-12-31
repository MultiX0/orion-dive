import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/below.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../history/history_screen.dart';
import '../memory/memory_screen.dart';
import '../session/modes.dart';
import '../settings/settings_page.dart';
import 'device_screen.dart';

/// One other device on a phone: its name here, and what is known or allowed.
class ComputerPage extends ConsumerWidget {
  const ComputerPage(this.device, {super.key, required this.guest});
  final Device device;

  /// It controls this phone, not the other way round.
  final bool guest;

  Future<void> _remove(BuildContext context, WidgetRef ref) async {
    final w = Words.of(context), both = !guest && ref.read(appProvider).guests.isNotEmpty;
    final sure = await askBelow(
      context,
      title: w.removeWhat(device.name),
      // The same computer can stand in both lists, and nothing here knows it.
      text: guest ? w.removeGuestHow(phone: onAPhone) : [w.removeHow, if (both) w.guestsIn(phone: onAPhone)].join(' '),
      yes: w.slideToRemove,
      no: w.keepIt,
      slide: Signs.trash,
    );
    if (!sure || !context.mounted) return;
    ref.read(appProvider.notifier).forget(device.id);
    await Navigator.of(context).maybePop();
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), set = ref.read(appProvider.notifier), now = ref.watch(nowProvider)(), d = device;
    final starts = app.settings.startWith == d.id, used = d.seen == null ? (guest ? w.neverSeen : w.neverOpened) : w.usedAgo(w.ago(d.seen!, now));
    final about = guest && app.host.guest == d.id
        ? w.connectedNow
        : (d.os == Os.other ? used : w.both(Words.system(d.os), used.replaceRange(0, 1, used[0].toLowerCase())));
    return PhoneFrame(
      title: d.name,
      note: about,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            children: [WriteRow(w.name, text: d.name, onDone: (name) => set.rename(d.id, name), k: k)],
          ),
          SizedBox(height: 14 * k),
          Group(
            k: k,
            children: guest
                ? [
                    Item(
                      w.viewOnly,
                      sign: Signs.eye,
                      signSize: 25,
                      toggled: d.viewOnly,
                      high: 62,
                      k: k,
                      onTap: () => set.setGuest(d.id, viewOnly: !d.viewOnly),
                    ),
                  ]
                : [
                    Item(
                      w.mode,
                      value: w.modeName(d.mode),
                      sign: Signs.shieldCheck,
                      signSize: 25,
                      leads: true,
                      high: 62,
                      k: k,
                      onTap: () => show<void>(context, ModeScreen(d.id)),
                    ),
                    Item(w.history, sign: Signs.clockCounterClockwise, signSize: 25, leads: true, high: 62, k: k, onTap: () => show<void>(context, HistoryScreen(d.id))),
                    Item(
                      w.memory,
                      sign: Signs.notebook,
                      signSize: 25,
                      leads: true,
                      high: 62,
                      k: k,
                      onTap: () => show<void>(context, MemoryScreen(device: d)),
                    ),
                    Item(w.startWith, sign: Signs.power, signSize: 25, toggled: starts, high: 62, k: k, onTap: () => set.change({'start_with': starts ? '' : d.id})),
                  ],
          ),
          SizedBox(height: 14 * k),
          Group(
            k: k,
            children: [Item(w.remove, sign: Signs.trash, signSize: 25, signColor: Tone.warm, color: Tone.warm, high: 62, k: k, onTap: () => _remove(context, ref))],
          ),
        ],
      ),
    );
  }
}

/// How freely Orion works on one computer, on a phone.
class ModePage extends StatelessWidget {
  const ModePage({super.key, required this.now, required this.onPick});
  final Mode now;
  final ValueChanged<Mode> onPick;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return PhoneFrame(
      title: w.mode,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            from: 16,
            children: [for (final m in Modes.kept) Item(w.modeName(m), note: w.modeHow(m), selected: m == now, high: 70, k: k, onTap: () => onPick(m))],
          ),
          Footnote(w.fullHow, k: k),
        ],
      ),
    );
  }
}
