/// Folds real pictures around many controls and writes them into build/screens/fold, to be looked at. The pictures of Windows are not in the
/// repository. Other versions of them have a name with an ending, like `settings_j40.jpg`: `--dart-define=VARIANT=_j40`.
@Tags(['screens'])
library;

import 'dart:io';
import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/core.dart';
import 'package:orion_dive/features/session/search.dart';
import 'package:orion_dive/features/session/window.dart';

/// A place on one of the pictures: the control in pixels, and whether its window is written from the right.
class Case {
  const Case(this.name, this.picture, this.x, this.y, this.w, this.h, {this.rtl = false});
  final String name, picture;
  final double x, y, w, h;
  final bool rtl;
}

const cases = [
  Case('bluetooth', 'private/settings', 1547, 238, 44, 22),
  Case('disconnect', 'private/settings', 1506, 316, 97, 32),
  Case('add a device', 'private/settings', 670, 458, 946, 75),
  Case('apps', 'private/settings', 344, 320, 290, 43),
  Case('close', 'private/settings', 1615, 86, 45, 36),
  Case('file', 'private/files', 324, 281, 1332, 40),
  Case('file name', 'private/files', 338, 361, 420, 40),
  Case('size', 'private/files', 1480, 205, 170, 30),
  Case('path', 'private/files', 400, 158, 85, 24),
  Case('note', 'private/note', 700, 320, 0, 0),
  Case('note close', 'private/note', 1404, 150, 46, 37),
  Case('address', 'private/web', 272, 105, 1430, 34),
  Case('text', 'private/web', 1100, 288, 60, 24),
  Case('bin', 'private/desktop', 24, 205, 80, 75),
  Case('search', 'private/desktop', 800, 1038, 230, 34),
  Case('chrome', 'private/desktop', 1084, 1036, 40, 38),
  Case('linux switch', 'settings', 822, 300, 50, 26),
  Case('linux save', 'settings', 809, 432, 63, 34),
  Case('arabic link', 'page', 712, 238, 42, 17, rtl: true),
  Case('arabic address', 'page', 349, 27, 498, 33),
  Case('arabic menu', 'page', 979, 26, 36, 34),
  Case('arabic nav', 'page', 748, 90, 46, 18, rtl: true),
  Case('checkbox', 'editor', 483, 316, 188, 16),
  Case('list', 'editor', 479, 540, 130, 34),
  Case('tab', 'editor', 755, 172, 44, 18),
];

Future<Pixels> read(String file) async {
  final codec = await ui.instantiateImageCodec(File('test/pictures/$file').readAsBytesSync());
  final image = (await codec.getNextFrame()).image, bytes = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
  return Pixels(1, image.width, image.height, bytes!.buffer.asUint8List());
}

void main() {
  const variant = String.fromEnvironment('VARIANT');
  test('pictures', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    for (final c in cases) {
      final linux = !c.picture.startsWith('private');
      if (linux && const ['_4k', '_768'].contains(variant)) continue;
      final file = variant.isEmpty ? '${c.picture}.png' : 'private/${linux ? 'linux_' : ''}${c.picture.split('/').last}$variant.jpg';
      if (!File('test/pictures/$file').existsSync()) continue;
      final p = await read(file);
      final base = linux ? const Size(1280, 800) : const Size(1920, 1080);
      final screen = switch (variant) {
        '_4k' => const Size(3840, 2160),
        '_768' => const Size(1366, 768),
        _ => base,
      };
      final by = variant == '_4k' ? 2.0 : 1.0, off = variant == '_768' ? const Offset(300, 86) : Offset.zero;
      final control = Rect.fromLTWH((c.x - off.dx) * by, (c.y - off.dy) * by, c.w * by, c.h * by);
      if (control.left < 0 || control.top < 0 || control.right > screen.width || control.bottom > screen.height) continue;
      final found = lookAt(control, p, screen: screen, window: const Size(388, 340), fromRight: c.rtl)!, f = found.fold;
      double n(double v, double o) => ((v / by + o) * 10).round() / 10;
      double x(double v) => n(v, off.dx);
      double y(double v) => n(v, off.dy);
      // ignore: avoid_print
      print(
        '${c.name.padRight(15)} scale ${(f.scale * by).toStringAsFixed(3)}  ${x(f.left)} to ${x(f.right)}  top ${y(f.top)}  '
        'seams ${[for (final s in f.seams) '${x(s.from)}-${x(s.to)}'].join(', ')}  row ${x(found.row.left)},${y(found.row.top)} ${x(found.row.right)},${y(found.row.bottom)}',
      );
      final image = await _image(p);
      final r = ui.PictureRecorder(), canvas = Canvas(r);
      const k = 3.0;
      WindowPainter(picture: ValueNotifier(image), fold: ValueNotifier(f), screen: screen, k: k).paint(canvas, const Size(388 * k, 340 * k));
      // The row stays bright, the rest goes into shade.
      final lit = f.rect(found.row);
      canvas.drawPath(
        Path()
          ..fillType = PathFillType.evenOdd
          ..addRect(Offset.zero & f.window)
          ..addRRect(RRect.fromRectAndRadius(lit, const Radius.circular(7))),
        Paint()
          ..color = const Color(0xFFCDDAE2)
          ..blendMode = BlendMode.multiply,
      );
      final ring = f.rect(control).inflate(6);
      canvas.drawRRect(
        RRect.fromRectAndRadius(ring, Radius.circular(min(ring.height / 2, 24))),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3
          ..color = const Color(0xFF1C7EA6),
      );
      final out = await r.endRecording().toImage((388 * k).toInt(), (340 * k).toInt());
      final png = await out.toByteData(format: ui.ImageByteFormat.png);
      File('build/screens/fold$variant/${c.name}.png')
        ..parent.createSync(recursive: true)
        ..writeAsBytesSync(png!.buffer.asUint8List());
    }
  });
}

Future<ui.Image> _image(Pixels p) async {
  final buffer = await ui.ImmutableBuffer.fromUint8List(p.rgba);
  final raw = ui.ImageDescriptor.raw(buffer, width: p.w, height: p.h, pixelFormat: ui.PixelFormat.rgba8888);
  return (await (await raw.instantiateCodec()).getNextFrame()).image;
}
