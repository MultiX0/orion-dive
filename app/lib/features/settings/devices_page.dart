import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/field.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../words/words.dart';
import '../devices/device_screen.dart';
import '../devices/home.dart' show letControl;
import '../pairing/enter_code.dart';
import '../pairing/show_code.dart';
import 'settings_page.dart';

/// The computers that this phone may control, the phone itself, and who may control it.
class DevicesPage extends ConsumerWidget {
  const DevicesPage({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), host = app.host, now = ref.watch(nowProvider)();
    final fixable = host.reason == HostReason.noAccessibility;
    Item add(String text, Widget screen) => Item(text, sign: Signs.plusBold, signSize: 25, high: 62, k: k, onTap: () => show<void>(context, screen));
    return PhoneFrame(
      title: w.devices,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            children: [
              for (final d in app.devices)
                Item(
                  d.name,
                  note: d.seen == null ? w.neverOpened : w.usedAgo(w.ago(d.seen!, now)),
                  sign: Signs.desktop,
                  signSize: 25,
                  leads: true,
                  high: 70,
                  lines: 2,
                  k: k,
                  onTap: () => show<void>(context, DeviceScreen(d.id)),
                ),
              add(w.addComputer, const EnterCode()),
            ],
          ),
          Caption(w.thisOne(phone: onAPhone), k: k, top: 22),
          Group(
            k: k,
            from: 16,
            children: [
              WriteRow(w.name, text: app.settings.name, onDone: (name) => ref.read(appProvider.notifier).change({'name': name}), k: k),
              if (host.possible || host.on)
                Item(
                  w.controlThis(phone: onAPhone),
                  note: w.controlFrom,
                  toggled: host.on,
                  high: 70,
                  k: k,
                  onTap: () => letControl(context, ref, on: !host.on),
                )
              else
                Item(
                  w.controlThis(phone: onAPhone),
                  note: w.cannotHost(host.reason),
                  toggled: fixable ? null : false,
                  leads: fixable,
                  high: 70,
                  k: k,
                  onTap: fixable ? System.openAccessibility : null,
                ),
              if (host.on && app.me.os != Os.android)
                Item(
                  w.staysAwake,
                  note: w.staysAwakeHow,
                  toggled: host.awake,
                  high: 70,
                  k: k,
                  onTap: () => ref.read(appProvider.notifier).setHost(awake: !host.awake),
                ),
            ],
          ),
          // The list is there also while nobody gets in, so that a lost device can be removed before this is switched on again.
          if (host.on || app.guests.isNotEmpty) ...[
            Caption(w.guests, k: k, top: 22),
            Group(
              k: k,
              children: [
                for (final g in app.guests)
                  Item(
                    g.name,
                    note: host.guest == g.id
                        ? w.connectedNow
                        : g.viewOnly
                        ? w.viewOnly
                        : g.seen == null
                        ? w.neverSeen
                        : w.usedAgo(w.ago(g.seen!, now)),
                    sign: g.os == Os.android ? Signs.deviceMobile : Signs.desktop,
                    signSize: 25,
                    leads: true,
                    high: 70,
                    lines: 2,
                    k: k,
                    onTap: () => show<void>(context, DeviceScreen(g.id, guest: true)),
                  ),
                if (host.on) add(w.addDevice, const ShowCode()),
              ],
            ),
          ],
        ],
      ),
    );
  }
}
