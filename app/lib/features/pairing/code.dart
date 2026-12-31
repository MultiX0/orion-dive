import 'package:flutter/services.dart';

/// The code that joins two devices: 8 characters that cannot be mistaken for each other, written as K7QF-2MXD.
abstract final class Code {
  static const letters = '23456789ABCDEFGHJKLMNPQRSTUVWXYZ', length = 8, scheme = 'orion-dive', host = 'pair';

  /// What of a text can belong to a code. Reads typed letters, a pasted code and the link of the QR picture, and Arabic digits as well.
  static String of(String text) {
    var t = text.trim();
    final link = t.toLowerCase().indexOf('$host/');
    if (t.contains('://') && link >= 0) t = t.substring(link + host.length + 1);
    final out = StringBuffer();
    for (var c in t.runes) {
      if (c >= 0x660 && c <= 0x669) c = c - 0x660 + 0x30;
      if (c >= 0x6F0 && c <= 0x6F9) c = c - 0x6F0 + 0x30;
      final l = String.fromCharCode(c).toUpperCase();
      if (l.length == 1 && letters.contains(l)) out.write(l);
      if (out.length == length) break;
    }
    return out.toString();
  }

  /// The code in a scanned picture or an opened link. Null when it is something else.
  static String? inLink(String text) {
    final u = Uri.tryParse(text.trim());
    if (u == null || u.scheme.toLowerCase() != scheme || u.host.toLowerCase() != host || u.pathSegments.isEmpty) return null;
    final c = of(u.pathSegments.first);
    return c.length == length ? c : null;
  }
}

class CodeFormatter extends TextInputFormatter {
  CodeFormatter({required this.over});

  /// The code in the field was refused, so the next letter begins a new one.
  final bool Function() over;

  @override
  TextEditingValue formatEditUpdate(TextEditingValue old, TextEditingValue now) {
    var text = Code.of(now.text);
    if (old.text.length == Code.length && now.text.length > old.text.length) {
      final fresh = now.text.startsWith(old.text) ? now.text.substring(old.text.length) : now.text;
      text = over() ? Code.of(fresh) : old.text;
    }
    return TextEditingValue(
      text: text,
      selection: TextSelection.collapsed(offset: text.length),
    );
  }
}
