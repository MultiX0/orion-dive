import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/entry.dart';
import '../../design/field.dart';
import '../../design/frame.dart';
import '../../design/glyphs.dart';
import '../../design/page.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../devices/device_screen.dart';
import '../pairing/show_code.dart';

/// This device: what it is called, and who may control it.
class DeviceSettings extends ConsumerStatefulWidget {
  const DeviceSettings({super.key});
  @override
  ConsumerState<DeviceSettings> createState() => _DeviceSettingsState();
}

class _DeviceSettingsState extends ConsumerState<DeviceSettings> {
  late final _name = TextEditingController(text: ref.read(appProvider).settings.name);

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _rename(String name) {
    if (name.trim().isNotEmpty) ref.read(appProvider.notifier).change({'name': name.trim()});
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, app = ref.watch(appProvider), host = app.host, now = ref.watch(nowProvider)();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Label(w.name),
        Focus(
          canRequestFocus: false,
          onFocusChange: (on) {
            if (!on) _rename(_name.text);
          },
          child: Field(controller: _name, size: 24 * k, autofocus: false, onDone: _rename, label: w.name),
        ),
        SizedBox(height: 14 * k),
        Entry(
          w.canBeControlled,
          note: host.possible ? w.controlledHow : w.cannotHost(host.reason),
          value: host.on ? w.on : w.off,
          toggled: host.on,
          size: 22 * k,
          onTap: host.possible || host.on
              ? () => ref.read(appProvider.notifier).setHost(on: !host.on)
              : (host.reason == HostReason.noAccessibility ? System.openAccessibility : null),
        ),
        // The list is there also while nobody gets in, so that a lost device can be removed before this is switched on again.
        if (host.on || app.guests.isNotEmpty) ...[
          if (host.on && app.me.os != Os.android)
            Entry(
              w.staysAwake,
              note: w.staysAwakeHow,
              value: host.awake ? w.on : w.off,
              toggled: host.awake,
              size: 22 * k,
              onTap: () => ref.read(appProvider.notifier).setHost(awake: !host.awake),
            ),
          Label(w.guests, top: 16),
          if (app.guests.isEmpty) Note(w.noGuests, size: 19, bottom: 6),
          for (final g in app.guests)
            Entry(
              g.name,
              note: host.guest == g.id ? w.connectedNow : (g.viewOnly ? w.viewOnly : (g.seen == null ? w.neverSeen : w.seen(w.ago(g.seen!, now)))),
              leads: true,
              size: 22 * k,
              onTap: () => show<void>(context, DeviceScreen(g.id, guest: true)),
            ),
          if (host.on) ...[
            SizedBox(height: 10 * k),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: Word(w.showCode, onTap: () => show<void>(context, const ShowCode()), size: 21 * k, color: Tone.accent, glyph: Glyph.scan),
            ),
          ],
        ],
      ],
    );
  }
}
