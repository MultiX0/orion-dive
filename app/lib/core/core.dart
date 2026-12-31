import 'dart:async';
import 'dart:collection';
import 'dart:typed_data';

import 'command.dart';
import 'event.dart';

/// The part of the program that does the work. There is a real one and a scripted one.
abstract interface class Core {
  /// Events in the order in which they happened. They arrive while the sender is still on the stack.
  Stream<CoreEvent> get events;

  /// Returns at once. The result arrives as an event.
  void send(Command command);

  /// The newest picture of the open device, or null when there is none. The pixels are valid until the next call.
  Pixels? picture();

  void close();
}

/// Hands events to everybody who listens. A core is quicker than the first frame of a window, so what it says before anybody listens is kept.
class Outbox {
  Outbox() {
    // All that is built in the same frame may begin to listen before the first event goes out.
    _all.onListen = () => scheduleMicrotask(() {
      _open = true;
      _hand();
    });
  }
  final _all = StreamController<CoreEvent>.broadcast(sync: true);
  final _waiting = Queue<CoreEvent>();
  bool _open = false, _busy = false;

  Stream<CoreEvent> get stream => _all.stream;

  void add(CoreEvent e) {
    _waiting.add(e);
    _hand();
  }

  /// What is said in answer to an event comes after it, not in the middle of it.
  void _hand() {
    if (!_open || _busy) return;
    _busy = true;
    while (_waiting.isNotEmpty && !_all.isClosed) {
      _all.add(_waiting.removeFirst());
    }
    _busy = false;
  }

  void close() => _all.close();
}

/// RGBA, rows without padding.
class Pixels {
  const Pixels(this.n, this.w, this.h, this.rgba);
  final int n, w, h;
  final Uint8List rgba;
}
