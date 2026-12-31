import 'dart:ui' as ui;

import 'package:flutter/painting.dart';

import '../core/core.dart';
import '../design/tokens.dart';

/// A desktop that exists only here, so that the demo shows no picture of anybody's computer.
Future<Pixels?> paintedScreen(String name, int n) async {
  const w = 1280, h = 800;
  final recorder = ui.PictureRecorder();
  _paint(Canvas(recorder), const Size(1280, 800), name);
  final picture = recorder.endRecording(), image = await picture.toImage(w, h);
  picture.dispose();
  final bytes = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
  image.dispose();
  return bytes == null ? null : Pixels(n, w, h, bytes.buffer.asUint8List());
}

void _paint(Canvas c, Size size, String name) {
  final all = Offset.zero & size;
  c.drawRect(all, Paint()..shader = ui.Gradient.linear(all.topLeft, all.bottomRight, const [Color(0xFF23324A), Color(0xFF6A8FA8)]));
  for (final (i, color) in const [Color(0x33FFFFFF), Color(0x22FFFFFF), Color(0x2E0B1220)].indexed) {
    final y = 470.0 + i * 95;
    c.drawPath(
      Path()
        ..moveTo(0, y)
        ..cubicTo(320, y - 130 + i * 30, 700, y + 120, 1280, y - 60)
        ..lineTo(1280, 800)
        ..lineTo(0, 800)
        ..close(),
      Paint()..color = color,
    );
  }
  _text(c, '6:24', const Offset(1212, 9), 17, const Color(0xE6FFFFFF));
  _text(c, 'Files', const Offset(22, 9), 17, const Color(0xE6FFFFFF));
  switch (name.split(' ').first) {
    case 'settings':
      _window(c, const Rect.fromLTWH(330, 170, 600, 320), 'Settings');
      final on = !name.endsWith('off');
      _line(c, 'Wi-Fi', 246, true);
      _line(c, 'Bluetooth', 313, on);
      _line(c, 'Night light', 380, false);
      c.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(804, 430, 74, 37), const Radius.circular(8)), Paint()..color = const Color(0xFF2E6FA3));
      _text(c, 'Save', const Offset(823, 438), 17, const Color(0xFFFFFFFF));
    case 'chat':
      _window(c, const Rect.fromLTWH(420, 150, 610, 500), 'Messages');
      _bubble(c, 'We begin at nine, are you coming?', const Offset(452, 232), const Color(0xFFE7EBF0), const Color(0xFF1C2430));
      if (name.endsWith('sent')) _bubble(c, 'I am ten minutes late, start without me.', const Offset(628, 304), const Color(0xFF2E6FA3), const Color(0xFFFFFFFF));
      c.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(461, 588, 461, 48), const Radius.circular(8)), Paint()..color = const Color(0xFFF1F4F8));
      if (!name.endsWith('sent')) _text(c, 'Message', const Offset(476, 600), 17, const Color(0xFF8A94A3));
      c.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(941, 590, 70, 42), const Radius.circular(8)), Paint()..color = const Color(0xFF2E6FA3));
      _text(c, 'Send', const Offset(957, 600), 17, const Color(0xFFFFFFFF));
    case 'page':
      _window(c, const Rect.fromLTWH(180, 90, 920, 620), 'Firefox');
      _text(c, 'Orion Nebula', const Offset(228, 176), 44, const Color(0xFF1C2430));
      for (var i = 0; i < 9; i++) {
        c.drawRRect(
          RRect.fromRectAndRadius(Rect.fromLTWH(228, 262.0 + i * 38, i % 4 == 3 ? 300 : 470, 10), const Radius.circular(5)),
          Paint()..color = const Color(0xFFCBD3DE),
        );
      }
      final sky = RRect.fromRectAndRadius(const Rect.fromLTWH(742, 176, 310, 400), const Radius.circular(10));
      c.drawRRect(
        sky,
        Paint()..shader = ui.Gradient.radial(const Offset(880, 350), 250, const [Color(0xFFEBB7C8), Color(0xFF6E5A9A), Color(0xFF10131F)], const [0, 0.45, 1]),
      );
    default:
      _window(c, const Rect.fromLTWH(250, 130, 700, 440), 'Files');
      for (final (i, f) in const ['Desktop', 'Documents', 'Downloads', 'Music', 'Pictures', 'Projects', 'Videos', 'Work'].indexed) {
        final at = Offset(300 + (i % 4) * 160, 220 + (i ~/ 4) * 160);
        c.drawPath(
          Path()
            ..addRRect(RRect.fromRectAndRadius(Rect.fromLTWH(at.dx, at.dy, 40, 20), const Radius.circular(6)))
            ..addRRect(RRect.fromRectAndRadius(Rect.fromLTWH(at.dx, at.dy + 9, 88, 60), const Radius.circular(8))),
          Paint()..color = const Color(0xFF6C9DC4),
        );
        _text(c, f, at + const Offset(2, 82), 17, const Color(0xFF1C2430));
      }
  }
}

void _window(Canvas c, Rect r, String title) {
  final shape = RRect.fromRectAndRadius(r, const Radius.circular(12));
  c.drawRRect(
    shape.shift(const Offset(0, 14)),
    Paint()
      ..color = const Color(0x66000000)
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 26),
  );
  c.drawRRect(shape, Paint()..color = const Color(0xFFFCFDFE));
  _text(c, title, r.topLeft + const Offset(26, 17), 19, const Color(0xFF1C2430));
  for (final (i, color) in const [Color(0xFFC3CBD6), Color(0xFFC3CBD6), Color(0xFFE08C8C)].indexed) {
    c.drawCircle(Offset(r.right - 74 + i * 24, r.top + 30), 7, Paint()..color = color);
  }
}

void _line(Canvas c, String text, double y, bool on) {
  _text(c, text, Offset(362, y - 13), 20, const Color(0xFF1C2430));
  c.drawRRect(
    RRect.fromRectAndRadius(Rect.fromCenter(center: Offset(847, y), width: 52, height: 28), const Radius.circular(14)),
    Paint()..color = on ? const Color(0xFF2E6FA3) : const Color(0xFFC3CBD6),
  );
  c.drawCircle(Offset(on ? 859 : 835, y), 10, Paint()..color = const Color(0xFFFFFFFF));
}

void _bubble(Canvas c, String text, Offset at, Color ground, Color ink) {
  final p = _layout(text, 17, ink);
  c.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(at.dx, at.dy, p.width + 34, 46), const Radius.circular(14)), Paint()..color = ground);
  p.paint(c, at + const Offset(17, 11));
  p.dispose();
}

TextPainter _layout(String text, double size, Color color) => TextPainter(
  text: TextSpan(
    text: text,
    style: sans(size, color: color, height: 1.3),
  ),
  textDirection: TextDirection.ltr,
)..layout();

void _text(Canvas c, String text, Offset at, double size, Color color) {
  final p = _layout(text, size, color);
  p.paint(c, at);
  p.dispose();
}
