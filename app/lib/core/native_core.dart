import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';

import 'package:ffi/ffi.dart';

import 'command.dart';
import 'core.dart';
import 'event.dart';

typedef _StartC = Bool Function(Pointer<Void>, Int64, Pointer<Uint8>, Size);
typedef _StartDart = bool Function(Pointer<Void>, int, Pointer<Uint8>, int);
typedef _SendC = Void Function(Pointer<Uint8>, Size);
typedef _SendDart = void Function(Pointer<Uint8>, int);
typedef _PictureC = Pointer<Uint8> Function(Pointer<Uint32>, Pointer<Uint32>, Pointer<Uint32>);
typedef _StopC = Void Function();

class CoreMissing implements Exception {
  const CoreMissing(this.why);
  final String why;
  @override
  String toString() => why;
}

/// The Rust core behind the C interface of docs/CORE.md.
final class NativeCore implements Core {
  NativeCore._(DynamicLibrary lib)
    : _start = lib.lookupFunction<_StartC, _StartDart>('dive_start'),
      _send = lib.lookupFunction<_SendC, _SendDart>('dive_send'),
      _picture = lib.lookupFunction<_PictureC, _PictureC>('dive_picture'),
      _stop = lib.lookupFunction<_StopC, void Function()>('dive_stop');

  /// Throws `CoreMissing` when the library is not there or does not start.
  factory NativeCore.start(Start command, {String? library}) {
    final NativeCore core;
    try {
      core = NativeCore._(DynamicLibrary.open(library ?? (Platform.isWindows ? 'orion_dive.dll' : 'liborion_dive.so')));
    } on ArgumentError catch (e) {
      throw CoreMissing('${e.message}');
    }
    core._port.handler = core._receive;
    final ok = core._withText(command, (p, n) => core._start(NativeApi.postCObject.cast(), core._port.sendPort.nativePort, p, n));
    if (ok) return core;
    core._port.close();
    throw const CoreMissing('dive_start returned false');
  }

  final _StartDart _start;
  final _SendDart _send;
  final Pointer<Uint8> Function(Pointer<Uint32>, Pointer<Uint32>, Pointer<Uint32>) _picture;
  final void Function() _stop;
  final _port = RawReceivePort();
  final _events = Outbox();
  final Pointer<Uint32> _size = malloc<Uint32>(3);
  bool _closed = false;

  void _receive(Object? message) {
    if (message is! String || _closed) return;
    final event = CoreEvent.parse(message);
    if (event != null) _events.add(event);
  }

  T _withText<T>(Command command, T Function(Pointer<Uint8>, int) f) {
    final bytes = utf8.encode(jsonEncode(command.toJson()));
    final p = malloc<Uint8>(bytes.length);
    try {
      p.asTypedList(bytes.length).setAll(0, bytes);
      return f(p, bytes.length);
    } finally {
      malloc.free(p);
    }
  }

  @override
  Stream<CoreEvent> get events => _events.stream;

  @override
  void send(Command command) {
    if (!_closed) _withText(command, _send);
  }

  @override
  Pixels? picture() {
    if (_closed) return null;
    final p = _picture(_size, _size + 1, _size + 2);
    final (n, w, h) = (_size[0], _size[1], _size[2]);
    return p == nullptr || w == 0 || h == 0 ? null : Pixels(n, w, h, p.asTypedList(w * h * 4));
  }

  @override
  void close() {
    if (_closed) return;
    _closed = true;
    _stop();
    _port.close();
    _events.close();
    malloc.free(_size);
  }
}
