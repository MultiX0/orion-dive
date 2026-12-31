import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/page.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../memory/memory_screen.dart';
import 'history_page.dart';

class HistoryScreen extends ConsumerWidget {
  const HistoryScreen(this.id, {super.key});
  final String id;
  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), room = Room.of(context), device = ref.watch(appProvider.select((a) => a.devices.where((d) => d.id == id).firstOrNull));
    if (!room.wide) return HistoryPage(id);
    return Frame(
      title: w.history,
      scroll: false,
      end: device == null
          ? null
          : Word(
              w.memory,
              size: 19 * room.k,
              color: Tone.second,
              onTap: () => show<void>(context, MemoryScreen(device: device)),
            ),
      child: HistoryList(id),
    );
  }
}

/// The same list at the side of a large screen.
class HistoryPanel extends StatelessWidget {
  const HistoryPanel({super.key, required this.id, required this.onClose});
  final String id;
  final VoidCallback onClose;

  /// Beside the picture everything is a little smaller than on a page of its own.
  static const smaller = 0.9;
  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k * smaller;
    return Column(
      children: [
        Row(
          children: [
            Expanded(
              child: Text(w.history, style: heading(24 * k, w.history), maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
            Sign(Glyph.close, label: w.close, onTap: onClose, size: 22 * k, color: Tone.second),
          ],
        ),
        SizedBox(height: 8 * k),
        Expanded(child: HistoryList(id, small: true)),
      ],
    );
  }
}

/// Earlier requests, the newest first, under the day on which they were made.
class HistoryList extends ConsumerWidget {
  const HistoryList(this.id, {super.key, this.small = false});
  final String id;
  final bool small;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context),
        k = Room.of(context).k * (small ? HistoryPanel.smaller : 1),
        h = ref.watch(historyProvider(id)),
        list = h.list,
        now = ref.watch(nowProvider)();
    if (list == null) return const SizedBox();
    if (list.isEmpty) return Align(alignment: AlignmentDirectional.topStart, child: Note(w.noHistory, size: 22, top: 12));
    return NotificationListener<ScrollNotification>(
      onNotification: (n) {
        if (n.metrics.extentAfter < 600) ref.read(historyProvider(id).notifier).older();
        return false;
      },
      child: ListView.builder(
        padding: EdgeInsets.only(bottom: 40 * k),
        itemCount: list.length,
        itemBuilder: (context, i) {
          final day = w.day(list[i].time, now), first = i == 0 || w.day(list[i - 1].time, now) != day;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (first)
                Padding(
                  padding: EdgeInsets.only(top: (i == 0 ? 4 : 26) * k, bottom: 6 * k),
                  child: Text(day, style: sans(16 * k, color: Tone.second)),
                ),
              _Entry(list[i], small: small, last: i == list.length - 1),
            ],
          );
        },
      ),
    );
  }
}

class _Entry extends StatefulWidget {
  const _Entry(this.past, {required this.small, required this.last});
  final Past past;
  final bool small, last;
  @override
  State<_Entry> createState() => _EntryState();
}

class _EntryState extends State<_Entry> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k * (widget.small ? HistoryPanel.smaller : 1), p = widget.past, size = (widget.small ? 17.0 : 20.0) * k;
    final most = _open ? 1000 : 3;
    final steps = [
      for (final s in p.did)
        if (s.deed != Deed.look && s.deed != Deed.wait && s.deed != Deed.move && s.deed != Deed.ask) s,
    ];
    final meta = sans(15 * k, color: Tone.off);
    return Press(
      onTap: () => setState(() => _open = !_open),
      align: AlignmentDirectional.topStart,
      min: Size(double.infinity, 48 * k),
      builder: (context, t) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(height: 12 * k),
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: Named(
                  p.asked,
                  style: sans(size, weight: FontWeight.w600, color: Tone.accent, height: 1.4),
                  lines: most,
                ),
              ),
              SizedBox(width: 16 * k),
              Padding(
                padding: EdgeInsets.only(top: size * 0.22),
                child: Text(w.clock(p.time), style: meta),
              ),
            ],
          ),
          if (p.said.isNotEmpty)
            Padding(
              padding: EdgeInsets.only(top: 3 * k),
              child: Named(p.said.trim(), style: sans(size * 0.94, height: 1.45), lines: most + 1),
            ),
          AnimatedSize(
            duration: Calm.of(context) ? Duration.zero : Motion.short,
            curve: Motion.enter,
            alignment: Alignment.topCenter,
            child: _open
                ? Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      SizedBox(height: 6 * k),
                      for (final s in steps)
                        Padding(
                          padding: EdgeInsets.only(top: 3 * k),
                          child: s.deed == Deed.run && !s.refused
                              ? Named(
                                  s.name,
                                  style: mono(15 * k, color: Tone.second),
                                  lines: 12,
                                  direction: TextDirection.ltr,
                                )
                              : Text(w.told(s), style: sans(16 * k, color: Tone.second, height: 1.4)),
                        ),
                      if (p.usd > 0)
                        Padding(
                          padding: EdgeInsets.only(top: 6 * k),
                          child: Text(w.usd(p.usd), style: meta),
                        ),
                    ],
                  )
                : steps.isEmpty
                ? const SizedBox(width: double.infinity)
                : Padding(
                    padding: EdgeInsets.only(top: 3 * k),
                    child: Text(w.steps(steps.length), style: meta),
                  ),
          ),
          SizedBox(height: 13 * k),
          if (!widget.last) Hairline(lit: t.focus),
        ],
      ),
    );
  }
}
