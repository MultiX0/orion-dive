import 'dart:async';

import 'package:camera/camera.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../../design/frame.dart';
import '../../design/press.dart';
import '../../design/tokens.dart';
import '../../design/waves.dart';
import '../../words/words.dart';
import 'code.dart';
import 'qr.dart';
import 'scan_page.dart';

/// The camera, looking for the code on the other screen. Closes itself with the code when it has found one.
class Scan extends StatefulWidget {
  const Scan({super.key});
  @override
  State<Scan> createState() => _ScanState();
}

class _ScanState extends State<Scan> with WidgetsBindingObserver {
  CameraController? _camera;
  bool _refused = false, _reading = false, _found = false, _starting = false, _away = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _start();
  }

  Future<void> _start() async {
    if (_starting) return;
    _starting = true;
    try {
      final all = await availableCameras();
      if (all.isEmpty) throw CameraException('none', null);
      final back = all.firstWhere((c) => c.lensDirection == CameraLensDirection.back, orElse: () => all.first);
      final camera = CameraController(back, ResolutionPreset.medium, enableAudio: false, imageFormatGroup: ImageFormatGroup.yuv420);
      await camera.initialize();
      _refused = false;
      if (!mounted || _away) {
        await camera.dispose();
      } else {
        setState(() => _camera = camera);
        await camera.startImageStream(_look);
      }
    } on CameraException {
      if (mounted) setState(() => _refused = true);
    } finally {
      _starting = false;
    }
    // The user went away while the camera came up, and is back before it was put down again.
    if (mounted && !_away && !_refused && _camera == null) await _start();
  }

  Future<void> _look(CameraImage image) async {
    if (_reading || _found) return;
    _reading = true;
    try {
      final light = image.planes.first;
      final text = await readQrAside(light.bytes, image.width, image.height, light.bytesPerRow);
      final code = text == null ? null : Code.inLink(text);
      // On its way out, or under another page, it would take a wrong one away.
      if (code == null || _found || !mounted || !(ModalRoute.of(context)?.isCurrent ?? true)) return;
      _found = true;
      unawaited(HapticFeedback.mediumImpact());
      Navigator.of(context).pop(code);
    } finally {
      _reading = false;
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // Another program may need the camera, and the user may have allowed it in the settings meanwhile. The question of the system whether it is
    // allowed only lies over this page: whoever says no there must not be asked again at once.
    if (state == AppLifecycleState.paused) {
      _away = true;
      _camera?.dispose();
      setState(() => _camera = null);
    } else if (state == AppLifecycleState.resumed && _away) {
      _away = false;
      _start();
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _camera?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), room = Room.of(context), k = room.k, camera = _camera;
    if (!room.wide) return ScanPage(camera: camera, refused: _refused);
    return Frame(
      title: w.scan,
      scroll: false,
      tide: const Tide(strength: 0),
      child: Column(
        children: [
          Expanded(
            child: camera == null
                ? Center(
                    child: _refused ? Note(w.noCamera, size: 21, color: Tone.text, align: TextAlign.center) : const SizedBox(),
                  )
                : ClipRRect(
                    borderRadius: BorderRadius.circular(9 * k),
                    child: SizedBox.expand(
                      child: FittedBox(
                        fit: BoxFit.cover,
                        child: SizedBox(width: camera.value.previewSize?.height ?? 480, height: camera.value.previewSize?.width ?? 640, child: CameraPreview(camera)),
                      ),
                    ),
                  ),
          ),
          SizedBox(height: 14 * k),
          if (!_refused) Text(w.scanHint, style: sans(19 * k), textAlign: TextAlign.center),
          Word(w.typeInstead, onTap: () => Navigator.of(context).maybePop(), size: 20 * k, color: Tone.accent, lined: false),
          SizedBox(height: 10 * k),
        ],
      ),
    );
  }
}
