import 'dart:async';
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// The colours of a picture in very few points. More is not needed to throw its light on a wall.
@immutable
class Hues {
  const Hues(this.colors);
  static const wide = 8, high = 5;

  /// Row by row, 8 bits for each of red, green and blue.
  final Int32List colors;

  /// Reads them from the pixels of a picture. Of every field a few points are enough, so it takes no time worth counting. `seen` says which
  /// part of the picture lies at a part of its window, when that is not all of it.
  factory Hues.of(Uint8List rgba, int w, int h, {Offset Function(Offset part)? seen}) {
    final out = Int32List(wide * high);
    const n = 6;
    for (var y = 0; y < high; y++) {
      for (var x = 0; x < wide; x++) {
        var r = 0, g = 0, b = 0;
        for (var j = 0; j < n; j++) {
          for (var i = 0; i < n; i++) {
            final part = Offset((x + (i + 0.5) / n) / wide, (y + (j + 0.5) / n) / high), from = seen == null ? part : seen(part);
            final at = ((h * from.dy).floor().clamp(0, h - 1) * w + (w * from.dx).floor().clamp(0, w - 1)) * 4;
            r += rgba[at];
            g += rgba[at + 1];
            b += rgba[at + 2];
          }
        }
        out[y * wide + x] = 0xFF000000 | (r ~/ (n * n)) << 16 | (g ~/ (n * n)) << 8 | (b ~/ (n * n));
      }
    }
    return Hues(out);
  }

  @override
  bool operator ==(Object other) => other is Hues && listEquals(other.colors, colors);
  @override
  int get hashCode => Object.hashAll(colors);
}

/// What lights the wall of a page.
@immutable
class Lamp {
  const Lamp({required this.hues, required this.at, this.tint = WallLight.cool, this.strength = 1});
  final ValueListenable<Hues?> hues;
  final Rect at;
  final Color tint;
  final double strength;

  @override
  bool operator ==(Object other) => other is Lamp && other.hues == hues && other.at == at && other.tint == tint && other.strength == strength;
  @override
  int get hashCode => Object.hash(hues, at, tint, strength);
}

/// The lamps of the pages that are in front. A page that has none of its own gets only the little light in the corner.
class Lamps extends ChangeNotifier implements ValueListenable<Lamp?> {
  final _held = <Object, Lamp>{};
  bool _over = false;

  @override
  Lamp? get value => _held.isEmpty ? null : _held.values.last;

  void hold(Object page, Lamp lamp) {
    if (_over || _held[page] == lamp) return;
    _held[page] = lamp;
    notifyListeners();
  }

  /// Comes a moment after the page has gone, when the whole program can already be closed.
  void release(Object page) {
    if (_held.remove(page) != null && !_over) notifyListeners();
  }

  @override
  void dispose() {
    _over = true;
    super.dispose();
  }
}

/// The picture of the other computer is the only lamp in the room: its colours fall on the dark wall behind it.
class WallLight extends StatefulWidget {
  const WallLight({super.key, required this.hues, required this.lamp, this.tint = cool, this.strength = 1, this.corner = 0});

  /// Null while there is no picture. Then the lamp is off.
  final ValueListenable<Hues?> hues;

  /// Where the picture stands.
  final Rect lamp;
  final Color tint;
  final double strength;

  /// The little light in the upper corner, from 0 to 1.
  final double corner;

  static const cool = Color(0xFF82A9C6), warm = Color(0xFFB8928A);

  @override
  State<WallLight> createState() => _WallLightState();
}

class _WallLightState extends State<WallLight> with SingleTickerProviderStateMixin {
  late final Ticker _ticker;
  final _lamp = _Shine();
  Duration _last = Duration.zero;
  Timer? _next;

  @override
  void initState() {
    super.initState();
    _ticker = createTicker(_tick);
    _WallPainter.makeGrain();
    _lamp
      ..rect = widget.lamp
      ..tint = widget.tint
      ..aim(widget.hues.value)
      ..strength = widget.hues.value == null ? 0 : widget.strength
      ..corner = widget.corner
      ..land();
    widget.hues.addListener(_changed);
  }

  @override
  void didUpdateWidget(WallLight old) {
    super.didUpdateWidget(old);
    if (old.hues != widget.hues) {
      old.hues.removeListener(_changed);
      widget.hues.addListener(_changed);
    }
    if (old.hues != widget.hues || old.lamp != widget.lamp || old.tint != widget.tint || old.strength != widget.strength || old.corner != widget.corner) _changed();
  }

  @override
  void dispose() {
    widget.hues.removeListener(_changed);
    _next?.cancel();
    _ticker.dispose();
    _lamp.dispose();
    super.dispose();
  }

  void _changed() {
    if (_ticker.isActive) return;
    _last = Duration.zero;
    _ticker.start();
  }

  void _tick(Duration now) {
    // Light that moves this slowly does not need every frame.
    if (_last != Duration.zero && now - _last < const Duration(milliseconds: 30)) return;
    final dt = _last == Duration.zero ? 1 / 30 : min(0.1, (now - _last).inMicroseconds / 1e6);
    _last = now;
    final hues = widget.hues.value;
    _lamp.aim(hues);
    if (!_lamp.advance(dt, widget.lamp, widget.tint, hues == null ? 0 : widget.strength, widget.corner)) _ticker.stop();
  }

  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: CustomPaint(size: Size.infinite, painter: _WallPainter(_lamp), isComplex: true),
  );
}

/// The light between two frames.
class _Shine extends ChangeNotifier {
  Rect rect = Rect.zero;
  Color tint = WallLight.cool;
  double strength = 0, corner = 0;
  final now = Float32List(Hues.wide * Hues.high * 3), _to = Float32List(Hues.wide * Hues.high * 3);
  bool _lit = false;

  void aim(Hues? hues) {
    if (hues == null) return;
    for (final (i, c) in hues.colors.indexed) {
      _to[i * 3] = (c >> 16 & 255) / 255;
      _to[i * 3 + 1] = (c >> 8 & 255) / 255;
      _to[i * 3 + 2] = (c & 255) / 255;
    }
    if (!_lit) now.setAll(0, _to);
    _lit = true;
  }

  void land() => now.setAll(0, _to);

  bool advance(double dt, Rect rect, Color tint, double strength, double corner) {
    final k = 1 - exp(-dt / 0.16);
    var far = 0.0;
    // A lamp that is off is simply put somewhere else.
    if (this.strength < 0.01) {
      this.rect = rect;
      this.tint = tint;
      if (strength > 0) now.setAll(0, _to);
    }
    for (var i = 0; i < now.length; i++) {
      final d = _to[i] - now[i];
      far = max(far, d.abs());
      now[i] += d * k;
    }
    this.strength += (strength - this.strength) * k;
    this.corner += (corner - this.corner) * k;
    this.tint = Color.lerp(this.tint, tint, k)!;
    this.rect = Rect.lerp(this.rect, rect, k)!;
    final on =
        far > 0.004 ||
        (strength - this.strength).abs() > 0.004 ||
        (corner - this.corner).abs() > 0.004 ||
        (tint.r - this.tint.r).abs() + (tint.b - this.tint.b).abs() > 0.006 ||
        (rect.height - this.rect.height).abs() + (rect.top - this.rect.top).abs() > 0.5;
    if (!on) {
      now.setAll(0, _to);
      this.strength = strength;
      this.corner = corner;
      this.tint = tint;
      this.rect = rect;
    }
    notifyListeners();
    return on;
  }
}

/// How much of every field of a picture reaches a place, as if the picture were large, blurred and transparent around.
typedef _Blur = ({double wide, double high, double soft, double strength});

/// Draws the light as a net of colours. A blur would cost every frame, this costs nothing as long as the colours stay.
class _WallPainter extends CustomPainter {
  _WallPainter(this.lamp) : super(repaint: lamp);
  final _Shine lamp;

  static const _cols = 25, _rows = 45;

  /// Parts of the picture's size, and of its width for the softness.
  static const List<_Blur> _layers = [(wide: 1.3, high: 1.7, soft: 0.2, strength: 0.44), (wide: 1.08, high: 1.14, soft: 0.113, strength: 0.4)];
  static final Uint16List _mesh = () {
    final out = Uint16List((_cols - 1) * (_rows - 1) * 6);
    var n = 0;
    for (var r = 0; r < _rows - 1; r++) {
      for (var c = 0; c < _cols - 1; c++) {
        final a = r * _cols + c, d = a + _cols;
        out.setAll(n, [a, a + 1, d, a + 1, d + 1, d]);
        n += 6;
      }
    }
    return out;
  }();

  /// Fine grain. Without it a light this dark shows its steps as rings. It is made once and comes a moment later.
  static ui.Image? _grain;
  static bool _asked = false;
  static void makeGrain() {
    if (_asked) return;
    _asked = true;
    const n = 96;
    final chance = Random(7), bytes = Uint8List(n * n * 4);
    for (var i = 0; i < n * n; i++) {
      final v = chance.nextInt(4);
      bytes.setAll(i * 4, [v, v, v, 255]);
    }
    ui.decodeImageFromPixels(bytes, n, n, ui.PixelFormat.rgba8888, (image) => _grain = image);
  }

  /// The share of `n` fields in a row that comes to each of `places`. Outside of the picture there is nothing.
  static List<Float64List> _reach(int n, double middle, double length, double soft, List<double> places) {
    final field = length / n, k = field / (soft * sqrt(2 * pi));
    return [
      for (final p in places) Float64List.fromList([for (var i = 0; i < n; i++) k * exp(-pow((p - middle + length / 2 - field * (i + 0.5)) / soft, 2) / 2)]),
    ];
  }

  @override
  void paint(Canvas canvas, Size size) {
    final lit = lamp.strength >= 0.004 && !lamp.rect.isEmpty, corner = lamp.corner >= 0.004, unit = size.width / 412;
    if (size.isEmpty || !lit && !corner) return;
    const n = Hues.wide, m = Hues.high;
    final rect = lamp.rect;
    final bottom = min(size.height, max(lit ? rect.center.dy + rect.height * 0.85 + rect.width * 0.55 : 0.0, corner ? size.height * 0.04 + 300 * unit : 0.0));
    final xs = [for (var c = 0; c < _cols; c++) size.width * c / (_cols - 1)], ys = [for (var r = 0; r < _rows; r++) bottom * r / (_rows - 1)];
    // Red, green, blue and how much of the picture is there at all.
    final out = Float64List(_cols * _rows * 3), ground = [Tone.ground.r, Tone.ground.g, Tone.ground.b], tint = [lamp.tint.r, lamp.tint.g, lamp.tint.b];
    for (var i = 0; i < out.length; i++) {
      out[i] = ground[i % 3];
    }
    if (corner) {
      const color = Color(0xFF345678);
      final light = [color.r, color.g, color.b];
      for (var r = 0; r < _rows; r++) {
        for (var c = 0; c < _cols; c++) {
          final far = Offset((xs[c] - size.width * 0.84) / (330 * unit), (ys[r] - size.height * 0.04) / (300 * unit)).distance;
          final a = 0.36 * lamp.corner * max(0.0, 1 - far), to = (r * _cols + c) * 3;
          for (var part = 0; part < 3; part++) {
            out[to + part] += (light[part] - out[to + part]) * a;
          }
        }
      }
    }
    final row = Float64List(m * 4);
    for (final layer in lit ? _layers : const <_Blur>[]) {
      final soft = rect.width * layer.soft, a = layer.strength * lamp.strength;
      final across = _reach(n, rect.center.dx, rect.width * layer.wide, soft, xs), down = _reach(m, rect.center.dy, rect.height * layer.high, soft, ys);
      for (var c = 0; c < _cols; c++) {
        row.fillRange(0, row.length, 0);
        for (var j = 0; j < m; j++) {
          for (var i = 0; i < n; i++) {
            final w = across[c][i], at = (j * n + i) * 3;
            row[j * 4] += lamp.now[at] * w;
            row[j * 4 + 1] += lamp.now[at + 1] * w;
            row[j * 4 + 2] += lamp.now[at + 2] * w;
            row[j * 4 + 3] += w;
          }
        }
        for (var r = 0; r < _rows; r++) {
          var there = 0.0;
          final to = (r * _cols + c) * 3, w = down[r];
          for (var j = 0; j < m; j++) {
            there += row[j * 4 + 3] * w[j];
          }
          for (var part = 0; part < 3; part++) {
            var light = 0.0;
            for (var j = 0; j < m; j++) {
              light += row[j * 4 + part] * w[j];
            }
            out[to + part] = out[to + part] * (1 - a * there) + light * tint[part] * a;
          }
        }
      }
    }
    final points = Float32List(_cols * _rows * 2), colors = Int32List(_cols * _rows);
    for (var r = 0; r < _rows; r++) {
      for (var c = 0; c < _cols; c++) {
        final i = r * _cols + c;
        points[i * 2] = xs[c];
        points[i * 2 + 1] = ys[r];
        int part(int p) => (out[i * 3 + p] * 255).round().clamp(0, 255);
        colors[i] = 0xFF000000 | part(0) << 16 | part(1) << 8 | part(2);
      }
    }
    final vertices = ui.Vertices.raw(VertexMode.triangles, points, colors: colors, indices: _mesh);
    canvas.drawVertices(vertices, BlendMode.dst, Paint());
    vertices.dispose();
    final grain = _grain;
    if (grain == null) return;
    canvas.drawRect(
      Rect.fromLTRB(0, 0, size.width, bottom),
      Paint()
        ..shader = ImageShader(grain, TileMode.repeated, TileMode.repeated, Matrix4.diagonal3Values(0.5, 0.5, 1).storage)
        ..blendMode = BlendMode.plus,
    );
  }

  @override
  bool shouldRepaint(_WallPainter old) => old.lamp != lamp;
}
