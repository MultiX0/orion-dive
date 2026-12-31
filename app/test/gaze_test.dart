import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/core.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/features/session/gaze.dart';

import 'helpers/drawn.dart';

const _screen = Size(1920, 1080);
Duration _ms(int n) => Duration(milliseconds: n);

/// Two cards with switches, and a button in another corner of the window.
Drawn _window({bool menu = false}) {
  final d = Drawn(1920, 1080)..box(330, 86, 1330, 880, 0xF3F3F3);
  for (var i = 0; i < 5; i++) {
    final y = 211 + i * 82;
    d
      ..card(670, y, 947, 76, 0xFBFBFB, 0xE3E3E3)
      ..words(738, y + 18, 90 + i * 9)
      ..words(738, y + 39, 150 + i * 12, color: 0x616161)
      ..box(1547, y + 27, 44, 22, 0x0F6CBD);
  }
  d.words(366, 900, 90);
  if (menu) {
    d.card(1150, 250, 240, 200, 0xFFFFFF, 0xC0C0C0);
    for (var i = 0; i < 5; i++) {
      d.words(1170, 266 + i * 34, 120);
    }
  }
  return d;
}

Mark _mark(Rect r, {MarkKind kind = MarkKind.press, String text = ''}) => Mark(kind, r.left / 1920, r.top / 1080, w: r.width / 1920, h: r.height / 1080, text: text);

const _first = Rect.fromLTWH(1547, 238, 44, 22), _second = Rect.fromLTWH(1547, 320, 44, 22), _far = Rect.fromLTWH(366, 900, 90, 11);

void main() {
  late Gaze gaze;
  final light = _window().pixels;
  setUp(() {
    gaze = Gaze()
      ..screen = _screen
      ..window = const Size(388, 340)
      ..run(true);
  });

  test('goes close with a mark, and back a moment after the last one', () {
    expect(gaze.advance(_ms(0), light), isNull);
    expect(gaze.found, isNull);
    gaze.mark(_mark(_first), _ms(100));
    expect(gaze.advance(_ms(100), light), _ms(1500));
    expect(gaze.found!.fold.seams, hasLength(1));
    // It has come at 560 and stays for 1200.
    expect(gaze.advance(_ms(1600), light), _ms(160));
    expect(gaze.found, isNotNull);
    expect(gaze.advance(_ms(1760), light), isNull);
    expect(gaze.found, isNull);
  });

  test('does not move when the next control is already there', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light);
    final before = gaze.found!;
    gaze
      ..mark(_mark(_second), _ms(200))
      ..advance(_ms(200), light);
    expect(gaze.found!.fold, same(before.fold));
    expect(gaze.found!.row, isNot(before.row));
    // It is seen for as long as it is the last one.
    gaze.advance(_ms(1690), light);
    expect(gaze.found, isNotNull);
    gaze.advance(_ms(1710), light);
    expect(gaze.found, isNull);
  });

  test('a view has its time before the next one comes', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light);
    final before = gaze.found!.fold;
    gaze.mark(_mark(_far), _ms(700));
    expect(gaze.advance(_ms(700), light), _ms(960));
    expect(gaze.found!.fold, same(before));
    gaze.advance(_ms(1660), light);
    expect(gaze.found!.fold, isNot(same(before)));
    expect(gaze.found!.fold.shows(_far), isTrue);
  });

  test('turns round at once while it goes back, but a whole picture that has come stays a while', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light)
      ..advance(_ms(1660), light);
    expect(gaze.found, isNull);
    gaze
      ..mark(_mark(_second), _ms(1800))
      ..advance(_ms(1800), light);
    expect(gaze.found, isNotNull);

    gaze
      ..advance(_ms(3460), light)
      ..mark(_mark(_first), _ms(4000));
    expect(gaze.found, isNull);
    expect(gaze.advance(_ms(4000), light), _ms(1120));
    gaze.advance(_ms(5120), light);
    expect(gaze.found, isNotNull);
  });

  test('the end of a request and the wish of the user bring the whole picture', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light)
      ..run(false);
    expect(gaze.advance(_ms(300), light), _ms(1360));
    gaze.advance(_ms(1660), light);
    expect(gaze.found, isNull);

    gaze
      ..run(true)
      ..mark(_mark(_first), _ms(9000))
      ..advance(_ms(9000), light)
      ..away()
      ..advance(_ms(9100), light);
    expect(gaze.found, isNull);
    // And it stays for the rest of this request.
    gaze
      ..mark(_mark(_second), _ms(12000))
      ..advance(_ms(12000), light);
    expect(gaze.found, isNull);
    gaze
      ..run(false)
      ..run(true)
      ..mark(_mark(_second), _ms(15000))
      ..advance(_ms(15000), light);
    expect(gaze.found, isNotNull);
  });

  test('a question keeps its place in view, one without a place shows everything', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light)
      ..ask(true);
    expect(gaze.advance(_ms(900), light), isNull);
    expect(gaze.advance(_ms(60000), light), isNull);
    expect(gaze.found, isNotNull);
    // The answer lets it go.
    gaze
      ..ask(false)
      ..advance(_ms(60010), light);
    expect(gaze.found, isNull);

    // It has gone back already when the question comes.
    gaze
      ..mark(_mark(_first), _ms(70000))
      ..advance(_ms(70000), light)
      ..advance(_ms(71700), light);
    expect(gaze.found, isNull);
    gaze
      ..ask(true)
      ..advance(_ms(71800), light);
    expect(gaze.found, isNotNull);

    // The step is done, the question is about the next one, of which nobody knows the place.
    gaze
      ..ask(false)
      ..mark(_mark(_second), _ms(80000))
      ..advance(_ms(80000), light)
      ..did()
      ..ask(true)
      ..advance(_ms(80100), light);
    expect(gaze.found, isNull);
  });

  test('scrolling is seen whole, and typing into something large where it was', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light)
      ..mark(_mark(Rect.zero, kind: MarkKind.type), _ms(1400))
      ..advance(_ms(1700), light);
    expect(gaze.found, isNotNull);
    gaze
      ..mark(_mark(const Rect.fromLTWH(900, 500, 0, 0), kind: MarkKind.scroll), _ms(1800))
      ..advance(_ms(1800), light);
    expect(gaze.found, isNull);
    gaze
      ..mark(_mark(const Rect.fromLTWH(900, 500, 0, 0), kind: MarkKind.type), _ms(5000))
      ..advance(_ms(5000), light);
    expect(gaze.found, isNull);
  });

  test('what appears in a strip opens it, but not more often than a few times a second', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light);
    final menu = Pixels(2, 1920, 1080, _window(menu: true).rgba);
    expect(gaze.advance(_ms(100), menu), _ms(150));
    expect(gaze.found, isNotNull);
    gaze.advance(_ms(250), menu);
    final now = gaze.found;
    // Everything is seen again, or at least nothing new is hidden in a strip.
    expect(now?.fold.seams.where((s) => s.to > 1150 && s.from < 1390) ?? [], isEmpty);
    // It does not close again over it.
    gaze.advance(_ms(300), Pixels(3, 1920, 1080, menu.rgba));
    expect(gaze.found, same(now));
  });

  test('a picture that has only become newer changes nothing', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light);
    final before = gaze.found;
    for (var i = 1; i < 6; i++) {
      gaze.advance(_ms(i * 260), Pixels(i + 1, 1920, 1080, _window().noisy(i).rgba));
      expect(gaze.found, same(before));
    }
  });

  test('another size of the window is another view, without a pause', () {
    gaze
      ..mark(_mark(_first), _ms(0))
      ..advance(_ms(0), light)
      ..window = const Size(388, 120)
      ..advance(_ms(100), light);
    expect(gaze.found!.fold.window.height, 120);
    expect(gaze.found!.fold.shows(_first, edge: 6), isTrue);
  });
}
