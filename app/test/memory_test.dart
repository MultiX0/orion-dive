import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/command.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/design/bar.dart';
import 'package:orion_dive/design/item.dart';
import 'package:orion_dive/design/page.dart';
import 'package:orion_dive/design/sheet.dart';
import 'package:orion_dive/design/slide.dart';
import 'package:orion_dive/features/memory/memory_page.dart';
import 'package:orion_dive/features/memory/memory_screen.dart';
import 'package:orion_dive/features/session/session_screen.dart';

import 'helpers/stage.dart';

const _money = MemoryNote(n: 7, text: 'Money without cents', at: 3000, by: Writer.user), _where = MemoryNote(n: 4, text: 'Invoices are on D', at: 2000);
const _both = Memory(id: 'home', notes: [_where, _money], requests: 214, since: 1000);

/// The page over home, which looks at the computer. `there` says whether it answers.
Future<Show> _page(WidgetTester tester, {bool there = true, bool watches = false, Memory? memory = _both, String language = 'en', Size size = upright}) async {
  final s = await start(tester, size: size);
  await s.emit(ready(language: language));
  await s.run(400, step: 50);
  if (there) {
    await s.emit(const LinkChanged('home', LinkState.direct, 9));
    await s.emit(MachineOpened(Machine(name: 'Home PC', os: Os.linux, w: 1280, h: 800, viewOnly: watches)));
    await s.emit(const PhaseChanged(Phase.idle));
  }
  tester.state<NavigatorState>(find.byType(Navigator).first).push(route<void>(MemoryScreen(device: home())));
  await s.run(700, step: 50);
  if (memory != null) await s.emit(MemoryTold(memory));
  await s.run(300, step: 50);
  return s;
}

extension on Show {
  List<Json> get asked => [for (final r in fake.of<Remember>()) r.fields];
  Future<void> write(String text) async {
    await tester.tap(find.text('Write a note'));
    await run(500, step: 50);
    await tester.enterText(find.byType(EditableText), text);
    await run(100, step: 50);
    await tester.tap(find.widgetWithText(WideKey, 'Save'));
    await run(100, step: 50);
  }

  Future<void> away(String text, {double by = -320}) async {
    await tester.drag(find.text(text), Offset(by, 0));
    await run(500, step: 50);
  }
}

void main() {
  setUpAll(loadFonts);

  group('what Orion remembers', () {
    testWidgets('is asked for once, and stands there with the newest first, its day and who wrote it', (tester) async {
      final s = await _page(tester);
      expect(s.asked, [
        {'what': 'list'},
      ]);
      expect(tells('214 requests since'), findsOneWidget);
      expect(tester.getTopLeft(find.text(_money.text)).dy, lessThan(tester.getTopLeft(find.text(_where.text)).dy));
      expect((tells('by you').evaluate().length, tells('by Orion').evaluate().length), (1, 1));
      expect(tells('journal.jsonl'), findsOneWidget);
    });

    testWidgets('is only known to the computer itself, so it can be opened from here', (tester) async {
      final s = await _page(tester, there: false, memory: null);
      expect(s.asked, isEmpty);
      expect(tells('Only Home PC knows'), findsOneWidget);
      s.fake.sent.clear();
      await tester.tap(says('Open Home PC'));
      await s.run(900, step: 50);
      expect(s.fake.of<Open>().single.look, isFalse);
      expect((find.byType(MemoryPage).evaluate().length, find.byType(SessionScreen).evaluate().length), (0, 1));
    });

    testWidgets('comes as soon as the computer answers', (tester) async {
      final s = await _page(tester, there: false, memory: null);
      await s.emit(const LinkChanged('home', LinkState.direct, 9));
      await s.emit(const MachineOpened(machine));
      await s.run(100, step: 50);
      expect(s.asked, [
        {'what': 'list'},
      ]);
      await s.emit(const MemoryTold(_both));
      await s.run(300, step: 50);
      expect(find.text(_money.text), findsOneWidget);
    });

    testWidgets('is not for a device that may only watch', (tester) async {
      final s = await _page(tester, watches: true, memory: null);
      expect(tells('may only watch'), findsOneWidget);
      expect((s.asked.length, find.byType(WideKey).evaluate().length), (0, 0));
    });

    testWidgets('of another computer is not shown here', (tester) async {
      await _page(
        tester,
        memory: const Memory(id: 'office', notes: [_money]),
      );
      expect(find.text(_money.text), findsNothing);
    });
  });

  group('a note', () {
    testWidgets('that was pushed away can be brought back for a few seconds, and only then the computer hears of it', (tester) async {
      final s = await _page(tester);
      await s.away(_money.text);
      expect((find.text(_money.text).evaluate().length, find.text('Note deleted').evaluate().length), (0, 1));
      expect(s.asked, hasLength(1));
      await tester.tap(find.text('Undo'));
      await s.run(400, step: 50);
      expect(find.text(_money.text), findsOneWidget);
      await s.run(6000, step: 500);
      expect(s.asked, hasLength(1));
      await s.away(_money.text);
      await s.run(6000, step: 500);
      expect(s.asked.last, {'what': 'delete', 'n': 7});
      // It does not come back for the moment until the computer has answered.
      expect(find.text(_money.text), findsNothing);
      await s.emit(const MemoryTold(Memory(id: 'home', notes: [_where], requests: 214, since: 1000)));
      await s.run(300, step: 50);
      expect((find.text(_money.text).evaluate().length, find.text(_where.text).evaluate().length), (0, 1));
    });

    testWidgets('is deleted at once when another one follows, or when the page is left', (tester) async {
      final s = await _page(tester);
      await s.away(_money.text);
      await s.away(_where.text);
      expect(s.asked.last, {'what': 'delete', 'n': 7});
      await tester.binding.handlePopRoute();
      await s.run(500, step: 50);
      expect(s.asked.last, {'what': 'delete', 'n': 4});
    });

    testWidgets('goes to the other side in Arabic, and not to the wrong one', (tester) async {
      final s = await _page(tester, language: 'ar');
      await s.away(_money.text);
      expect(find.text(_money.text), findsOneWidget);
      await s.away(_money.text, by: 320);
      expect(find.text(_money.text), findsNothing);
    });

    testWidgets('can be deleted without pushing: with a screen reader and where it is changed', (tester) async {
      final semantics = tester.ensureSemantics(), s = await _page(tester), node = tester.getSemantics(find.text(_money.text));
      expect(node.getSemanticsData().label, contains('by you'));
      tester.semantics.customAction(find.semantics.byPredicate((n) => n.id == node.id), const CustomSemanticsAction(label: 'Delete'));
      await s.run(400, step: 50);
      expect(find.text(_money.text), findsNothing);
      semantics.dispose();
      await tester.tap(find.text(_where.text));
      await s.run(500, step: 50);
      await tester.tap(find.text('Delete'));
      await s.run(500, step: 50);
      expect((find.text(_where.text).evaluate().length, find.text('Note deleted').evaluate().length), (0, 1));
    });

    testWidgets('is written, and the sheet waits until the computer has taken it', (tester) async {
      final s = await _page(tester);
      await s.write('  The printer is\n called Bruno ');
      expect(s.asked.last, {'what': 'write', 'text': 'The printer is called Bruno'});
      expect(find.byType(Sheet), findsOneWidget);
      await s.emit(
        const MemoryTold(
          Memory(
            id: 'home',
            notes: [
              _where,
              _money,
              MemoryNote(n: 8, text: 'The printer is called Bruno', at: 4000, by: Writer.user),
            ],
          ),
        ),
      );
      await s.run(500, step: 50);
      expect((find.byType(Sheet).evaluate().length, find.text('The printer is called Bruno').evaluate().length), (0, 1));
    });

    testWidgets('that looks like a password is not written, and the sheet says why and keeps the words', (tester) async {
      final s = await _page(tester);
      await s.write('The password is hunter2');
      await s.emit(const MemoryTold(Memory(id: 'home', notes: [_where, _money], refused: NoteRefusal.secret)));
      await s.run(400, step: 50);
      expect(tells('looks like a password'), findsOneWidget);
      expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, 'The password is hunter2');
      // The reason goes with the first letter.
      await tester.enterText(find.byType(EditableText), 'The password is in the safe');
      await s.run(300, step: 50);
      expect(tells('looks like a password'), findsNothing);
    });

    testWidgets('that nobody has heard is not lost', (tester) async {
      final s = await _page(tester);
      await s.write('Something');
      await s.run(7000, step: 500);
      expect(tells('did not answer'), findsOneWidget);
      expect(find.byType(Sheet), findsOneWidget);
    });

    testWidgets('is changed where it stands, and nothing is sent when nothing has changed', (tester) async {
      final s = await _page(tester);
      await tester.tap(find.text(_money.text));
      await s.run(500, step: 50);
      await tester.tap(find.widgetWithText(WideKey, 'Save'));
      await s.run(500, step: 50);
      expect((find.byType(Sheet).evaluate().length, s.asked.length), (0, 1));
      await tester.tap(find.text(_money.text));
      await s.run(500, step: 50);
      await tester.enterText(find.byType(EditableText), 'Money with cents');
      await s.run(100, step: 50);
      await tester.tap(find.widgetWithText(WideKey, 'Save'));
      await s.run(100, step: 50);
      expect(s.asked.last, {'what': 'write', 'n': 7, 'text': 'Money with cents'});
    });

    testWidgets('has at most 300 letters', (tester) async {
      final s = await _page(tester);
      await tester.tap(find.text('Write a note'));
      await s.run(500, step: 50);
      await tester.enterText(find.byType(EditableText), 'a' * 400);
      await s.run(300, step: 50);
      expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, hasLength(300));
      expect(says('300 of 300 letters'), findsOneWidget);
    });
  });

  group('the whole memory', () {
    testWidgets('is switched off and on, and nothing is written while it is off', (tester) async {
      final s = await _page(tester);
      await tester.tap(find.widgetWithText(Item, 'Remember'));
      expect(s.asked.last, {'what': 'switch', 'on': false});
      await s.emit(const MemoryTold(Memory(id: 'home', on: false, notes: [_where, _money], requests: 214, since: 1000)));
      await s.run(400, step: 50);
      expect((tells('nothing is used').evaluate().length, find.text('Write a note').evaluate().length), (1, 0));
      expect(find.text(_money.text), findsOneWidget);
      await tester.tap(find.widgetWithText(Item, 'Remember'));
      expect(s.asked.last, {'what': 'switch', 'on': true});
    });

    testWidgets('that is empty says how a note comes into it', (tester) async {
      await _page(tester, memory: const Memory(id: 'home'));
      expect(tells('No notes yet.'), findsOneWidget);
      expect((says('No requests yet').evaluate().length, find.text('Write a note').evaluate().length), (1, 1));
    });

    testWidgets('that is full has no place for another note, until one goes', (tester) async {
      final s = await _page(
        tester,
        memory: Memory(
          id: 'home',
          notes: [for (var i = 0; i < Memory.most; i++) MemoryNote(n: i, text: 'Note $i', at: 1000 + i)],
        ),
      );
      expect(find.text('Write a note'), findsNothing);
      await s.away('Note 79');
      await tester.tap(find.text('Undo'));
      await s.run(300, step: 50);
      expect(find.text('Write a note'), findsNothing);
      await s.away('Note 79');
      await s.run(6000, step: 500);
      expect(find.text('Write a note'), findsOneWidget);
    });

    testWidgets('is forgotten only with a slide to the end', (tester) async {
      final s = await _page(tester);
      await tester.tap(find.text('Forget everything'));
      await s.run(500, step: 50);
      final box = tester.getRect(find.byType(SlideTo));
      await tester.tap(find.byType(SlideTo));
      await tester.dragFrom(Offset(box.left + 40, box.center.dy), Offset(box.width * 0.5, 0));
      await s.run(500, step: 50);
      expect((s.asked.length, find.byType(SlideTo).evaluate().length), (1, 1));
      await tester.tap(find.text('No, keep them'));
      await s.run(500, step: 50);
      expect((s.asked.length, find.byType(SlideTo).evaluate().length), (1, 0));
      await tester.tap(find.text('Forget everything'));
      await s.run(500, step: 50);
      await tester.dragFrom(Offset(box.left + 40, box.center.dy), Offset(box.width, 0));
      await s.run(900, step: 50);
      expect(s.asked.last, {'what': 'clear'});
      expect(find.byType(SlideTo), findsNothing);
    });

    testWidgets('that is forgotten does not send a note away once more', (tester) async {
      final s = await _page(tester);
      await s.away(_money.text);
      await tester.tap(find.text('Forget everything'));
      await s.run(500, step: 50);
      final box = tester.getRect(find.byType(SlideTo));
      await tester.dragFrom(Offset(box.left + 40, box.center.dy), Offset(box.width, 0));
      await s.run(7000, step: 500);
      expect(s.asked.map((a) => a['what']), ['list', 'clear']);
    });
  });

  group('where there is room for two columns', () {
    Future<void> tap(Show s, String text) async {
      await s.tester.tap(find.text(text));
      await s.run(500, step: 50);
    }

    for (final (name, size) in [('the deck', deck), ('a phone on its side', side), ('a large screen', desk)]) {
      testWidgets('the notes stand beside what can be done with them, on $name', (tester) async {
        await _page(tester, size: size);
        expect(tester.getTopLeft(find.text(_money.text)).dy, lessThan(tester.getTopLeft(find.text(_where.text)).dy));
        final edge = tester.getTopRight(find.text(_money.text)).dx;
        for (final word in ['Remember', 'Write a note', 'Forget everything']) {
          expect(tester.getTopLeft(find.text(word)).dx, greaterThan(edge), reason: word);
        }
        expect(tells('214 requests since'), findsOneWidget);
        expect(tester.takeException(), isNull);
      });
    }

    testWidgets('a note is written there, and the words stay until the computer has taken them', (tester) async {
      final s = await _page(tester, size: deck);
      await tap(s, 'Write a note');
      await tester.enterText(find.byType(EditableText), 'The printer is called  Bruno ');
      await s.run(100, step: 50);
      await tap(s, 'Save');
      expect(s.asked.last, {'what': 'write', 'text': 'The printer is called Bruno'});
      expect(find.byType(EditableText), findsOneWidget);
      await s.emit(
        const MemoryTold(
          Memory(
            id: 'home',
            notes: [
              _where,
              _money,
              MemoryNote(n: 9, text: 'The printer is called Bruno', at: 4000, by: Writer.user),
            ],
            requests: 214,
            since: 1000,
          ),
        ),
      );
      await s.run(500, step: 50);
      expect((find.byType(EditableText).evaluate().length, find.text('The printer is called Bruno').evaluate().length), (0, 1));
    });

    testWidgets('a note that is refused says why and keeps the words', (tester) async {
      final s = await _page(tester, size: deck);
      await tap(s, 'Write a note');
      await tester.enterText(find.byType(EditableText), 'The password is hunter2');
      await s.run(100, step: 50);
      await tap(s, 'Save');
      await s.emit(const MemoryTold(Memory(id: 'home', notes: [_where, _money], requests: 214, since: 1000, refused: NoteRefusal.secret)));
      await s.run(500, step: 50);
      expect(tells('looks like a password'), findsOneWidget);
      expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, 'The password is hunter2');
    });

    testWidgets('a note is changed there, and Escape or "Cancel" leaves it as it is', (tester) async {
      final s = await _page(tester, size: deck);
      s.fake.sent.clear();
      await tap(s, _where.text);
      expect(tester.widget<EditableText>(find.byType(EditableText)).controller.text, _where.text);
      await tester.enterText(find.byType(EditableText), 'Invoices are on E');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await s.run(500, step: 50);
      expect(find.byType(EditableText), findsNothing);
      await tap(s, _where.text);
      await tap(s, 'Cancel');
      await tap(s, _where.text);
      await tap(s, 'Save');
      expect(s.asked, isEmpty);
      await tap(s, _where.text);
      await tester.enterText(find.byType(EditableText), 'Invoices are on E');
      await s.run(100, step: 50);
      await tap(s, 'Save');
      expect(s.asked, [
        {'what': 'write', 'n': 4, 'text': 'Invoices are on E'},
      ]);
    });

    testWidgets('a deleted note can be brought back for a few seconds', (tester) async {
      final s = await _page(tester, size: deck);
      s.fake.sent.clear();
      await tap(s, _where.text);
      await tap(s, 'Delete');
      expect((find.text(_where.text).evaluate().length, find.text('Note deleted').evaluate().length), (0, 1));
      await tap(s, 'Undo');
      expect(find.text(_where.text), findsOneWidget);
      await s.run(6000, step: 100);
      expect(s.asked, isEmpty);
      await tap(s, _where.text);
      await tap(s, 'Delete');
      await s.run(6000, step: 100);
      expect(s.asked, [
        {'what': 'delete', 'n': 4},
      ]);
      expect(find.text('Write a note'), findsOneWidget);
    });

    testWidgets('everything is forgotten only after a second touch in another place', (tester) async {
      final s = await _page(tester, size: deck);
      s.fake.sent.clear();
      final at = tester.getCenter(find.text('Forget everything'));
      await tester.tapAt(at);
      await s.run(500, step: 50);
      expect(tells('cannot be undone'), findsOneWidget);
      await tester.tapAt(Offset(tester.getTopLeft(find.text('Cancel')).dx + 4, at.dy));
      await s.run(500, step: 50);
      expect((s.asked.length, tells('cannot be undone').evaluate().length), (0, 0));
      await tap(s, 'Forget everything');
      await tap(s, 'Forget everything');
      expect(s.asked, [
        {'what': 'clear'},
      ]);
    });

    testWidgets('nothing is written or changed while it is off', (tester) async {
      final s = await _page(
        tester,
        size: deck,
        memory: const Memory(id: 'home', on: false, notes: [_where, _money]),
      );
      expect((find.text('Write a note').evaluate().length, tells('Nothing is written down').evaluate().length), (0, 1));
      await tap(s, _where.text);
      expect(find.byType(EditableText), findsNothing);
      s.fake.sent.clear();
      await tap(s, 'Remember');
      expect(s.asked, [
        {'what': 'switch', 'on': true},
      ]);
    });

    testWidgets('a computer that is not connected can be opened from there', (tester) async {
      final s = await _page(tester, size: deck, there: false, memory: null);
      expect(tells('Only Home PC knows'), findsOneWidget);
      s.fake.sent.clear();
      await tap(s, 'Open Home PC');
      await s.run(900, step: 50);
      expect(s.fake.of<Open>().single.id, 'home');
      expect(find.byType(MemoryPage), findsNothing);
    });

    testWidgets('it is reached from the earlier requests', (tester) async {
      final s = await open(tester);
      await tap(s, 'Home PC');
      await tap(s, 'Earlier requests');
      await tap(s, 'What Orion remembers');
      expect(find.byType(MemoryPage), findsOneWidget);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('it stands in the menu of a large screen', (tester) async {
      final s = await open(tester, size: desk);
      await tap(s, 'Home PC');
      await tap(s, 'What Orion remembers');
      expect(find.byType(MemoryPage), findsOneWidget);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));
  });
}
