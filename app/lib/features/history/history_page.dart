import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/measure.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../session/session_state.dart';

/// Earlier requests on a phone, the newest first. They look like the conversation that they were.
class HistoryPage extends ConsumerWidget {
  const HistoryPage(this.id, {super.key});
  final String id;

  /// Goes into the session and asks there once more, as soon as the computer has answered.
  static void _again(BuildContext context, Device device, String words) {
    final box = ProviderScope.containerOf(context, listen: false), session = box.read(sessionProvider.notifier)..open(device);
    Navigator.of(context).popUntil((r) => r.isFirst);
    if (box.read(sessionProvider)?.serves == true && box.read(sessionProvider)!.reached) return session.ask(words);
    late final ProviderSubscription<SessionState?> sub;
    sub = box.listen(sessionProvider, (_, s) {
      // He has gone somewhere else meanwhile, so it would come as a surprise.
      if (s == null || s.glance || s.device.id != device.id) return sub.close();
      if (!s.connected || !s.reached) return;
      sub.close();
      if (s.serves) session.ask(words);
    });
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, h = ref.watch(historyProvider(id)), list = h.list, now = ref.watch(nowProvider)();
    final device = ref.watch(appProvider.select((a) => a.devices.where((d) => d.id == id).firstOrNull)),
        watches = ref.watch(sessionProvider.select((s) => s?.device.id == id && s!.watches));
    return NotificationListener<ScrollNotification>(
      onNotification: (n) {
        if (n.metrics.extentAfter < 600) ref.read(historyProvider(id).notifier).older();
        return false;
      },
      child: PhoneFrame(
        title: w.history,
        slivers: [
          if (list != null && list.isEmpty)
            SliverToBoxAdapter(
              child: Padding(
                padding: EdgeInsets.symmetric(horizontal: 8 * k),
                child: Text(w.noHistory, style: type(17 * k, w.noHistory, color: Tone.second)),
              ),
            ),
          if (list != null && list.isNotEmpty)
            SliverList.builder(
              itemCount: list.length,
              itemBuilder: (context, i) {
                final p = list[i], day = w.day(p.time, now), first = i == 0 || w.day(list[i - 1].time, now) != day;
                return Column(
                  key: ValueKey(p.at),
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (first) Caption(day, k: k, top: i == 0 ? 0 : 34) else SizedBox(height: 30 * k),
                    _Asked(p, k: k, onAgain: device == null || watches || p.asked.isEmpty ? null : () => _again(context, device, p.asked)),
                  ],
                );
              },
            ),
        ],
      ),
    );
  }
}

/// One request with its answer. A touch shows what was done for it and what it cost.
class _Asked extends StatefulWidget {
  const _Asked(this.past, {required this.k, required this.onAgain});
  final Past past;
  final double k;
  final VoidCallback? onAgain;
  @override
  State<_Asked> createState() => _AskedState();
}

class _AskedState extends State<_Asked> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = widget.k, p = widget.past, calm = Calm.of(context);
    final steps = [
      for (final s in p.did)
        if (s.deed != Deed.look && s.deed != Deed.wait && s.deed != Deed.move && s.deed != Deed.ask) s,
    ];
    final quiet = switch ((steps.isEmpty, p.took > 0)) {
      (false, true) => w.both(w.steps(steps.length), w.took(p.took)),
      (false, false) => w.steps(steps.length),
      (true, true) => w.took(p.took),
      _ => '',
    };
    // The time stands in the middle of the first line beside it, however large the letters are.
    final clock = w.clock(p.time), said = p.said.trim(), first = (11 + MediaQuery.textScalerOf(context).scale(3)) * k;
    Widget unfold(Widget child) => AnimatedSize(
      duration: calm ? Duration.zero : Motion.short,
      curve: Motion.enter,
      alignment: Alignment.topCenter,
      child: _open ? child : const SizedBox(width: double.infinity),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Press(
          onTap: () => setState(() => _open = !_open),
          fades: false,
          min: Size(double.infinity, max(48, 48 * k)),
          align: AlignmentDirectional.topStart,
          builder: (context, t) => DecoratedBox(
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(22 * k),
              border: Border.all(color: t.focus ? Tone.accent : const Color(0x00A8CCD8), width: 2, strokeAlign: BorderSide.strokeAlignOutside),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Padding(
                      padding: EdgeInsetsDirectional.only(start: 8 * k, end: 12 * k, top: first),
                      child: Text(
                        clock,
                        style: type(13 * k, clock, color: Tone.third, height: 18 / 13),
                      ),
                    ),
                    Expanded(
                      child: Align(
                        alignment: AlignmentDirectional.centerEnd,
                        child: ConstrainedBox(
                          constraints: BoxConstraints(maxWidth: 306 * k),
                          child: Glass(
                            color: t.down || t.hover ? Tone.high : Tone.mid,
                            radius: 22 * k,
                            padding: EdgeInsets.symmetric(horizontal: 17 * k, vertical: 11 * k),
                            child: Named(
                              p.asked,
                              style: type(17 * k, p.asked, color: Tone.mine, height: 24 / 17),
                              lines: _open ? 100 : 5,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
                if (quiet.isNotEmpty)
                  Padding(
                    padding: EdgeInsets.fromLTRB(8 * k, 12 * k, 8 * k, 0),
                    child: Row(
                      children: [
                        Flexible(
                          child: Text(
                            quiet,
                            style: type(15 * k, quiet, color: Tone.second, height: 20 / 15),
                          ),
                        ),
                        SizedBox(width: 7 * k),
                        AnimatedRotation(
                          turns: _open ? (Directionality.of(context) == TextDirection.rtl ? -0.25 : 0.25) : 0,
                          duration: calm ? Duration.zero : Motion.short,
                          curve: Motion.enter,
                          child: Icon(Signs.caretRightBold, size: 12 * k, color: Tone.second),
                        ),
                      ],
                    ),
                  ),
                if (steps.isNotEmpty)
                  unfold(
                    Padding(
                      padding: EdgeInsetsDirectional.fromSTEB(8 * k, 6 * k, 8 * k, 4 * k),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [for (final s in steps) _Did(s, k: k)],
                      ),
                    ),
                  ),
                if (said.isNotEmpty)
                  Padding(
                    padding: EdgeInsets.fromLTRB(8 * k, (quiet.isEmpty ? 12 : 7) * k, 8 * k, 0),
                    child: Named(
                      said,
                      style: type(17 * k, said, height: 24 / 17),
                      lines: _open ? 1000 : 6,
                    ),
                  ),
              ],
            ),
          ),
        ),
        unfold(
          Padding(
            padding: EdgeInsetsDirectional.only(start: 8 * k, top: 2 * k),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    p.usd > 0 ? w.usd(p.usd) : '',
                    style: type(13 * k, w.usd(p.usd), color: Tone.third, height: 18 / 13),
                  ),
                ),
                if (widget.onAgain != null) SmallKey(w.askAgain, onTap: widget.onAgain, k: k, align: AlignmentDirectional.centerEnd) else SizedBox(height: 32 * k),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

/// One thing that was done. A command stands there as it was run.
class _Did extends StatelessWidget {
  const _Did(this.step, {required this.k});
  final Step step;
  final double k;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), command = step.deed == Deed.run && !step.refused, text = command ? step.name : w.told(step);
    return Padding(
      padding: EdgeInsets.symmetric(vertical: 4 * k),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: EdgeInsetsDirectional.only(top: 3 * k, end: 10 * k),
            // What was not allowed has not gone wrong.
            child: Icon(step.ok ? Signs.checkBold : Signs.xBold, size: 14 * k, color: step.ok ? Tone.accent : (step.refused ? Tone.third : Tone.warm)),
          ),
          Expanded(
            child: command
                ? Named(
                    text,
                    style: mono(13.5 * k, color: Tone.second, height: 20 / 13.5),
                    lines: 12,
                    direction: TextDirection.ltr,
                  )
                : Text(
                    bound(text),
                    style: type(15 * k, text, color: Tone.second, height: 20 / 15),
                  ),
          ),
        ],
      ),
    );
  }
}
