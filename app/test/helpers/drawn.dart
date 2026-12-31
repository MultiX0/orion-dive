import 'dart:math';
import 'dart:typed_data';

import 'package:orion_dive/core/core.dart';

/// A computer's screen that is drawn pixel by pixel, for tests that look at pixels.
class Drawn {
  Drawn(this.w, this.h, [int ground = 0x3C6EA5]) : rgba = Uint8List(w * h * 4) {
    box(0, 0, w, h, ground);
  }
  final int w, h;
  final Uint8List rgba;

  void _dot(int x, int y, int color) {
    if (x < 0 || y < 0 || x >= w || y >= h) return;
    final i = (y * w + x) * 4;
    rgba[i] = color >> 16;
    rgba[i + 1] = color >> 8;
    rgba[i + 2] = color;
    rgba[i + 3] = 255;
  }

  void box(int x, int y, int wide, int high, int color) {
    for (var j = y; j < y + high; j++) {
      for (var i = x; i < x + wide; i++) {
        _dot(i, j, color);
      }
    }
  }

  /// With a line of one pixel around it.
  void card(int x, int y, int wide, int high, int fill, int line) {
    box(x, y, wide, high, line);
    box(x + 1, y + 1, wide - 2, high - 2, fill);
  }

  /// Something that has the size, the gaps and the edges of a line of text.
  void words(int x, int y, int wide, {int color = 0x1B1B1B, int size = 15}) {
    final chance = Random(x * 31 + y), k = size / 15;
    var at = x.toDouble();
    while (at < x + wide - 2 * k) {
      final high = (chance.nextInt(4) == 0 ? 11 : 8) * k, stem = max(1, (1.6 * k).round());
      box(at.round(), (y + 11 * k - high).round(), stem, high.round(), color);
      if (chance.nextBool()) box(at.round(), (y + 6 * k).round(), (5 * k).round(), max(1, k.round()), color);
      at += (chance.nextInt(7) == 0 ? 10 : 5) * k;
    }
  }

  Pixels get pixels => Pixels(1, w, h, rgba);

  /// The same with other lightness: a light window becomes a dark one.
  Drawn turned() {
    final out = Drawn(w, h);
    for (var i = 0; i < rgba.length; i++) {
      out.rgba[i] = i % 4 == 3 ? 255 : 255 - rgba[i] * 7 ~/ 8;
    }
    return out;
  }

  /// As it comes over a slow line: every field is a little off, and around letters it is worse.
  Drawn noisy([int seed = 1]) {
    final out = Drawn(w, h), chance = Random(seed);
    for (var by = 0; by < h; by += 8) {
      for (var bx = 0; bx < w; bx += 8) {
        var least = 255, most = 0;
        for (var y = by; y < min(h, by + 8); y++) {
          for (var x = bx; x < min(w, bx + 8); x++) {
            final v = rgba[(y * w + x) * 4 + 1];
            least = min(least, v);
            most = max(most, v);
          }
        }
        final off = chance.nextInt(3) - 1, wild = min(6, (most - least) ~/ 24);
        for (var y = by; y < min(h, by + 8); y++) {
          for (var x = bx; x < min(w, bx + 8); x++) {
            final i = (y * w + x) * 4, d = off + (wild == 0 ? 0 : chance.nextInt(2 * wild + 1) - wild);
            for (var c = 0; c < 3; c++) {
              out.rgba[i + c] = (rgba[i + c] + d).clamp(0, 255);
            }
          }
        }
      }
    }
    return out;
  }

  /// In another size, every new pixel the mean of the old ones under it.
  Drawn scaled(int wide, int high) {
    final out = Drawn(wide, high);
    for (var y = 0; y < high; y++) {
      final top = y * h / high, bottom = (y + 1) * h / high;
      for (var x = 0; x < wide; x++) {
        final left = x * w / wide, right = (x + 1) * w / wide, sum = [0.0, 0.0, 0.0];
        var all = 0.0;
        for (var j = top.floor(); j < min(h, bottom.ceil()); j++) {
          final tall = min(bottom, j + 1.0) - max(top, j.toDouble());
          for (var i = left.floor(); i < min(w, right.ceil()); i++) {
            final part = tall * (min(right, i + 1.0) - max(left, i.toDouble()));
            all += part;
            for (var c = 0; c < 3; c++) {
              sum[c] += rgba[(j * w + i) * 4 + c] * part;
            }
          }
        }
        for (var c = 0; c < 3; c++) {
          out.rgba[(y * wide + x) * 4 + c] = (sum[c] / all).round();
        }
      }
    }
    return out;
  }
}
