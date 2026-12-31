import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../session/session_state.dart';

/// The computer that was used last. One that has never been opened is none.
Device? usedLast(List<Device> devices) {
  Device? last;
  for (final d in devices) {
    if (d.seen != null && (last == null || d.seen!.isAfter(last.seen!))) last = d;
  }
  return last;
}

/// While home is in front and the program awake, the computer that was used last is open in the core, but only looked at. So its state is true,
/// its picture alive, and the first word is heard at once. After "Disconnect" nothing is opened until the user does it himself.
class Glance extends ConsumerStatefulWidget {
  const Glance({super.key, required this.pixels, required this.away, required this.child});

  /// How large the picture is here, in real pixels.
  final Size pixels;

  /// The session has come in the place of home, and says by itself what it wants.
  final bool away;
  final Widget child;
  @override
  ConsumerState<Glance> createState() => _GlanceState();
}

class _GlanceState extends ConsumerState<Glance> {
  /// Somebody who only looks something up in another program comes back to a computer that is still open.
  static const _patience = Duration(seconds: 10);

  late final AppLifecycleListener _life;
  late final SessionNotifier _session;
  Timer? _leaves;
  bool _front = false;

  @override
  void initState() {
    super.initState();
    _session = ref.read(sessionProvider.notifier);
    _life = AppLifecycleListener(onHide: _hidden, onShow: _shown);
    ref.listenManual(appProvider.select((a) => a.devices), (_, _) => _look());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final front = ModalRoute.isCurrentOf(context) ?? true;
    if (front == _front) return;
    _front = front;
    // While widgets are built nobody may be told.
    WidgetsBinding.instance.addPostFrameCallback((_) => _look(again: true));
  }

  @override
  void dispose() {
    _life.dispose();
    _leaves?.cancel();
    scheduleMicrotask(_session.lookAway);
    super.dispose();
  }

  /// `again` for one that was in use elsewhere or did not answer: somebody has come to look at it once more.
  void _look({bool again = false}) {
    if (!mounted || widget.away) return;
    var s = ref.read(sessionProvider);
    if (s != null && !s.glance) return;
    final devices = ref.read(appProvider).devices, last = usedLast(devices);
    // It was removed, or it is one that did not answer when it was tried out. Then the usual one comes back.
    if (s != null && !(devices.any((d) => d.id == s!.device.id) && (s.reached || s.device.id == last?.id))) {
      _session.leave(soon: true);
      s = null;
    }
    if (_front && last != null && !SessionNotifier.hidden && (s == null ? !_session.left : again)) _session.look(s?.device ?? last);
    _watch();
  }

  void _watch() {
    if (ref.read(sessionProvider)?.glance ?? false) _session.show(_front ? widget.pixels : Size.zero, ref.read(appProvider).settings.picture);
  }

  void _hidden() {
    if (!(ref.read(sessionProvider)?.glance ?? false)) return;
    _session.awake(false);
    // Work that goes on is not cut off, so it asks again.
    _leaves = Timer.periodic(_patience, (_) => _session.lookAway());
  }

  void _shown() {
    _leaves?.cancel();
    if (ref.read(sessionProvider)?.glance ?? false) _session.awake(true);
    _look(again: true);
  }

  @override
  Widget build(BuildContext context) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && !widget.away) _watch();
    });
    return widget.child;
  }
}
