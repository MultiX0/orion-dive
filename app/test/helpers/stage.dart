import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/app.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/core.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/state.dart';
import 'package:orion_dive/design/bar.dart';
import 'package:orion_dive/design/glyphs.dart';
import 'package:orion_dive/design/ladder.dart';
import 'package:orion_dive/design/press.dart';
import 'package:orion_dive/design/room.dart';
import 'package:orion_dive/design/signs.dart';
import 'package:orion_dive/design/slide.dart';
import 'package:orion_dive/features/devices/home_picture.dart';
import 'package:orion_dive/features/session/controls.dart';
import 'package:orion_dive/features/session/phone_view.dart';
import 'package:orion_dive/features/session/picture.dart';
import 'package:orion_dive/features/session/question.dart';
import 'package:orion_dive/features/session/session_state.dart';
import 'package:orion_dive/words/direction.dart';

/// A core that does what the test says and remembers what the interface asked for.
class FakeCore implements Core {
  final _events = StreamController<CoreEvent>.broadcast(sync: true);
  final sent = <Command>[];
  Pixels? now;

  @override
  Stream<CoreEvent> get events => _events.stream;
  @override
  void send(Command command) => sent.add(command);
  @override
  Pixels? picture() => now;
  @override
  void close() => _events.close();

  void emit(CoreEvent e) => _events.add(e);

  /// The commands of one kind.
  List<T> of<T extends Command>() => sent.whereType<T>().toList();
  List<Json> get hands => [for (final h in sent.whereType<Hand>()) h.fields];
}

/// The real fonts, so that every width is the one on the device.
Future<void> loadFonts() async {
  TestWidgetsFlutterBinding.ensureInitialized();
  Future<void> family(String name, List<String> files) async {
    final loader = FontLoader(name);
    for (final f in files) {
      loader.addFont(File('assets/fonts/$f').readAsBytes().then((b) => ByteData.sublistView(b)));
    }
    await loader.load();
  }

  await family('Orion Display', ['OrionDisplay-Regular.ttf']);
  await family('Orion Sans', ['OrionSans-Medium.otf', 'OrionSans-SemiBold.otf']);
  await family('Orion Mono', ['OrionMono-Regular.ttf']);
  await family('Orion Signs', ['OrionSigns.ttf']);
  await family('Plex Arabic', ['IBMPlexSansArabic-Medium.ttf', 'IBMPlexSansArabic-SemiBold.ttf', 'IBMPlexSansArabic-Bold.ttf']);
}

const deck = Size(800, 480), upright = Size(412, 915), side = Size(915, 412), desk = Size(1440, 900);
const shapes = {'deck': deck, 'phone': upright, 'side': side, 'desk': desk};

/// 6:24 on a day in the future, as the clock of the film.
final film = DateTime(2027, 3, 14, 6, 24);

const machine = Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800);
Device home([String name = 'Home PC']) => Device(id: 'home', name: name, os: Os.linux, seen: film.subtract(const Duration(minutes: 12)));

Settings settings({String language = 'en', Json more = const {}}) => Settings({
  'name': 'Orion Deck',
  'language': language,
  'model': 'claude-opus-5-6',
  'effort': 'low',
  'limit_usd': 2.0,
  'voice': {
    'provider': 'fish',
    'speak': true,
    'hands_free': true,
    'language': 'auto',
    'ids': {'fish': ''},
  },
  'marks': true,
  'picture': 'auto',
  'start_with': '',
  'calm': false,
}).merged(more);

Ready ready({
  String language = 'en',
  List<Device>? devices,
  List<Device> guests = const [],
  HostState host = const HostState(),
  bool keys = true,
  Json more = const {},
  Map<String, KeyState> states = const {},
}) => Ready(
  me: const Device(id: 'me', name: 'Orion Deck', os: Os.linux),
  settings: settings(language: language, more: more),
  keys: {for (final p in keyProviders) p: KeyChanged(p, states[p] ?? (keys && (p == 'claude' || p == 'fish') ? KeyState.good : KeyState.none))},
  devices: devices ?? [home()],
  guests: guests,
  host: host,
);

class Show {
  Show(this.tester, this.core, this.container);
  final WidgetTester tester;
  final Core core;
  final ProviderContainer container;
  FakeCore get fake => core as FakeCore;

  /// Moves the clock, in tests that need it.
  void Function(Duration)? later;

  Future<void> emit(CoreEvent e, [int ms = 0]) async {
    fake.emit(e);
    await tester.pump(Duration(milliseconds: ms));
  }

  Future<void> show(Pixels p) async {
    fake.now = p;
    final shown = container.read(liveProvider).picture, before = shown.value;
    // The engine decodes a picture outside of the time of the test, and takes longer for it on a computer that is busy.
    await tester.runAsync(() async {
      fake.emit(PictureReady(p.n, p.w, p.h));
      await Future<void>.delayed(const Duration(milliseconds: 60));
      for (var i = 0; i < 40 && identical(shown.value, before); i++) {
        await Future<void>.delayed(const Duration(milliseconds: 25));
      }
    });
    await tester.pump();
  }

  void _key(ui.KeyEventType type, LogicalKeyboardKey key, PhysicalKeyboardKey? at, String? character) => tester.platformDispatcher.onKeyData!(
    ui.KeyData(
      type: type,
      timeStamp: Duration.zero,
      physical: (at ?? _places[key] ?? PhysicalKeyboardKey.f24).usbHidUsage,
      logical: key.keyId,
      character: character,
      synthesized: true,
    ),
  );

  /// A key of a real keyboard as the engine reports it, also one of a layout that the test library does not know.
  void down(LogicalKeyboardKey key, {String? character, PhysicalKeyboardKey? at}) => _key(ui.KeyEventType.down, key, at, character);
  void up(LogicalKeyboardKey key, {PhysicalKeyboardKey? at}) => _key(ui.KeyEventType.up, key, at, null);

  /// It is still held down.
  void again(LogicalKeyboardKey key, {String? character}) => _key(ui.KeyEventType.repeat, key, null, character);
  Future<void> key(LogicalKeyboardKey key, {String? character, PhysicalKeyboardKey? at}) async {
    down(key, character: character, at: at);
    up(key, at: at);
    await tester.pump();
  }

  static final _places = {
    LogicalKeyboardKey.controlLeft: PhysicalKeyboardKey.controlLeft,
    LogicalKeyboardKey.shiftLeft: PhysicalKeyboardKey.shiftLeft,
    LogicalKeyboardKey.altLeft: PhysicalKeyboardKey.altLeft,
    LogicalKeyboardKey.altRight: PhysicalKeyboardKey.altRight,
    LogicalKeyboardKey.metaLeft: PhysicalKeyboardKey.metaLeft,
    LogicalKeyboardKey.space: PhysicalKeyboardKey.space,
    LogicalKeyboardKey.enter: PhysicalKeyboardKey.enter,
    LogicalKeyboardKey.escape: PhysicalKeyboardKey.escape,
    LogicalKeyboardKey.tab: PhysicalKeyboardKey.tab,
    LogicalKeyboardKey.arrowLeft: PhysicalKeyboardKey.arrowLeft,
    LogicalKeyboardKey.arrowRight: PhysicalKeyboardKey.arrowRight,
    LogicalKeyboardKey.arrowUp: PhysicalKeyboardKey.arrowUp,
    LogicalKeyboardKey.arrowDown: PhysicalKeyboardKey.arrowDown,
  };

  /// As if the user had pressed "Stop".
  void stop() => container.read(sessionProvider.notifier).stop();

  Future<void> window(AppLifecycleState state) => setWindow(tester, state);

  /// Lets time pass in frames, as on a screen.
  Future<void> run(int ms, {int step = 16}) async {
    for (var t = 0; t < ms; t += step) {
      await tester.pump(Duration(milliseconds: step));
    }
  }
}

/// What the system tells a program whose window is covered, minimised or back. The states in between come by themselves.
Future<void> setWindow(WidgetTester tester, AppLifecycleState state) async {
  await tester.binding.defaultBinaryMessenger.handlePlatformMessage('flutter/lifecycle', const StringCodec().encodeMessage('$state'), (_) {});
  await tester.pump();
}

/// What a text says, without the breaks of its lines and the signs that lie between its letters.
String _plain(Widget w) => w is Text ? (w.data ?? w.textSpan?.toPlainText(includePlaceholders: false) ?? '').replaceAll(isolates, '').replaceAll(RegExp(r'\s'), ' ') : '';

/// A text on the screen, however it is broken into lines.
Finder says(String text) => find.byWidgetPredicate((w) => w is Text && _plain(w) == text);

/// A text in which these words stand.
Finder tells(String part) => find.byWidgetPredicate((w) => w is Text && _plain(w).contains(part));

/// A text that does not have the room for all of its lines. Those that end in dots have fewer lines than they need.
bool cut(Element text) {
  final p = text.renderObject! as RenderParagraph;
  return p.didExceedMaxLines || p.getMaxIntrinsicHeight(p.size.width) > p.size.height + 0.5;
}

/// A finger that comes, moves and goes at its own time, as the system tells it. By this time a touch is told from a finger that stays.
class Finger {
  Finger._(this._tester, this._touch);
  final WidgetTester _tester;
  final TestGesture _touch;

  Duration get _now => Duration(microseconds: _tester.binding.clock.now().microsecondsSinceEpoch);
  Future<void> _down(Offset at) => _touch.down(at, timeStamp: _now);
  Future<void> by(double x, [double y = 0]) => _touch.moveBy(Offset(x, y), timeStamp: _now);
  Future<void> to(Offset at) => _touch.moveTo(at, timeStamp: _now);
  Future<void> up() => _touch.up(timeStamp: _now);

  /// The system takes it away.
  Future<void> cancel() => _touch.cancel(timeStamp: _now);
}

/// Where everything is in a session, on each of the four shapes. The upright phone has a page of its own, the other three share one.
extension Places on Show {
  bool get onPhone => shapeOf(tester.view.physicalSize / tester.view.devicePixelRatio) == Shape.upright;

  /// On the page of the phone itself. Home still lies over it for a moment and has the same keys.
  Finder _here(bool Function(Widget) what) => find.descendant(of: find.byType(PhoneView), matching: find.byWidgetPredicate(what));

  /// The picture of the computer with all that stands on it. A touch takes it into the own hands.
  Finder get computer => onPhone ? find.ancestor(of: _here((w) => w is HomePicture), matching: find.byType(ClipRRect)).first : find.byType(RemoteScreen);

  /// The key that one talks with. On the phone it is the wide one, or a small one beside "Stop".
  Finder get talk => onPhone ? _here((w) => w is WideKey && w.onHold != null || w is SideKey && w.onHold != null) : find.byType(TalkButton);

  /// What brings the keyboard, to write to Orion and under the own hands to the computer.
  Finder get keyboard => onPhone
      ? _here((w) => w is SideKey && w.sign == Signs.keyboard || w is WideKey && w.sign == Signs.keyboard)
      : find.byWidgetPredicate((w) => w is Sign && w.glyph == Glyph.keyboard);

  /// What ends the work, where a finger can reach it: a key of the bar, or beside the name while something else has the bar.
  Finder get stopKey =>
      (onPhone ? _here((w) => w is WideKey && w.sign == Signs.stopFill || w is SideKey && w.sign == Signs.stopFill) : find.byType(StopButton)).hitTestable();

  /// A question of Orion, about a mode, or whether to leave. It looks different on the phone and has the same rules.
  Finder get question => find.byType(AskedGuard);

  /// How long none of its answers counts for somebody who was not busy with anything.
  int get patience => onPhone ? 600 : 500;

  /// The white key of the phone, which always means no.
  Finder get no => find.descendant(of: question, matching: find.byType(WhiteKey));

  /// What has to be pulled for a yes that cannot be taken back.
  Finder get slide => find.descendant(of: question, matching: find.byType(SlideTo));

  /// Says yes by hand: the key with this word is pressed. What cannot be taken back is pulled to its other end on the phone.
  Future<void> yes(String word) => onPhone && slide.evaluate().isNotEmpty ? pull(slide) : tester.tap(find.text(word));

  /// Pulls a slide, `part` of the way to its other end, and lets go. What it does then is done.
  Future<void> pull(Finder what, {double part = 1}) async {
    final at = tester.getRect(what.last), k = at.height / 62, way = Directionality.of(tester.element(what.last)) == TextDirection.rtl ? -1.0 : 1.0;
    final finger = await press(at.center.translate(way * (43 * k - at.width / 2), 0));
    // Only from here on does the button go with the finger.
    await finger.by(way * 19);
    for (var i = 0; i < 8; i++) {
      await finger.by(way * (at.width - 86 * k) * part / 8);
      await run(16);
    }
    await finger.up();
    await run(220);
  }

  /// A finger that stays until it is told to go.
  Future<Finger> press(Offset at) async {
    final finger = Finger._(tester, await tester.createGesture());
    await finger._down(at);
    return finger;
  }

  Future<Finger> finger(Finder on) => press(tester.getCenter(on));

  /// Everything about the computer that is no request stands behind its name.
  Future<void> menu() async {
    await tester.tap(find.text('Home PC').hitTestable().first);
    await run(600);
  }

  /// Chooses a mode in the open menu. The phone has them all there on one line, the others on a page of the menu.
  Future<void> pick(String mode) async {
    final name = onPhone ? find.descendant(of: find.byType(Ladder), matching: find.text(mode)) : find.text(mode);
    if (!onPhone && !tester.any(name)) {
      await tester.tap(find.text('Mode').hitTestable());
      await run(700);
    }
    await tester.ensureVisible(name);
    await tester.tap(name.hitTestable());
    await run(700);
  }
}

final shot = GlobalKey();

/// Starts the whole program on a screen of the given size.
Future<Show> start(
  WidgetTester tester, {
  Size size = deck,
  Core? core,
  double ratio = 1,
  double text = 1,
  FakeViewPadding padding = FakeViewPadding.zero,
  bool calm = false,
  DateTime Function()? now,
}) async {
  tester.view.physicalSize = size * ratio;
  tester.view.devicePixelRatio = ratio;
  tester.view.padding = padding;
  tester.view.viewPadding = padding;
  tester.platformDispatcher.textScaleFactorTestValue = text;
  tester.platformDispatcher.accessibilityFeaturesTestValue = FakeAccessibilityFeatures(disableAnimations: calm);
  addTearDown(tester.view.reset);
  addTearDown(tester.view.display.reset);
  addTearDown(tester.platformDispatcher.clearAllTestValues);
  final c = core ?? FakeCore();
  late ProviderContainer container;
  await tester.pumpWidget(
    RepaintBoundary(
      key: shot,
      child: ProviderScope(
        retry: (_, _) => null,
        overrides: [coreProvider.overrideWithValue(c), nowProvider.overrideWithValue(now ?? () => film)],
        child: Builder(
          builder: (context) {
            container = ProviderScope.containerOf(context);
            return const DiveApp();
          },
        ),
      ),
    ),
  );
  addTearDown(() async => c.close());
  return Show(tester, c, container);
}

/// A device is open and connected.
Future<Show> open(
  WidgetTester tester, {
  Size size = deck,
  String language = 'en',
  String? name,
  double ratio = 1,
  double text = 1,
  bool calm = false,
  Pixels? picture,
  Machine? on,
  Json more = const {},
  Map<String, KeyState> states = const {},
  FakeViewPadding padding = FakeViewPadding.zero,
}) async {
  final s = await start(tester, size: size, ratio: ratio, text: text, calm: calm, padding: padding);
  final d = home(name ?? (language == 'ar' ? 'جهاز البيت' : 'Home PC'));
  await s.emit(ready(language: language, devices: [d], more: more, states: states));
  await s.run(500);
  await tester.tap(find.text(d.name));
  await tester.pump();
  await s.emit(LinkChanged(d.id, LinkState.direct, 9));
  await s.emit(MachineOpened(on ?? machine));
  await s.emit(const PhaseChanged(Phase.idle));
  if (picture != null) await s.show(picture);
  await s.run(700);
  return s;
}

/// Reads one of the pictures of a real screen. Null when the picture is not there.
Future<Pixels?> remote(WidgetTester tester, String name) async {
  final f = File('test/pictures/$name.png');
  if (!f.existsSync()) return null;
  return tester.runAsync(() async {
    final codec = await ui.instantiateImageCodec(f.readAsBytesSync());
    final image = (await codec.getNextFrame()).image;
    final bytes = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    return Pixels(1, image.width, image.height, bytes!.buffer.asUint8List());
  });
}

/// What is on the screen now, as an image.
Future<ui.Image> capture(WidgetTester tester, {double ratio = 1}) async {
  final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
  return (await tester.runAsync(() => boundary.toImage(pixelRatio: ratio)))!;
}

Future<void> save(WidgetTester tester, String path, {double ratio = 1, ui.Image? image}) async {
  final i = image ?? await capture(tester, ratio: ratio);
  final bytes = await tester.runAsync(() => i.toByteData(format: ui.ImageByteFormat.png));
  i.dispose();
  File('build/screens/$path.png')
    ..parent.createSync(recursive: true)
    ..writeAsBytesSync(bytes!.buffer.asUint8List());
}
