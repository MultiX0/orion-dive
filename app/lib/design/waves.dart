import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// How loud the user and the voice are at this moment. Written about 30 times a second, read by the waves alone.
class Levels extends ChangeNotifier {
  double mic = 0, voice = 0;

  /// Grows with every message, so that a source that fell silent without saying so is noticed.
  int stamp = 0;

  void set(double mic, double voice) {
    this.mic = mic;
    this.voice = voice;
    stamp++;
    notifyListeners();
  }
}

/// Where the waves stand on a screen. The screens say it, the waves glide there.
@immutable
class Tide {
  const Tide({this.lift = 0, this.scale = 1, this.strength = 1, this.most = 600, this.awake = false});

  /// Points of water under the usual height.
  final double lift;

  /// Size of the swell. 1 on the deck.
  final double scale;

  /// 0 when they are not to be seen.
  final double strength;

  /// How high a crest may come, in points. Loud voices stay under the words.
  final double most;

  /// Something is going on, so they keep moving without a voice.
  final bool awake;

  @override
  bool operator ==(Object other) =>
      other is Tide && other.lift == lift && other.scale == scale && other.strength == strength && other.most == most && other.awake == awake;
  @override
  int get hashCode => Object.hash(lift, scale, strength, most, awake);
}

/// The voice as three bands of water. Every sound starts in the middle and runs outwards.
///
/// They repaint alone and rest when nothing has happened for a while, so an idle screen costs nothing.
class Waves extends StatefulWidget {
  const Waves({super.key, required this.levels, required this.tide, this.beat, this.still = false});
  final Levels levels;
  final ValueNotifier<Tide> tide;

  /// Receives the loudness of the voice, for the star.
  final ValueNotifier<double>? beat;

  /// The bands stay where they are and only their light follows the voice.
  final bool still;

  @override
  State<Waves> createState() => _WavesState();
}

class _WavesState extends State<Waves> with SingleTickerProviderStateMixin {
  late final Sea _sea = Sea(widget.tide.value);
  late final Ticker _ticker;
  Duration _last = Duration.zero;

  @override
  void initState() {
    super.initState();
    _ticker = createTicker(_tick);
    widget.levels.addListener(_wake);
    widget.tide.addListener(_wake);
    WidgetsBinding.instance.addPostFrameCallback((_) => _wake());
  }

  @override
  void didUpdateWidget(Waves old) {
    super.didUpdateWidget(old);
    if (old.levels != widget.levels) {
      old.levels.removeListener(_wake);
      widget.levels.addListener(_wake);
    }
    if (old.tide != widget.tide) {
      old.tide.removeListener(_wake);
      widget.tide.addListener(_wake);
    }
    _wake();
  }

  void _wake() {
    if (_ticker.isActive || !mounted) return;
    _last = Duration.zero;
    _ticker.start();
  }

  void _tick(Duration now) {
    final dt = _last == Duration.zero ? 1 / 60 : (now - _last).inMicroseconds / 1e6;
    _last = now;
    final moving = _sea.advance(min(dt, 0.1), widget.levels, widget.tide.value, still: widget.still);
    widget.beat?.value = widget.still ? 0 : (_sea.beat * 50).roundToDouble() / 50;
    if (!moving) _ticker.stop();
  }

  @override
  void dispose() {
    widget.levels.removeListener(_wake);
    widget.tide.removeListener(_wake);
    _ticker.dispose();
    _sea.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => RepaintBoundary(
    child: CustomPaint(size: Size.infinite, painter: WavesPainter(_sea), isComplex: false, willChange: true),
  );
}

/// Makes a height out of a loudness. The core counts in decibels, 40 of them from 0 to 1, so speech is nearly always near the top. What
/// is to be seen are its syllables: how far a sound is from the loudest of the last seconds, once it is louder than the room itself.
class Ear {
  double _loudest = 0.6, _room = 0;

  double hear(double v, double dt) {
    _loudest = max(max(v, 0.6), _loudest - 0.04 * dt);
    _room = min(v, _room + 0.03 * dt);
    return pow(10, 3.5 * (v - _loudest)) * ((v - _room - 0.03) / 0.12).clamp(0.0, 1.0);
  }
}

/// The state of the water between two frames.
class Sea extends ChangeNotifier {
  Sea(Tide at) : _lift = at.lift, _scale = at.scale, _strength = at.strength, _most = at.most;

  static const _rate = 60, _size = 64;
  final _past = List.generate(3, (_) => Float32List(_size));
  int _head = 0;
  double _rest = 0;

  double _time = 0, _flow = 1, _quiet = 0, _stale = 0;
  final _user = Ear(), _orion = Ear();
  double _mic = 0, _voice = 0, _live = 0, _light = 0;
  double _lift, _scale, _strength, _most;
  int _stamp = -1;

  double get beat => _voice;

  static double _ease(double from, double to, double dt, double seconds) => from + (to - from) * (1 - exp(-dt / seconds));

  /// Returns false when nothing moves any more.
  bool advance(double dt, Levels levels, Tide tide, {bool still = false}) {
    if (levels.stamp != _stamp) {
      _stamp = levels.stamp;
      _stale = 0;
    } else {
      _stale += dt;
    }
    final heard = _stale < 0.25;
    double follow(double from, Ear ear, double v) {
      final to = ear.hear(heard ? v : 0, dt);
      return _ease(from, to, dt, to > from ? 0.03 : 0.11);
    }

    _mic = follow(_mic, _user, levels.mic);
    _voice = follow(_voice, _orion, levels.voice);
    final loudest = max(_mic, _voice);
    _live = _ease(_live, loudest > 0.06 ? 1 : 0, dt, loudest > 0.06 ? 0.12 : 0.5);
    if (loudest > 0.02) _light = _ease(_light, _voice > _mic ? 1 : 0, dt, 0.12);

    _quiet = tide.awake || loudest > 0.02 ? 0 : _quiet + dt;
    _flow = still ? 0 : _ease(_flow, _quiet < 10 ? 1 : 0, dt, _quiet < 10 ? 0.5 : 1.6);
    _time += dt * 30 * _flow;

    // Three speeds of the same voice: the back band is slow and late, the front one quick.
    _rest += dt * _rate;
    while (_rest >= 1) {
      _rest -= 1;
      final before = _head;
      _head = (_head + 1) % _size;
      for (var i = 0; i < 3; i++) {
        _past[i][_head] = _ease(_past[i][before], still ? 0 : loudest, 1 / _rate, const [0.09, 0.05, 0.022][i]);
      }
    }

    final pace = still ? 0.001 : 0.16;
    _lift = _ease(_lift, tide.lift, dt, pace);
    _scale = _ease(_scale, tide.scale, dt, pace);
    _strength = _ease(_strength, tide.strength, dt, 0.16);
    _most = _ease(_most, tide.most, dt, pace);
    notifyListeners();
    final gliding =
        (_lift - tide.lift).abs() > 0.05 || (_scale - tide.scale).abs() > 0.001 || (_strength - tide.strength).abs() > 0.002 || (_most - tide.most).abs() > 0.1;
    return gliding || _live > 0.004 || (still ? _quiet < 1 : _flow > 0.004);
  }

  /// The loudness at a moment of the last second, two samples late, as a curve without corners through all of them.
  double _heard(int band, double secondsAgo) {
    final p = min(secondsAgo * _rate + 2 - _rest, _size - 3.0), i = p.floor(), k = p - i, past = _past[band];
    double at(int n) => past[(_head - n) % _size];
    final k2 = k * k, k3 = k2 * k;
    return (at(i - 1) * (1 - 3 * k + 3 * k2 - k3) + at(i) * (4 - 6 * k2 + 3 * k3) + at(i + 1) * (1 + 3 * k + 3 * k2 - 3 * k3) + at(i + 2) * k3) / 6;
  }
}

typedef _Band = ({double base, double swell, double k1, double k2, double speed, double phase, double lag, Color deep, Color crest, double line});

class WavesPainter extends CustomPainter {
  WavesPainter(this.sea) : super(repaint: sea);
  final Sea sea;

  // Measured in the film's own units: 1600 across the deck, 30 a second.
  static const List<_Band> _bands = [
    (base: 88, swell: 150, k1: 0.0042, k2: 0.0088, speed: 0.052, phase: 0.4, lag: 0.10, deep: Color(0xFF13233A), crest: Color(0xFF3D648A), line: 0.55),
    (base: 62, swell: 136, k1: 0.0051, k2: 0.0104, speed: 0.061, phase: 2.1, lag: 0.05, deep: Color(0xFF1D3957), crest: Color(0xFF6496B6), line: 0.75),
    (base: 34, swell: 112, k1: 0.0062, k2: 0.0127, speed: 0.072, phase: 4.0, lag: 0.0, deep: Color(0xFF2F5B80), crest: Color(0xFFA8CCD8), line: 1),
  ];
  static const _bottom = Color(0xFF0B1220), _voiceLight = Color(0xFFE9F6FB);
  static const _rows = 6;

  /// Around the middle the distance begins softly. Otherwise two halves would meet there in a point.
  static const _soft = 130.0;
  static final _indices = <int, Uint16List>{};

  static Uint16List _mesh(int columns) => _indices[columns] ??= () {
    final out = Uint16List((_rows - 1) * (columns - 1) * 6);
    var n = 0;
    for (var r = 0; r < _rows - 1; r++) {
      for (var c = 0; c < columns - 1; c++) {
        final a = r * columns + c, b = a + 1, d = a + columns, e = d + 1;
        out.setAll(n, [a, b, d, b, e, d]);
        n += 6;
      }
    }
    return out;
  }();

  @override
  void paint(Canvas canvas, Size size) {
    final s = sea;
    if (s._strength < 0.01 || size.isEmpty) return;
    final k = s._scale / 2, step = max(6.0, size.width / 160);
    final columns = (size.width / step).ceil() + 3;
    final crest = Float32List(columns), slant = Float32List(columns);
    final points = Float32List(columns * _rows * 2);
    final colors = Int32List(columns * _rows);
    final floor = size.height + 2, middle = size.width / 2;
    final paint = Paint();
    // The last part of the way up becomes steadily harder.
    final knee = s._most * 0.68, rest = s._most - knee;
    double held(double h) => h <= knee ? h : knee + rest * (1 - 2 / (exp(2 * (h - knee) / rest) + 1));

    for (var b = 0; b < 3; b++) {
      final band = _bands[b];
      final base = s._lift + band.base * k;
      var highest = 0.0;
      final idle = 15 + 7 * sin(s._time * 0.03 + band.phase);
      for (var c = 0; c < columns; c++) {
        final x = (c - 1) * step, film = (x - middle) / k + 800, d = sqrt((film - 800) * (film - 800) + _soft * _soft) - _soft;
        final e = s._heard(b, d / 2220 + band.lag) * exp(-(d / 980) * (d / 980));
        final shape = 0.62 + 0.3844 * sin(film * band.k1 + s._time * band.speed + band.phase) + 0.38 * sin(film * band.k2 - s._time * band.speed * 1.34 + band.phase * 2);
        crest[c] = (idle + band.swell * e) * shape * k;
        highest = max(highest, crest[c]);
      }
      // A band that would come too high becomes lower as a whole, so its hills stay hills.
      final fit = highest > 1 ? (held(base + highest) - base) / highest : 1, top = size.height - base - highest * fit;
      for (var c = 0; c < columns; c++) {
        crest[c] = size.height - base - crest[c] * fit;
      }
      for (var c = 0; c < columns; c++) {
        final rise = (crest[min(c + 1, columns - 1)] - crest[max(c - 1, 0)]) / (2 * step);
        slant[c] = sqrt(1 + rise * rise);
      }

      // The fill runs from the highest crest to the floor: light above, deep in the middle, dark below.
      final half = top + (floor - top) * 0.5;
      final light = band.crest.withValues(alpha: (0.62 + 0.3 * s._live) * s._strength);
      final deep = band.deep.withValues(alpha: 0.92 * s._strength), dark = _bottom.withValues(alpha: s._strength);
      Color fill(double y) => y <= half ? Color.lerp(light, deep, (y - top) / max(1, half - top))! : Color.lerp(deep, dark, (y - half) / max(1, floor - half))!;
      final lineColor = Color.lerp(band.crest, _voiceLight, s._light * s._live)!;
      final lineAlpha = (0.35 + 0.6 * s._live) * band.line * s._strength;
      final width = (1.25 + 0.75 * s._live) * max(1, s._scale * 0.9) / 2;
      final clear = lineColor.withValues(alpha: 0).toARGB32(), solid = lineColor.withValues(alpha: lineAlpha);

      for (var c = 0; c < columns; c++) {
        final x = (c - 1) * step, y = crest[c], w = width * slant[c], soft = 0.8 * slant[c], under = fill(y), over = Color.alphaBlend(solid, under).toARGB32();
        final ys = [y - w - soft, y - w, y + w, y + w + soft, max(y + w + soft, half), floor];
        final cs = [clear, over, over, under.toARGB32(), fill(max(y, half)).toARGB32(), dark.toARGB32()];
        for (var r = 0; r < _rows; r++) {
          final i = r * columns + c;
          points[i * 2] = x;
          points[i * 2 + 1] = ys[r];
          colors[i] = cs[r];
        }
      }
      final vertices = ui.Vertices.raw(VertexMode.triangles, points, colors: colors, indices: _mesh(columns));
      canvas.drawVertices(vertices, BlendMode.dst, paint);
      vertices.dispose();
    }
  }

  @override
  bool shouldRepaint(WavesPainter old) => old.sea != sea;
}

/// The soft light in the upper right corner.
class Glow extends StatelessWidget {
  const Glow({super.key});
  @override
  Widget build(BuildContext context) => const RepaintBoundary(
    child: CustomPaint(size: Size.infinite, painter: _GlowPainter(), isComplex: true),
  );
}

class _GlowPainter extends CustomPainter {
  const _GlowPainter();
  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = Tone.ground);
    final unit = Matrix4.diagonal3Values(size.width * 0.7, size.height * 0.66, 1);
    final at = Matrix4.translationValues(size.width * 0.74, size.height * 0.3, 0)..multiply(unit);
    canvas.drawRect(
      Offset.zero & size,
      Paint()
        ..shader = ui.Gradient.radial(Offset.zero, 1, const [Color(0x57345678), Color(0x29142030), Color(0x0009090B)], const [0, 0.55, 1], TileMode.clamp, at.storage),
    );
  }

  @override
  bool shouldRepaint(_GlowPainter old) => false;
}
