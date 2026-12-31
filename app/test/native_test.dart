import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/core/native_core.dart';

/// The bridge to Rust with a real library: a small one, compiled here, that answers with what it was sent.
void main() {
  final library = File('build/native/echo.${Platform.isWindows ? 'dll' : 'so'}').absolute.path;
  var there = false;

  setUpAll(() {
    try {
      Directory('build/native').createSync(recursive: true);
      final r = Process.runSync('rustc', ['--edition=2024', '--crate-type=cdylib', '-O', '-o', library, 'test/native/echo.rs']);
      if (r.exitCode != 0) fail('${r.stderr}');
      there = true;
    } on ProcessException {
      markTestSkipped('There is no Rust compiler here.');
    }
  });

  const start = Start(dataDir: 'C:/a "place"', device: 'جهاز البيت 𝄞', os: Os.linux);

  test('commands arrive as they were written, events in their order, and rubbish does no harm', () async {
    if (!there) return;
    final core = NativeCore.start(start, library: library), events = <CoreEvent>[];
    // The first frame of a window takes its time, and nothing that was said meanwhile may be lost.
    await Future<void>.delayed(const Duration(milliseconds: 60));
    core.events.listen(events.add);
    for (var i = 0; i < 200 && events.length < 2001; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 10));
    }
    expect(events.length, 2001, reason: 'one ready and 2000 spoken, nothing for the messages that make no sense');
    expect(jsonDecode((events.first as Ready).me.name), start.toJson());
    expect([for (final e in events.skip(1)) (e as Spoken).chars], [for (var i = 0; i < 2000; i++) i]);

    events.clear();
    const said = Ask('أغلق "المتصفح" \\ then 𝄞\n٪');
    core.send(said);
    await Future<void>.delayed(const Duration(milliseconds: 50));
    expect(jsonDecode((events.single as Say).text), said.toJson());

    expect(core.picture(), isNull);
    final p = core.picture()!;
    expect((p.n, p.w, p.h, p.rgba.length, p.rgba.first, p.rgba.last), (2, 4, 2, 32, 2, 33));
    expect(core.picture()!.rgba.first, 3, reason: 'the same memory, no copy');
    expect(p.rgba.first, 3);

    core.close();
    core.close();
    core.send(const Stop());
    expect(core.picture(), isNull);
  });

  test('a library that is missing or does not start is an error that can be shown', () {
    expect(() => NativeCore.start(start, library: 'no_such_library'), throwsA(isA<CoreMissing>()));
    if (!there) return;
    const refused = Start(dataDir: 'refuse', device: '', os: Os.linux);
    expect(() => NativeCore.start(refused, library: library), throwsA(isA<CoreMissing>()));
  });
}
