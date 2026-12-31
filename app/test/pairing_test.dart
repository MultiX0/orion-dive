import 'dart:async';
import 'dart:math';
import 'dart:ui' as ui;

// It comes with the camera.
// ignore: depend_on_referenced_packages
import 'package:camera_platform_interface/camera_platform_interface.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/state.dart';
import 'package:orion_dive/design/glyphs.dart';
import 'package:orion_dive/design/press.dart';
import 'package:orion_dive/features/devices/devices_screen.dart';
import 'package:orion_dive/features/pairing/code.dart';
import 'package:orion_dive/features/pairing/enter_code.dart';
import 'package:orion_dive/features/pairing/qr.dart';
import 'package:orion_dive/features/pairing/scan.dart';
import 'package:orion_dive/features/pairing/show_code.dart';
import 'package:orion_dive/features/session/question.dart';
import 'package:orion_dive/features/session/session_state.dart';
import 'package:orion_dive/features/start/first_start.dart';

import 'helpers/stage.dart';

const _link = 'orion-dive://pair/K7QF2MXD', _studio = Paired(PairSide.controls, Device(id: 'new', name: 'Studio', os: Os.windows));

Future<Show> _entering(WidgetTester tester, {Size size = deck, String language = 'en'}) async {
  final s = await start(tester, size: size);
  await s.emit(ready(language: language));
  await s.run(700, step: 50);
  await tester.tap(find.text(size == upright ? 'Add a computer' : (language == 'ar' ? 'إضافة جهاز' : 'Add a device')).first);
  await s.run(700, step: 50);
  expect(find.byType(EnterCode), findsOneWidget);
  return s;
}

/// Another program opens a link of ours, as Android tells it.
Future<void> _opened(WidgetTester tester, String link) => tester.binding.defaultBinaryMessenger.handlePlatformMessage(
  'flutter/navigation',
  const JSONMethodCodec().encodeMethodCall(MethodCall('pushRouteInformation', {'location': link, 'state': null})),
  (_) {},
);

/// A camera that sees what the test shows it.
class _Camera extends CameraPlatform {
  final sees = StreamController<CameraImageData>.broadcast();
  @override
  Future<List<CameraDescription>> availableCameras() async => const [CameraDescription(name: '0', lensDirection: CameraLensDirection.back, sensorOrientation: 90)];
  @override
  Stream<DeviceOrientationChangedEvent> onDeviceOrientationChanged() => const Stream.empty();
  @override
  Future<int> createCameraWithSettings(CameraDescription cameraDescription, MediaSettings mediaSettings) async => 1;
  @override
  Stream<CameraInitializedEvent> onCameraInitialized(int cameraId) =>
      Stream.value(const CameraInitializedEvent(1, 640, 480, ExposureMode.auto, false, FocusMode.auto, false));
  @override
  Stream<CameraErrorEvent> onCameraError(int cameraId) => StreamController<CameraErrorEvent>().stream;
  @override
  Future<void> initializeCamera(int cameraId, {ImageFormatGroup imageFormatGroup = ImageFormatGroup.unknown}) async {}
  @override
  bool supportsImageStreaming() => true;
  @override
  Stream<CameraImageData> onStreamedFrameAvailable(int cameraId, {CameraImageStreamOptions? options}) => sees.stream;
  @override
  Widget buildPreview(int cameraId) => const SizedBox();
  @override
  Future<void> dispose(int cameraId) async {}
}

/// The picture as a camera sees it: turned, seen from the side, darker, noisy, with long rows.
Future<({Uint8List light, int w, int h, int row})> _photo(
  WidgetTester tester, {
  double turn = 0,
  double lean = 0,
  double noise = 0,
  double dim = 1,
  double part = 0.6,
}) async {
  const w = 640, h = 480, row = 704;
  final rgba = (await tester.runAsync(() async {
    final recorder = ui.PictureRecorder(), canvas = Canvas(recorder);
    canvas.drawColor(const Color(0xFF3A3A40), BlendMode.src);
    final side = h * part;
    canvas
      ..translate(w / 2, h / 2)
      ..transform(
        (Matrix4.identity()
              ..setEntry(3, 2, 0.0012)
              ..rotateY(lean)
              ..rotateZ(turn))
            .storage,
      )
      ..translate(-side / 2, -side / 2);
    QrPainter(_link).paint(canvas, Size.square(side));
    final image = await recorder.endRecording().toImage(w, h);
    return (await image.toByteData())!.buffer.asUint8List();
  }))!;
  final random = Random(3), light = Uint8List(row * h);
  for (var y = 0; y < h; y++) {
    for (var x = 0; x < w; x++) {
      final i = (y * w + x) * 4;
      final v = (rgba[i] * 0.3 + rgba[i + 1] * 0.59 + rgba[i + 2] * 0.11) * dim + (random.nextDouble() - 0.5) * noise;
      light[y * row + x] = v.clamp(0, 255).toInt();
    }
  }
  return (light: light, w: w, h: h, row: row);
}

void main() {
  setUpAll(loadFonts);

  group('a code', () {
    test('is read from what people type and paste', () {
      expect(Code.of('k7qf-2mxd'), 'K7QF2MXD');
      expect(Code.of(' K7QF 2MXD\n'), 'K7QF2MXD');
      expect(Code.of('٢٣٤٥'), '2345');
      expect(Code.of('۲۳'), '23');
      expect(Code.of('K7QF2MXDAAAA'), 'K7QF2MXD');
      // Letters that look like others are in no code.
      expect(Code.of('O0I1'), '');
      expect(Code.of(_link), 'K7QF2MXD');
      expect(Code.of('ORION-DIVE://PAIR/K7QF2MXD?x=1'), 'K7QF2MXD');
    });

    test('is only taken from a link of ours', () {
      expect(Code.inLink(_link), 'K7QF2MXD');
      expect(Code.inLink(' orion-dive://pair/k7qf-2mxd '), 'K7QF2MXD');
      for (final other in ['https://pair/K7QF2MXD', 'orion-dive://pair/K7QF', 'orion-dive://other/K7QF2MXD', 'orion-dive://pair', 'K7QF2MXD', '', '%%%', '/']) {
        expect(Code.inLink(other), isNull, reason: other);
      }
    });
  });

  group('entering a code', () {
    testWidgets('small letters become large, and the eighth one sends it off', (tester) async {
      final s = await _entering(tester);
      await tester.enterText(find.byType(EditableText), 'k7qf2mx');
      await s.run(300, step: 50);
      expect(s.fake.of<Pair>(), isEmpty);
      await tester.enterText(find.byType(EditableText), 'k7qf2mxd');
      await s.run(300, step: 50);
      expect(s.fake.of<Pair>().map((p) => p.code), ['K7QF2MXD']);
      expect(find.text('Looking for the device'), findsOneWidget);
    });

    testWidgets('a pasted code with a dash is whole', (tester) async {
      final s = await _entering(tester);
      await tester.enterText(find.byType(EditableText), 'K7QF-2MXD');
      await tester.pump();
      expect(s.fake.of<Pair>().single.code, 'K7QF2MXD');
    });

    testWidgets('an Arabic keyboard writes the letters that are printed on its keys', (tester) async {
      final s = await _entering(tester, language: 'ar');
      for (final (physical, character) in [(PhysicalKeyboardKey.keyK, 'ن'), (PhysicalKeyboardKey.keyQ, 'ض'), (PhysicalKeyboardKey.digit7, '٧')]) {
        await s.key(LogicalKeyboardKey(character.runes.first), at: physical, character: character);
      }
      await s.run(200, step: 50);
      expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, startsWith('KQ'));
    });

    testWidgets('a wrong code can be corrected at once', (tester) async {
      final s = await _entering(tester);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXE');
      await tester.pump();
      await s.emit(const Troubled(Fault(Place.pair, Trouble.wrongCode)));
      await s.run(400, step: 50);
      expect(find.textContaining('not right'), findsOneWidget);
      // Backspace and the right letter.
      await tester.enterText(find.byType(EditableText), 'K7QF2MX');
      await s.run(400, step: 50);
      expect(find.textContaining('not right'), findsNothing);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXD');
      await tester.pump();
      expect(s.fake.of<Pair>().map((p) => p.code), ['K7QF2MXE', 'K7QF2MXD']);
    });

    testWidgets('after a wrong code the next letter begins a new one', (tester) async {
      final s = await _entering(tester);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXE');
      await s.emit(const Troubled(Fault(Place.pair, Trouble.wrongCode)));
      await s.run(300, step: 50);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXER');
      await tester.pump();
      expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, 'R');
    });

    testWidgets('the new device is named and then opened', (tester) async {
      final s = await _entering(tester);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXD');
      await tester.pump();
      await s.emit(_studio);
      await s.run(400, step: 50);
      expect(find.textContaining('Studio'), findsOneWidget);
      await s.run(1600, step: 50);
      expect(s.fake.of<Open>().single.id, 'new');
      expect(s.container.read(sessionProvider)!.device.name, 'Studio');
      expect(find.byType(EnterCode), findsNothing);
    });

    testWidgets('lets in again a device that was not allowed any more', (tester) async {
      final s = await open(tester);
      await s.emit(const LinkChanged('home', LinkState.refused));
      await s.run(900, step: 50);
      await tester.tap(find.text('Enter a code'));
      await s.run(700, step: 50);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXD');
      await tester.pump();
      await s.emit(Paired(PairSide.controls, home()));
      await s.run(2200, step: 50);
      expect(find.byType(EnterCode), findsNothing);
      expect(s.fake.of<Open>().map((o) => o.id), ['home', 'home']);
      expect((find.text('Connecting').evaluate().length, find.text('Not allowed').evaluate().length), (1, 0));
    });

    testWidgets('leaving the screen forgets the search', (tester) async {
      final s = await _entering(tester);
      await tester.enterText(find.byType(EditableText), 'K7QF2MXD');
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await s.run(900, step: 50);
      expect(find.byType(EnterCode), findsNothing);
      expect(s.container.read(pairProvider), const PairState());
    });
  });

  group('a link from the camera of the phone', () {
    testWidgets('shows its code and waits for a press, because anybody can write a link', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready());
      await s.run(500, step: 50);
      await _opened(tester, _link);
      await s.run(900, step: 50);
      expect(find.byType(EnterCode), findsOneWidget);
      expect(find.textContaining('came with a link'), findsOneWidget);
      expect(s.fake.of<Pair>(), isEmpty);
      await tester.tap(find.text('Continue'));
      await s.run(300, step: 50);
      expect(s.fake.of<Pair>().single.code, 'K7QF2MXD');
      expect(find.text('Continue'), findsNothing);
    });

    testWidgets('does not take a tap that was meant for the page with the link', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready());
      await s.run(500, step: 50);
      await _opened(tester, _link);
      await s.run(500, step: 50);
      await tester.tap(find.text('Continue'), warnIfMissed: false);
      await s.run(200, step: 50);
      expect(s.fake.of<Pair>(), isEmpty);
    });

    testWidgets('gives way to a code that is typed', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready());
      await s.run(500, step: 50);
      await _opened(tester, _link);
      await s.run(900, step: 50);
      await tester.enterText(find.byType(EditableText), 'K7QF');
      await s.run(500, step: 50);
      expect(find.textContaining('came with a link'), findsNothing);
      expect(find.text('Continue'), findsNothing);
      expect(s.fake.of<Pair>(), isEmpty);
    });

    testWidgets('that is none of ours changes nothing', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready());
      await s.run(500, step: 50);
      await _opened(tester, 'https://example.com/pair/K7QF2MXD');
      await s.run(500, step: 50);
      expect(find.byType(DevicesScreen), findsOneWidget);
      expect(s.fake.of<Pair>(), isEmpty);
    });

    testWidgets('waits on a new device until it was said what leaves the computer', (tester) async {
      final s = await start(tester, size: upright);
      await _opened(tester, _link);
      await s.emit(ready(devices: const [], keys: false));
      await s.run(700, step: 50);
      expect(find.byType(FirstStart), findsOneWidget);
      expect(find.textContaining('Claude receives your request'), findsOneWidget);
      expect(s.fake.of<Pair>(), isEmpty);
      await tester.tap(find.text('Continue'));
      await s.run(1200, step: 50);
      expect(find.byType(EnterCode), findsOneWidget);
      expect(s.fake.of<Pair>(), isEmpty);
      await tester.tap(find.text('Continue'));
      await s.run(300, step: 50);
      expect(s.fake.of<Pair>().single.code, 'K7QF2MXD');
    });

    testWidgets('is not hidden by an empty page when it comes with the last step of the first start', (tester) async {
      final s = await start(tester, size: upright);
      await s.emit(ready(devices: const [], keys: false));
      await s.run(1200, step: 50);
      await tester.tap(find.text('Continue'));
      await s.run(700, step: 50);
      await tester.tap(find.text('It controls my computers'));
      await s.run(700, step: 50);
      await _opened(tester, _link);
      await s.run(200, step: 50);
      await tester.tap(find.text('Later'));
      await s.run(1200, step: 50);
      expect(tester.widget<EnterCode>(find.byType(EnterCode)).code, 'K7QF2MXD');
    });

    testWidgets('leaves the open device, its work and its question alone', (tester) async {
      final s = await open(tester, size: upright);
      s.container.read(sessionProvider.notifier).setHands(true);
      await s.emit(const PhaseChanged(Phase.acting));
      await _opened(tester, _link);
      await s.run(900, step: 50);
      expect(find.byType(EnterCode), findsOneWidget);
      expect((s.fake.of<Stop>().length, s.fake.of<Leave>().length, s.fake.of<Pair>().length), (0, 0, 0));
      expect(s.container.read(sessionProvider)!.hands, isFalse);
      // A code runs out, so its page is not closed by a question. That one is there behind it.
      await s.emit(const PhaseChanged(Phase.asking));
      await s.emit(const Confirm(Question(7, Deed.power, name: 'shutdown')));
      await s.run(900, step: 50);
      expect(find.byType(EnterCode), findsOneWidget);
      await tester.binding.handlePopRoute();
      await s.run(900, step: 50);
      expect(find.byType(EnterCode), findsNothing);
      expect(find.byType(AskedView).hitTestable(), findsOneWidget);
      expect((s.fake.of<Answer>().length, s.fake.of<Leave>().length), (0, 0));
    });

    testWidgets('leads to the new device, but not away from one that works', (tester) async {
      for (final (phase, opened) in [
        (Phase.acting, ['home']),
        (Phase.idle, ['home', 'new']),
      ]) {
        final s = await open(tester, size: upright);
        await s.emit(PhaseChanged(phase));
        await _opened(tester, _link);
        await s.run(900, step: 50);
        await tester.tap(find.text('Continue'));
        await s.run(300, step: 50);
        await s.emit(_studio);
        await s.run(2200, step: 50);
        expect(find.byType(EnterCode), findsNothing);
        // Home only looks at a computer, before and after.
        expect(s.fake.of<Open>().where((o) => !o.look).map((o) => o.id), opened, reason: '$phase');
        await tester.pumpWidget(const SizedBox());
      }
    });
  });

  group('the camera', () {
    late List<String> asked;
    late Completer<void> comes;
    late bool allowed;

    /// Opens the page of the camera, on a phone whose user is asked about it.
    Future<Show> scanning(WidgetTester tester, {required bool allow}) async {
      asked = [];
      comes = Completer();
      allowed = allow;
      final messenger = tester.binding.defaultBinaryMessenger;
      messenger.setMockMethodCallHandler(const MethodChannel('plugins.flutter.io/camera'), (call) async {
        asked.add(call.method);
        switch (call.method) {
          case 'availableCameras':
            return [
              {'name': '0', 'lensFacing': 'back', 'sensorOrientation': 90},
            ];
          case 'create':
            if (!allowed) throw PlatformException(code: 'CameraAccessDenied');
            await comes.future;
            return {'cameraId': 1};
          case 'initialize':
            const size = {
              'previewWidth': 640.0,
              'previewHeight': 480.0,
              'exposureMode': 'auto',
              'exposurePointSupported': false,
              'focusMode': 'auto',
              'focusPointSupported': false,
            };
            unawaited(
              messenger.handlePlatformMessage(
                'flutter.io/cameraPlugin/camera1',
                const StandardMethodCodec().encodeMethodCall(const MethodCall('initialized', size)),
                (_) {},
              ),
            );
        }
        return null;
      });
      final s = await _entering(tester, size: upright);
      await tester.tap(find.text('Scan it'));
      await s.run(700, step: 50);
      return s;
    }

    int times(String what) => asked.where((a) => a == what).length;

    testWidgets('is not asked for again by somebody who has said no, until he was in the settings', (tester) async {
      final s = await scanning(tester, allow: false);
      for (var i = 0; i < 3; i++) {
        // The question of the system lies over the page, and goes.
        await s.window(AppLifecycleState.inactive);
        await s.window(AppLifecycleState.resumed);
        await s.run(200, step: 50);
      }
      expect(times('create'), 1);
      expect(find.text('Orion Dive may not use the camera.'), findsOneWidget);
      await s.window(AppLifecycleState.paused);
      await s.window(AppLifecycleState.resumed);
      await s.run(200, step: 50);
      expect(times('create'), 2);
    });

    testWidgets('is started once, and put down when nobody waits for it any more', (tester) async {
      final s = await scanning(tester, allow: true);
      await s.window(AppLifecycleState.inactive);
      await s.window(AppLifecycleState.resumed);
      await s.run(200, step: 50);
      expect(times('create'), 1);
      await s.window(AppLifecycleState.paused);
      comes.complete();
      await s.run(200, step: 50);
      expect(times('dispose'), 1);
      comes = Completer();
      await s.window(AppLifecycleState.resumed);
      await s.run(200, step: 50);
      expect(times('create'), 2);
    });

    testWidgets('takes only its own page away with the code it finds', (tester) async {
      final camera = _Camera(), before = CameraPlatform.instance, p = await _photo(tester);
      CameraPlatform.instance = camera;
      addTearDown(() => CameraPlatform.instance = before);
      final s = await _entering(tester, size: upright);
      for (final (leaves, typed) in [(true, ''), (false, 'K7QF2MXD')]) {
        await tester.tap(find.text('Scan it'));
        await s.run(700, step: 50);
        if (leaves) {
          await tester.tap(find.text('Type it'));
          await tester.pump();
        }
        expect(find.byType(Scan), findsOneWidget);
        camera.sees.add(
          CameraImageData(
            format: const CameraImageFormat(ImageFormatGroup.yuv420, raw: 35),
            width: p.w,
            height: p.h,
            planes: [CameraImagePlane(bytes: p.light, bytesPerRow: p.row)],
          ),
        );
        await tester.pump();
        // Another one that begins later is through later.
        await tester.runAsync(() => readQrAside(p.light, p.w, p.h, p.row));
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 100)));
        await s.run(900, step: 50);
        expect((find.byType(Scan).evaluate().length, find.byType(EnterCode).evaluate().length), (0, 1), reason: typed);
        expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, typed);
      }
    });
  });

  group('showing a code', () {
    Future<Show> showing(WidgetTester tester, {HostState host = const HostState()}) async {
      var now = film;
      final s = await start(tester, now: () => now);
      await s.emit(ready(host: host));
      await s.run(500, step: 50);
      await tester.tap(find.text('Add a device'));
      await s.run(700, step: 50);
      await tester.tap(find.text('Control this device instead'));
      await s.run(900, step: 50);
      expect(find.byType(ShowCode), findsOneWidget);
      addTearDown(() => now = film);
      s.later = (d) => now = now.add(d);
      return s;
    }

    testWidgets('lets this device be controlled, counts down and asks for a new code at the end', (tester) async {
      final s = await showing(tester);
      expect(s.fake.of<SetHost>().single.on, isTrue);
      expect(s.fake.of<Invite>().last.on, isTrue);
      await s.emit(const InviteChanged('K7QF2MXD', _link, 120));
      await s.run(300, step: 50);
      expect(find.textContaining('2:00'), findsOneWidget);
      s.later!(const Duration(seconds: 59));
      await s.run(1100, step: 100);
      expect(find.textContaining('1:01'), findsOneWidget);
      s.later!(const Duration(seconds: 61));
      await s.run(1100, step: 100);
      s.fake.sent.clear();
      await tester.tap(find.text('New code'));
      await tester.pump();
      expect(s.fake.of<Invite>().single.on, isTrue);
    });

    testWidgets('keeps a code that comes while the page before it is still going', (tester) async {
      final s = await _entering(tester);
      await tester.tap(find.text('Control this device instead'));
      await s.run(100, step: 50);
      await s.emit(const InviteChanged('K7QF2MXD', _link, 120));
      await s.run(900, step: 50);
      expect(s.fake.of<Invite>().map((i) => i.on), [true]);
      expect(find.textContaining('2:00'), findsOneWidget);
    });

    testWidgets('says that none came when the program in the background does not start, and tries again', (tester) async {
      const failed = 'The code could not be made.';
      final s = await showing(tester);
      await s.emit(const HostChanged(HostState()));
      await s.run(1600, step: 50);
      expect(s.container.read(appProvider).host.on, isFalse);
      expect(says(failed), findsOneWidget);
      s.fake.sent.clear();
      await tester.tap(find.text('New code'));
      await s.run(900, step: 50);
      expect((s.fake.of<SetHost>().single.on, s.fake.of<Invite>().single.on), (true, true));
      expect(says(failed), findsNothing);
      // It begins with what was before, and that is no failure.
      await s.emit(const HostChanged(HostState()));
      await s.run(300, step: 50);
      await s.emit(const HostChanged(HostState(on: true)));
      await s.run(1600, step: 50);
      expect(says(failed), findsNothing);
      await s.emit(const InviteChanged('K7QF2MXD', _link, 120));
      await s.run(300, step: 50);
      expect(find.textContaining('2:00'), findsOneWidget);
    });

    testWidgets('takes back what it has asked for when the screen is left before the code came', (tester) async {
      final s = await showing(tester, host: const HostState(on: true));
      s.fake.sent.clear();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await s.run(900, step: 50);
      expect(s.fake.of<Invite>().single.on, isFalse);
    });

    testWidgets('withdraws it when the screen is left', (tester) async {
      final s = await showing(tester, host: const HostState(on: true));
      expect(s.fake.of<SetHost>(), isEmpty);
      await s.emit(const InviteChanged('K7QF2MXD', _link, 120));
      s.fake.sent.clear();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await s.run(900, step: 50);
      expect(s.fake.of<Invite>().single.on, isFalse);
    });

    testWidgets('names the device that came, and says whether it controls or only watches', (tester) async {
      for (final (watches, text) in [(false, 'Pixel can now control this device'), (true, 'Pixel can now watch this device')]) {
        final s = await showing(tester);
        await s.emit(const InviteChanged('K7QF2MXD', _link, 120));
        await s.emit(Paired(PairSide.guest, Device(id: 'p', name: 'Pixel', os: Os.android, viewOnly: watches)));
        await s.emit(const InviteChanged(null, '', 0));
        await s.run(500, step: 50);
        expect(says(text), findsOneWidget);
        await tester.tap(find.text('Done'));
        await s.run(900, step: 50);
        expect(find.byType(ShowCode), findsNothing);
        await tester.pumpWidget(const SizedBox());
      }
    });

    testWidgets('says why this device cannot be controlled', (tester) async {
      final s = await showing(tester, host: const HostState(possible: false, reason: HostReason.noScreen));
      expect(s.fake.of<SetHost>(), isEmpty);
      expect(find.byType(QrView), findsNothing);
    });
  });

  group('the devices that may control this one', () {
    const phone = Device(id: 'p', name: 'Old phone', os: Os.android);
    Future<Show> withPhone(WidgetTester tester, {List<Device> guests = const [phone]}) async {
      final s = await start(tester);
      await s.emit(ready(guests: guests));
      await s.run(700, step: 50);
      return s;
    }

    testWidgets('can be removed while nobody gets in', (tester) async {
      final s = await withPhone(tester);
      await tester.tap(find.text('This device'));
      await s.run(900, step: 50);
      // A code is of no use before this is switched on.
      expect((find.text('Show a code').evaluate().length, find.text('Stay awake').evaluate().length), (0, 0));
      await tester.tap(find.text('Old phone'));
      await s.run(900, step: 50);
      for (var i = 0; i < 2; i++) {
        await tester.tap(find.text('Remove'));
        await s.run(500, step: 50);
      }
      expect(s.fake.of<Forget>().single.id, 'p');
      expect(s.fake.of<SetHost>(), isEmpty);
    });

    testWidgets('are named to somebody who removes a computer, which may be one of them', (tester) async {
      const note = 'Devices that may control this one are removed under “This device”.';
      for (final (guests, found) in [
        (const [phone], findsOneWidget),
        (const <Device>[], findsNothing),
      ]) {
        final s = await withPhone(tester, guests: guests);
        await tester.tap(find.byWidgetPredicate((w) => w is Sign && w.glyph == Glyph.more));
        await s.run(900, step: 50);
        expect(says(note), findsNothing);
        await tester.tap(find.text('Remove'));
        await s.run(500, step: 50);
        expect(says(note), found);
        await tester.pumpWidget(const SizedBox());
      }
    });
  });

  group('the QR picture', () {
    testWidgets('is read back straight, turned, from the side, small, dark and with noise', (tester) async {
      for (final p in [
        await _photo(tester),
        await _photo(tester, turn: 0.35),
        await _photo(tester, turn: pi),
        await _photo(tester, lean: 0.5, turn: 0.1),
        await _photo(tester, part: 0.3),
        await _photo(tester, dim: 0.4, noise: 30),
        await _photo(tester, noise: 60, turn: -0.2),
      ]) {
        expect(Code.inLink(readQr(p.light, p.w, p.h, p.row) ?? ''), 'K7QF2MXD');
      }
    });

    test('a picture without one, or a broken one, gives nothing', () {
      expect(readQr(Uint8List(640 * 480), 640, 480, 640), isNull);
      final random = Random(1);
      expect(readQr(Uint8List.fromList([for (var i = 0; i < 320 * 240; i++) random.nextInt(256)]), 320, 240, 320), isNull);
      expect(readQr(Uint8List(10), 640, 480, 640), isNull);
      expect(readQr(Uint8List(0), 0, 0, 0), isNull);
    });
  });
}
