import 'dart:io';

import 'model.dart';

Os get thisOs => Platform.isWindows
    ? Os.windows
    : Platform.isAndroid
    ? Os.android
    : Os.linux;

/// The folder for keys, settings and history. The system's own places, without a plugin for it.
String dataDir([Map<String, String>? env]) {
  final e = env ?? Platform.environment;
  switch (thisOs) {
    case Os.android:
      // The engine sets the temporary folder to `code_cache` inside the app's private folder. `files` lies beside it.
      return '${Directory.systemTemp.parent.path}/files';
    case Os.windows:
      return '${e['APPDATA'] ?? e['USERPROFILE'] ?? '.'}\\Orion Dive';
    default:
      final base = e['XDG_DATA_HOME'];
      return base != null && base.startsWith('/') ? '$base/orion-dive' : '${e['HOME'] ?? '.'}/.local/share/orion-dive';
  }
}

/// What this device is called until its owner gives it another name.
String deviceName() {
  final name = Platform.localHostname;
  return name.isEmpty || name == 'localhost' ? (Platform.isAndroid ? 'Phone' : 'Computer') : name;
}
