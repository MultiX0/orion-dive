import 'dart:isolate';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:zxing2/qrcode.dart';

import '../../design/tokens.dart';

/// A text as a QR picture: dark on light with a quiet border, because many cameras cannot read it the other way round.
class QrView extends StatelessWidget {
  const QrView(this.text, {super.key});
  final String text;
  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(size: Size.infinite, painter: QrPainter(text)),
  );
}

class QrPainter extends CustomPainter {
  QrPainter(this.text);
  final String text;
  static const border = 3;

  late final _matrix = Encoder.encode(text, ErrorCorrectionLevel.m).matrix!;

  @override
  void paint(Canvas canvas, Size size) {
    final n = _matrix.width, all = n + 2 * border, cell = size.shortestSide / all;
    canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(cell * 1.6)), Paint()..color = Tone.text);
    final path = Path();
    for (var y = 0; y < n; y++) {
      // Neighbours are drawn as one piece, so no light line appears between them.
      for (var x = 0; x < n; x++) {
        if (_matrix.get(x, y) != 1) continue;
        final from = x;
        while (x + 1 < n && _matrix.get(x + 1, y) == 1) {
          x++;
        }
        path.addRect(Rect.fromLTRB((from + border) * cell, (y + border) * cell, (x + 1 + border) * cell + 0.2, (y + 1 + border) * cell + 0.2));
      }
    }
    canvas.drawPath(path, Paint()..color = Tone.ground);
  }

  @override
  bool shouldRepaint(QrPainter old) => old.text != text;
}

/// The brightness of a camera picture, whose rows can be longer than the picture is wide.
class _Light extends LuminanceSource {
  _Light(this._bytes, super.width, super.height, this._rowBytes);
  final Uint8List _bytes;
  final int _rowBytes;

  Int8List _row(int y) => Int8List.sublistView(_bytes, y * _rowBytes, y * _rowBytes + width);

  @override
  Int8List getRow(int y, Int8List? row) => (row != null && row.length >= width ? row : Int8List(width))..setAll(0, _row(y));

  @override
  Int8List getMatrix() {
    final all = Int8List(width * height);
    for (var y = 0; y < height; y++) {
      all.setAll(y * width, _row(y));
    }
    return all;
  }
}

/// Looks for a QR picture in the brightness of a camera picture. Null when there is none.
String? readQr(Uint8List light, int width, int height, int rowBytes) {
  if (width <= 0 || height <= 0 || rowBytes < width || light.length < rowBytes * (height - 1) + width) return null;
  final picture = BinaryBitmap(HybridBinarizer(_Light(light, width, height, rowBytes)));
  try {
    return QRCodeReader().decode(picture, hints: DecodeHints()..put(DecodeHintType.tryHarder)).text;
  } on Exception {
    return null;
  }
}

/// The same beside the interface, so that the picture of the camera does not stutter.
Future<String?> readQrAside(Uint8List light, int width, int height, int rowBytes) => Isolate.run(() => readQr(light, width, height, rowBytes));
