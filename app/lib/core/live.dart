import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import '../design/light.dart';
import '../design/waves.dart';
import 'core.dart';
import 'event.dart';

/// Where the voice is.
typedef Voice = ({int id, int chars, bool end});

/// What changes many times a second. It goes past the widget tree, straight to the painters that show it.
class Live {
  Live(this._core) {
    _sub = _core.events.listen(_on);
  }

  final Core _core;
  late final StreamSubscription<CoreEvent> _sub;

  final levels = Levels();
  final beat = ValueNotifier<double>(0);
  final picture = ValueNotifier<ui.Image?>(null);

  /// Whether there is a picture at all, for widgets, which must not be built again with every new one.
  final seen = ValueNotifier<bool>(false);

  /// Its colours, for the light on the wall. Twice a second is often enough for that.
  final hues = ValueNotifier<Hues?>(null);

  Timer? _dye;

  /// Which part of the picture lies at a part of its window. Without an answer it is all of it.
  ui.Offset Function(ui.Offset part)? get sight => _sight;
  ui.Offset Function(ui.Offset part)? _sight;
  set sight(ui.Offset Function(ui.Offset part)? to) {
    _sight = to;
    if (_dye != null) return;
    if (newest case final p?) _dye = _color(p);
  }

  /// The real pointer of the other computer, in parts of its screen.
  final pointer = ValueNotifier<ui.Offset?>(null);

  /// The answer that is being spoken, how many code points of it, and whether the voice is through with it.
  final spoken = ValueNotifier<Voice>(_silent);
  static const _silent = (id: -1, chars: 0, end: true);
  final _marks = StreamController<Mark?>.broadcast(sync: true);
  Stream<Mark?> get marks => _marks.stream;
  int _n = -1;

  /// Nothing is open. The core may still be a moment behind and tell about the device before.
  bool _shut = false;

  void _on(CoreEvent e) {
    if (_shut && e is! Level) return;
    switch (e) {
      case Level(:final mic, :final voice):
        levels.set(mic, voice);
      case PictureReady():
        _fetch();
      case PointerMoved(:final x, :final y):
        pointer.value = ui.Offset(x, y);
      case Spoken(:final id, :final chars, :final end):
        // The end comes without a position.
        spoken.value = (id: id, chars: end && spoken.value.id == id ? max(chars, spoken.value.chars) : chars, end: end);
      case Mark():
        _marks.add(e);
      default:
    }
  }

  /// Only one of the two renderers of Flutter can take pixels at once. The other one says so with the first picture.
  static bool _atOnce = true;
  bool _decoding = false, _again = false, _over = false;

  /// Takes the newest picture. The engine copies the pixels once, during the call, so the core may reuse its memory afterwards.
  void _fetch() {
    if (_decoding) {
      // Pictures that come in the meantime are skipped, only the newest one counts.
      _again = true;
      return;
    }
    final p = _core.picture();
    if (p == null || p.n == _n || !_whole(p)) return;
    _n = p.n;
    _dye ??= _color(p);
    if (_atOnce) {
      try {
        return _show(ui.decodeImageFromPixelsSync(p.rgba, p.w, p.h, ui.PixelFormat.rgba8888));
      } catch (_) {
        _atOnce = false;
      }
    }
    _decode(p);
  }

  static bool _whole(Pixels p) => p.w > 0 && p.h > 0 && p.rgba.length >= p.w * p.h * 4;

  /// Reads the colours now, and once more a moment later, when a newer picture has come or another part of it is seen.
  Timer _color(Pixels p) {
    hues.value = Hues.of(p.rgba, p.w, p.h, seen: sight);
    final n = p.n, seen = sight;
    return Timer(const Duration(milliseconds: 500), () {
      _dye = null;
      final now = newest;
      if (now != null && picture.value != null && (now.n != n || sight != seen)) _dye = _color(now);
    });
  }

  /// The pixels of the newest picture. They are gone with the next call.
  Pixels? get newest {
    final p = _over || _shut ? null : _core.picture();
    return p != null && _whole(p) ? p : null;
  }

  Future<void> _decode(Pixels p) async {
    _decoding = true;
    final n = p.n;
    try {
      final buffer = await ui.ImmutableBuffer.fromUint8List(p.rgba);
      final raw = ui.ImageDescriptor.raw(buffer, width: p.w, height: p.h, pixelFormat: ui.PixelFormat.rgba8888);
      final codec = await raw.instantiateCodec();
      final image = (await codec.getNextFrame()).image;
      codec.dispose();
      raw.dispose();
      buffer.dispose();
      // The device may have been closed meanwhile.
      _over || _n != n ? image.dispose() : _show(image);
    } finally {
      _decoding = false;
    }
    if (_again && !_over) {
      _again = false;
      _fetch();
    }
  }

  void _show(ui.Image? image) {
    final old = picture.value;
    picture.value = image;
    seen.value = image != null;
    old?.dispose();
  }

  void clearMarks() {
    if (!_over) _marks.add(null);
  }

  /// What comes from now on is about the device that is open.
  void open() => _shut = false;

  /// Forgets the open device.
  void clear() {
    _shut = true;
    _n = -1;
    _dye?.cancel();
    _dye = null;
    _sight = null;
    hues.value = null;
    _show(null);
    pointer.value = null;
    spoken.value = _silent;
    levels.set(0, 0);
    clearMarks();
  }

  void dispose() {
    clear();
    _over = true;
    _sub.cancel();
    _marks.close();
    for (final n in <ChangeNotifier>[levels, beat, picture, seen, hues, pointer, spoken]) {
      n.dispose();
    }
  }
}
