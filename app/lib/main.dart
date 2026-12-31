import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import 'app.dart';
import 'core/command.dart';
import 'core/core.dart';
import 'core/model.dart';
import 'core/native_core.dart';
import 'core/places.dart';
import 'core/state.dart';
import 'demo/scripted_core.dart';
import 'features/pairing/code.dart';

/// Plays invented sessions instead of starting the core: `--dart-define=DEMO=true`, with `SETUP=fresh` from the first start on.
const demo = bool.fromEnvironment('DEMO'), _setup = String.fromEnvironment('SETUP');

Future<void> main(List<String> words) async {
  WidgetsFlutterBinding.ensureInitialized();
  LicenseRegistry.addLicense(_ownLicences);
  if (Platform.isAndroid) SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
  final name = await System.name() ?? deviceName();
  await System.look();
  final Core core;
  try {
    core = demo ? ScriptedCore(setup: named(Setup.values, _setup, Setup.used)) : NativeCore.start(Start(dataDir: dataDir(), device: name, os: thisOs));
  } on CoreMissing {
    return runApp(const Broken());
  }
  runApp(ProviderScope(retry: (_, _) => null, overrides: [coreProvider.overrideWithValue(core)], child: DiveApp(code: words.map(Code.inLink).nonNulls.firstOrNull)));
}

/// The fonts are not in a package, so their licence has to be named here.
Stream<LicenseEntry> _ownLicences() async* {
  yield LicenseEntryWithLineBreaks(['Orion Display, Orion Sans, Orion Mono'], await rootBundle.loadString('assets/fonts/Orion-OFL.txt'));
  yield LicenseEntryWithLineBreaks(['IBM Plex Sans Arabic'], (await rootBundle.loadString('assets/fonts/Plex-OFL.txt')).replaceAll('\r', ''));
}
