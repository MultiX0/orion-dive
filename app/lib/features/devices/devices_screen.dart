import 'dart:ui' show AppExitType;

import 'package:flutter/foundation.dart';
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
import '../../words/direction.dart';
import '../../words/words.dart';
import '../pairing/enter_code.dart';
import '../session/session_state.dart';
import '../settings/settings_screen.dart';
import 'device_screen.dart';
import 'home.dart';

/// The first screen: the computers, and this device itself. The phone has a home of its own.
class DevicesScreen extends ConsumerWidget {
  const DevicesScreen({super.key, this.arrives = false, this.stays});

  /// It comes in the place of a session.
  final bool arrives;

  /// See `Home`.
  final ValueNotifier<bool>? stays;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final room = Room.of(context);
    if (room.shape == Shape.upright) return Home(arrives: arrives, stays: stays);
    final w = Words.of(context), k = room.k, app = ref.watch(appProvider), now = ref.watch(nowProvider)();
    final size = room.shape == Shape.upright ? 23 * k : 21 * k, high = (room.shape == Shape.upright ? 56 : 47) * k;
    // The one that was used last stands first.
    final devices = [...app.devices]..sort((a, b) => (b.seen ?? DateTime(1970)).compareTo(a.seen ?? DateTime(1970)));
    final list = devices.isEmpty
        ? Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // On the line of the first entry beside it.
              SizedBox(height: (room.wide ? 4 : 40) * k),
              Text(w.noDevices, style: large(29 * k, w.noDevices)),
              SizedBox(height: 14 * k),
              Word(
                w.addDevice,
                onTap: () => show<void>(context, const EnterCode()),
                size: 23 * k,
                color: Tone.accent,
                autofocus: true,
                align: AlignmentDirectional.centerStart,
              ),
            ],
          )
        : Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final (i, d) in devices.indexed) ...[
                if (i > 0) const Hairline(),
                _Row(d, k: k, first: i == 0, seen: d.seen == null ? w.neverSeen : w.seen(w.ago(d.seen!, now))),
              ],
            ],
          );
    final own = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (devices.isNotEmpty) Entry(w.addDevice, onTap: () => show<void>(context, const EnterCode()), size: size, high: high),
        Entry(
          w.thisDevice,
          note: app.host.on ? w.canBeControlled : null,
          onTap: () => show<void>(context, const SettingsScreen(start: Section.device)),
          size: size,
          high: high,
        ),
        Entry(w.settings, onTap: () => show<void>(context, const SettingsScreen()), size: size, high: high),
        if (_frameless(context)) Entry(w.close, onTap: () => ServicesBinding.instance.exitApplication(AppExitType.cancelable), size: size, high: high),
      ],
    );
    return Frame(
      child: Padding(
        padding: EdgeInsets.only(top: (room.wide ? 14 : 20) * k),
        // The first lines of both columns stand on one line, though their letters differ in size.
        child: Columns(
          first: list,
          second: room.wide && devices.isNotEmpty
              ? Padding(
                  padding: EdgeInsets.only(top: 3 * k),
                  child: own,
                )
              : own,
        ),
      ),
    );
  }
}

/// On a handheld the window fills the screen, without a frame that has a cross to close it.
bool _frameless(BuildContext context) {
  if (defaultTargetPlatform == TargetPlatform.android) return false;
  final view = View.of(context);
  return view.platformDispatcher.displays.any((d) => view.physicalSize.height >= d.size.height);
}

class _Row extends ConsumerWidget {
  const _Row(this.device, {required this.k, required this.first, required this.seen});
  final Device device;
  final double k;
  final bool first;
  final String seen;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), name = device.name;
    return Row(
      children: [
        Expanded(
          child: Press(
            onTap: () => ref.read(sessionProvider.notifier).open(device),
            autofocus: first,
            label: '$name, $seen',
            min: Size(double.infinity, 84 * k),
            align: AlignmentDirectional.centerStart,
            builder: (context, t) => Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  name,
                  style: large(31 * k, name, weight: FontWeight.w700, color: t.lit ? Tone.accent : Tone.text, height: 1.3),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  textDirection: directionOf(name),
                ),
                SizedBox(height: 1 * k),
                Text(
                  seen,
                  style: sans(17 * k, color: Tone.second),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ],
            ),
          ),
        ),
        SizedBox(width: 8 * k),
        Sign(
          Glyph.more,
          label: '${w.change} $name',
          onTap: () => show<void>(context, DeviceScreen(device.id)),
          color: Tone.off,
          size: 24 * k,
          min: 56,
          align: AlignmentDirectional.centerEnd,
        ),
      ],
    );
  }
}
