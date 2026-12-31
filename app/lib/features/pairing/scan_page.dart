import 'package:camera/camera.dart';
import 'package:flutter/widgets.dart';

import '../../design/bar.dart';
import '../../design/measure.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';

/// What the camera of the phone sees, as large as the page allows.
class ScanPage extends StatelessWidget {
  const ScanPage({super.key, required this.camera, required this.refused});
  final CameraController? camera;

  /// The system does not let the program use the camera.
  final bool refused;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, seen = camera, size = seen?.value.previewSize, text = refused ? w.noCamera : w.scanHint;
    return PhoneFrame(
      title: w.scan,
      foot: TalkBar(
        k: k,
        main: WideKey(w.typeInstead, sign: Signs.keyboard, k: k, onTap: () => Navigator.of(context).maybePop()),
      ),
      body: Padding(
        padding: EdgeInsets.symmetric(horizontal: 12 * k),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: EdgeInsets.fromLTRB(8 * k, 0, 8 * k, 14 * k),
              child: Text(
                bound(text),
                style: type(17 * k, text, color: refused ? Tone.warm : Tone.second, height: 24 / 17),
              ),
            ),
            if (!refused)
              Expanded(
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(22 * k),
                  child: ColoredBox(
                    color: const Color(0x52000000),
                    child: AnimatedSwitcher(
                      duration: Motion.short,
                      child: seen == null
                          ? const SizedBox.expand()
                          : SizedBox.expand(
                              child: FittedBox(
                                fit: BoxFit.cover,
                                child: SizedBox(width: size?.height ?? 480, height: size?.width ?? 640, child: CameraPreview(seen)),
                              ),
                            ),
                    ),
                  ),
                ),
              ),
            SizedBox(height: 14 * k),
          ],
        ),
      ),
    );
  }
}
