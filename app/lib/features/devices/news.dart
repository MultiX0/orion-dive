import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/event.dart';
import '../../core/model.dart';
import '../../core/state.dart';
import '../session/session_state.dart';

typedef Asking = ({String id, String text, DateTime at});

/// What home has heard since the program began: who did not answer, and what was asked last.
class News extends Same {
  const News({this.silent = const {}, this.asking});

  /// The computers that did not answer, and when they were tried. Of the others nobody knows whether they are on.
  final Map<String, DateTime> silent;

  /// The newest request of the open computer, before it stands in its list.
  final Asking? asking;

  bool answersNot(String id, DateTime now) {
    final at = silent[id];
    return at != null && now.difference(at) < const Duration(minutes: 10);
  }

  @override
  List<Object?> get parts => [silent, asking];
}

final newsProvider = NotifierProvider<NewsNotifier, News>(NewsNotifier.new);

class NewsNotifier extends Notifier<News> {
  /// The one that has answered since it was opened.
  String _reached = '';

  @override
  News build() {
    final sub = ref.watch(coreProvider).events.listen(_on);
    ref.onDispose(sub.cancel);
    return const News();
  }

  void _on(CoreEvent e) {
    final now = ref.read(nowProvider)();
    switch (e) {
      case LinkChanged(:final id, state: LinkState.connecting):
        if (_reached == id) _reached = '';
      case LinkChanged(:final id, state: LinkState.direct || LinkState.relay):
        _reached = id;
        if (state.silent.containsKey(id)) {
          state = News(silent: {...state.silent}..remove(id), asking: state.asking);
        }
      case LinkChanged(:final id, state: LinkState.lost) when _reached != id:
        state = News(silent: {...state.silent, id: now}, asking: state.asking);
      case Requested(:final text):
        final id = ref.read(sessionProvider)?.device.id;
        if (id != null) state = News(silent: state.silent, asking: (id: id, text: text, at: now));
      default:
    }
  }
}

/// The last picture of the last computer. It stays after the connection has gone, as long as the program runs.
class Still {
  String id = '';
  final image = ValueNotifier<ui.Image?>(null);

  void keep(String of, ui.Image shown) {
    final old = image.value;
    id = of;
    image.value = shown.clone();
    old?.dispose();
  }

  void dispose() {
    final old = image.value;
    image.dispose();
    old?.dispose();
  }
}

final stillProvider = Provider<Still>((ref) {
  final still = Still(), picture = ref.watch(liveProvider).picture;
  void keep() {
    final image = picture.value, id = ref.read(sessionProvider)?.device.id;
    if (image != null && id != null) still.keep(id, image);
  }

  picture.addListener(keep);
  keep();
  ref.onDispose(() {
    picture.removeListener(keep);
    still.dispose();
  });
  return still;
});
