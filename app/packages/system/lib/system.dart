import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// The few things that only the system can do. Android knows them all, the windows of Linux and Windows only `awake`.
abstract final class System {
  static const channel = MethodChannel('orion_dive/system');
  static bool get _android => defaultTargetPlatform == TargetPlatform.android;

  static Future<bool> _ask(String method, [Object? argument]) async {
    try {
      return await channel.invokeMethod<bool>(method, argument) ?? false;
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }

  /// What the owner calls this phone. Null elsewhere than on Android.
  static Future<String?> name() async {
    if (!_android) return null;
    try {
      return await channel.invokeMethod<String>('name');
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    }
  }

  /// The microphone may be used. Only Android has to be asked: at the start, and whenever the program comes back, because the user can change it
  /// in the settings of the phone.
  static bool hears = true;
  static Future<void> look() async {
    if (!_android) return;
    try {
      hears = await channel.invokeMethod<bool>('hears') ?? hears;
    } on PlatformException {
      return;
    } on MissingPluginException {
      return;
    }
  }

  /// Asks the user for the microphone. True when it may be used.
  static Future<bool> allowMicrophone() async {
    final yes = await _ask('microphone');
    if (_android) hears = yes;
    return yes;
  }

  /// Opens the page of the system where the accessibility service is turned on.
  static Future<bool> openAccessibility() => _ask('accessibility');

  static int _awake = 0;

  /// Keeps the screen on while a device is open. It is counted, because the page of one device goes only after the page of the next has come.
  static void keepAwake(bool on) {
    _awake += on ? 1 : -1;
    if (_awake == (on ? 1 : 0)) _ask('awake', on);
  }

  static bool _immersive = false;

  /// Hides the bars of the system, for a phone on its side.
  static void immersive(bool on) {
    if (!_android || _immersive == on) return;
    _immersive = on;
    if (on) {
      SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    } else {
      // `edgeToEdge` only says how the page lies under the bars. They come back with the older call.
      SystemChrome.setEnabledSystemUIMode(SystemUiMode.manual, overlays: SystemUiOverlay.values);
      SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    }
  }
}
