import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:orion_dive/core/event.dart';
import 'package:orion_dive/core/model.dart';
import 'package:orion_dive/design/page.dart';
import 'package:orion_dive/design/slide.dart';
import 'package:orion_dive/features/devices/device_screen.dart';
import 'package:orion_dive/features/history/history_screen.dart';
import 'package:orion_dive/features/memory/memory_screen.dart';
import 'package:orion_dive/features/pairing/enter_code.dart';
import 'package:orion_dive/features/pairing/scan_page.dart';
import 'package:orion_dive/features/pairing/show_code.dart';
import 'package:orion_dive/features/settings/about_page.dart';
import 'package:orion_dive/features/settings/settings_screen.dart';

import '../screens_test.dart' show Look;
import 'stage.dart';

/// The pages of the phone around the session, for `screens_test.dart`. A scene that the other shapes have too looks different here.
final Map<String, Future<void> Function(Look)> pagesOfThePhone = {
  // As the design shows it.
  'settings': (l) async {
    await _home(l, host: const HostState(), more: _voiceOfOrion);
    await _page(l, const SettingsScreen());
    await l.s.emit(const VoicesListed('fish', _voices));
    await l.s.run(400, step: 50);
  },
  'settings_low': (l) async {
    await _home(l, host: const HostState(possible: false), more: _voiceOfOrion);
    await _page(l, const SettingsScreen());
    await l.s.emit(const VoicesListed('fish', _voices));
    await l.s.run(400, step: 50);
    await l.tester.drag(find.byType(Scrollable).last, const Offset(0, -900));
    await l.s.run(500, step: 50);
  },
  'set_list': (l) async {
    await _home(l, host: const HostState(possible: false), voice: false);
    await _page(l, const SettingsScreen());
  },
  'set_model': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.model));
  },
  'set_model_own': (l) async {
    await _home(l, host: const HostState(), more: const {'model': 'claude-opus-5-6', 'effort': 'high', 'limit_usd': 50.0});
    await _page(l, const SettingsScreen(start: Section.model));
  },
  'set_keys': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.keys));
    await l.s.emit(const KeyChanged('elevenlabs', KeyState.refused));
    await l.s.emit(const KeyChanged('openai', KeyState.noCredit));
    await l.tap('Deepgram');
  },
  'set_keys_good': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.keys, provider: 'claude'));
  },
  'set_keys_lost': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.keys));
    await l.s.emit(const Troubled(Fault(Place.key, Trouble.notStored)));
    await l.s.run(400, step: 50);
  },
  'set_voice': (l) async {
    await _home(l, host: const HostState(), more: _voiceOfOrion);
    await _page(l, const SettingsScreen(start: Section.voice));
    await l.s.emit(const VoicesListed('fish', _voices));
    await l.s.run(400, step: 50);
  },
  'set_voice_mute': (l) async {
    await _home(l, host: const HostState(), voice: false);
    await _page(l, const SettingsScreen(start: Section.voice));
  },
  'set_voices': (l) async {
    await _home(l, host: const HostState(), more: _voiceOfOrion);
    await _page(l, const SettingsScreen(start: Section.voice));
    await l.tap(l.words.voice, row: true);
    await l.s.emit(const VoicesListed('fish', _voices));
    await l.s.run(400, step: 50);
  },
  'set_voices_none': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.voice));
    await l.tap(l.words.voice, row: true);
    await l.s.emit(const VoicesListed('fish', _voices));
    await l.tester.enterText(find.byType(EditableText), 'Marlene');
    await l.keyboard(290);
  },
  'set_device': (l) async {
    await _home(
      l,
      host: const HostState(on: true, guest: 'p1'),
      guests: _guests(l),
    );
    await _page(l, const SettingsScreen(start: Section.device));
  },
  'set_device_off': (l) async {
    await _home(l, host: const HostState(), guests: _guests(l));
    await _page(l, const SettingsScreen(start: Section.device));
  },
  'set_device_no': (l) async {
    await _home(l, host: const HostState(possible: false, reason: HostReason.noAccessibility));
    await _page(l, const SettingsScreen(start: Section.device));
  },
  'set_device_never': (l) async {
    await _home(l, host: const HostState(possible: false, reason: HostReason.notSupported));
    await _page(l, const SettingsScreen(start: Section.device));
  },
  'set_language': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.language));
  },
  'set_display': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.display));
  },
  'set_about': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const SettingsScreen(start: Section.about));
  },
  'set_licences': (l) async {
    await _home(l, host: const HostState());
    await _page(
      l,
      LicencesPage(const [
        'Orion Dive',
        'Inter',
        'IBM Plex Sans Arabic',
        'async',
        'camera',
        'characters',
        'collection',
        'flutter',
        'flutter_riverpod',
        'zxing2',
      ], onOpen: (_) {}),
    );
  },
  'device': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _page(l, const DeviceScreen('home'));
  },
  'device_mode': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _page(l, const DeviceScreen('home'));
    await l.tap(l.words.mode);
  },
  'device_remove': (l) async {
    await _home(l, host: const HostState(), guests: _guests(l));
    await _page(l, const DeviceScreen('home'));
    await l.tap(l.words.remove);
  },
  'device_guest': (l) async {
    await _home(l, host: const HostState(on: true), guests: _guests(l));
    await _page(l, const DeviceScreen('p2', guest: true));
  },
  'memory': (l) => _memory(l, notesOf(l)),
  'memory_off': (l) => _memory(l, notesOf(l), on: false),
  'memory_empty': (l) => _memory(l, const [], requests: 0),
  'memory_full': (l) async {
    await _memory(l, [
      for (var i = 0; i < Memory.most; i++)
        MemoryNote(n: i, text: l.t('Note number ${i + 1} about this computer', 'الملاحظة رقم ${i + 1} عن هذا الحاسوب'), at: at(i, 9, 0), by: Writer.values[i % 2]),
    ]);
    await l.tester.drag(find.byType(Scrollable).last, const Offset(0, -9000));
    await l.s.run(900, step: 50);
  },
  'memory_apart': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _page(l, MemoryScreen(device: _main(l)));
  },
  'memory_watch': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _there(l, viewOnly: true);
    await _page(l, MemoryScreen(device: _main(l)));
  },
  'memory_write': (l) async {
    await _memory(l, notesOf(l));
    await l.tap(l.words.writeNote);
    await l.keyboard(290);
    await l.tester.enterText(find.byType(EditableText), l.t('The printer in the office is called Bruno', 'اسم الطابعة في المكتب «سريعة»'));
    await l.s.run(400, step: 50);
  },
  'memory_change': (l) async {
    await _memory(l, notesOf(l));
    await l.tap(notesOf(l)[1].text);
    await l.keyboard(290);
  },
  'memory_secret': (l) async {
    await _memory(l, notesOf(l));
    await l.tap(l.words.writeNote);
    await l.tester.enterText(find.byType(EditableText), l.t('The password of the router is hunter2', 'كلمة مرور الموجّه هي hunter2'));
    await l.s.run(300, step: 50);
    await l.tap(l.words.save);
    await l.s.emit(MemoryTold(Memory(id: 'home', notes: notesOf(l), requests: 214, since: at(153, 9, 0), refused: NoteRefusal.secret)));
    await l.s.run(500, step: 50);
  },
  'memory_gone': (l) async {
    await _memory(l, notesOf(l));
    await l.tester.drag(find.text(notesOf(l)[1].text), Offset(l.language == 'ar' ? 320 : -320, 0));
    await l.s.run(700, step: 50);
  },
  'memory_forget': (l) async {
    await _memory(l, notesOf(l));
    await l.tap(l.words.forgetAll);
  },
  'memory_forget_half': (l) async {
    await _memory(l, notesOf(l));
    await l.tap(l.words.forgetAll);
    final slide = find.byType(SlideTo), rtl = l.language == 'ar', box = l.tester.getRect(slide);
    final g = await l.tester.startGesture(Offset(rtl ? box.right - 40 : box.left + 40, box.center.dy));
    for (var i = 0; i < 10; i++) {
      await g.moveBy(Offset(rtl ? -17 : 17, 0));
      await l.s.run(16);
    }
  },
  'history': (l) => _history(l, _asked(l)),
  'history_open': (l) async {
    await _history(l, _asked(l));
    await l.tap(_asked(l)[1].asked);
  },
  'history_none': (l) => _history(l, const []),
  'code_enter': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const EnterCode());
    await l.keyboard(290);
    await l.tester.enterText(find.byType(EditableText), 'k7qf2');
    await l.s.run(500, step: 50);
  },
  'code_wrong': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _page(l, const EnterCode());
    await l.tester.enterText(find.byType(EditableText), 'k7qf2mxd');
    await l.s.run(400, step: 50);
    await l.s.emit(const Troubled(Fault(Place.pair, Trouble.wrongCode)));
    await l.s.run(600, step: 50);
  },
  'code_search': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _page(l, const EnterCode());
    await l.tester.enterText(find.byType(EditableText), 'k7qf2mxd');
    await l.s.run(1200, step: 50);
  },
  'code_added': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _page(l, const EnterCode());
    await l.tester.enterText(find.byType(EditableText), 'k7qf2mxd');
    await l.s.run(400, step: 50);
    await l.s.emit(Paired(PairSide.controls, home(l.name)));
    await l.s.run(900, step: 50);
  },
  'code_show': (l) async {
    await _home(l, host: const HostState(on: true));
    await _page(l, const ShowCode());
    await l.s.emit(const InviteChanged('K7QF2MXD', 'orion-dive://pair/K7QF2MXD', 102));
    await l.s.run(600, step: 50);
  },
  'code_over': (l) async {
    await _home(l, host: const HostState(on: true));
    await _page(l, const ShowCode());
    await l.s.emit(const InviteChanged('K7QF2MXD', 'orion-dive://pair/K7QF2MXD', 102));
    await l.s.run(300, step: 50);
    await l.s.emit(const InviteChanged(null, '', 0));
    await l.s.run(600, step: 50);
  },
  'code_failed': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const ShowCode());
    await l.s.emit(const HostChanged(HostState()));
    await l.s.run(1800, step: 50);
  },
  'code_joined': (l) async {
    await _home(l, host: const HostState(on: true));
    await _page(l, const ShowCode());
    await l.s.emit(Paired(PairSide.guest, _guests(l).last));
    await l.s.run(600, step: 50);
  },
  'code_no': (l) async {
    await _home(l, host: const HostState(possible: false, reason: HostReason.noAccessibility));
    await _page(l, const ShowCode());
  },
  'scan': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const ScanPage(camera: null, refused: false));
  },
  'scan_no': (l) async {
    await _home(l, host: const HostState());
    await _page(l, const ScanPage(camera: null, refused: true));
  },
  'home': (l) async {
    await _home(l, host: const HostState());
    await _there(l);
  },
  'home_alone': (l) async {
    await _home(l, devices: [_main(l)], host: const HostState(possible: false));
    await _there(l, asked: false);
  },
  'home_dark': (l) async {
    await _home(l, host: const HostState(possible: false));
    await l.s.emit(const LinkChanged('home', LinkState.lost));
    await l.s.run(600, step: 50);
  },
  'home_busy': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _there(l);
    await l.s.emit(Requested(4, l.t('Tidy up my downloads and tell me what was large', 'رتّب مجلد التنزيلات وأخبرني بما كان كبيرًا')));
    await l.s.emit(const PhaseChanged(Phase.acting));
    await l.s.run(600, step: 50);
  },
  'home_asks': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _there(l);
    await l.s.emit(Requested(4, l.t('Shut it down', 'أطفئه')));
    await l.s.emit(const PhaseChanged(Phase.asking));
    await l.s.run(600, step: 50);
  },
  'home_used': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _there(l);
    await l.s.emit(const LinkChanged('home', LinkState.closed));
    await l.s.run(600, step: 50);
  },
  'home_opens': (l) async {
    await _home(l, host: const HostState(possible: false));
    await l.s.emit(const LinkChanged('home', LinkState.connecting));
    await l.s.run(600, step: 50);
  },
  'home_new': (l) async {
    await _home(
      l,
      devices: const [Device(id: 'server', name: 'media-server', os: Os.linux)],
      host: const HostState(possible: false),
    );
    await l.s.run(600, step: 50);
  },
  'home_mute': (l) async {
    await _home(l, host: const HostState(possible: false), voice: false);
    await _there(l);
  },
  'home_watch': (l) async {
    await _home(l, host: const HostState(possible: false));
    await _there(l, viewOnly: true);
  },
  'home_many': (l) async {
    await _home(
      l,
      host: const HostState(possible: false),
      devices: [
        Device(
          id: 'home',
          name: l.t('Living room computer of the whole family', 'حاسوب غرفة الجلوس لكل أفراد العائلة'),
          os: Os.windows,
          seen: film.subtract(const Duration(minutes: 2)),
        ),
        for (final (i, name) in const [
          'Büro',
          'media-server-2026-basement-rack.local',
          'ThinkPad X1 Carbon',
          'جهاز المكتب',
          'raspberrypi',
          'DESKTOP-7QK2M9LXVB',
          'Pixel 11',
          'workshop',
          'old laptop',
          'Mac mini at my parents, second floor',
          'render-01',
        ].indexed)
          Device(
            id: 'd$i',
            name: name,
            os: i == 6 ? Os.android : (i.isEven ? Os.linux : Os.windows),
            seen: i > 8 ? null : film.subtract(Duration(days: 3 * i + 1)),
          ),
      ],
    );
    await _there(l, words: l.t('What is the weather in Amman tomorrow, and do I need a coat', 'كيف سيكون الطقس في عمّان غدًا، وهل أحتاج إلى معطف'));
  },
  'home_none': (l) => l.begin(ready(language: l.language, devices: const [], host: const HostState(possible: false))),
};

const _voices = [
  VoiceName(id: 'v1', name: 'Orion', languages: ['en', 'ar']),
  VoiceName(id: 'v2', name: 'ليلى', languages: ['ar']),
  VoiceName(id: 'v3', name: 'Ethan, calm and close to the microphone', languages: ['en']),
  VoiceName(id: 'v4', name: 'Sarah', languages: ['en', 'de', 'fr', 'es', 'it']),
];
const _voiceOfOrion = <String, Object?>{
  'voice': {
    'ids': {'fish': 'v1'},
  },
};

int at(int days, int hour, int minute) => DateTime(film.year, film.month, film.day - days, hour, minute).millisecondsSinceEpoch;

List<Device> _guests(Look l) => [
  Device(id: 'p1', name: l.t('My tablet', 'جهازي اللوحي'), os: Os.android, seen: film.subtract(const Duration(minutes: 3))),
  Device(id: 'p2', name: 'Orion Deck', os: Os.linux, seen: film.subtract(const Duration(days: 5)), viewOnly: true),
];

/// Opens a page as if somebody had gone there.
Future<void> _page(Look l, Widget page) async {
  l.tester.state<NavigatorState>(find.byType(Navigator).first).push(route<void>(page));
  await l.s.run(900, step: 50);
}

/// What Orion remembers in the pictures.
List<MemoryNote> notesOf(Look l) => [
  MemoryNote(n: 7, text: l.t('Answers about money: with the currency, without cents.', 'الإجابات عن المال: مع العملة ودون قروش.'), at: at(0, 6, 2), by: Writer.user),
  MemoryNote(n: 4, text: l.t(r'Invoices are in D:\Office\Invoices, one folder for each year.', r'الفواتير في D:\Office\Invoices، ولكل سنة مجلد.'), at: at(1, 21, 14)),
  MemoryNote(n: 2, text: l.t('The big screen is the projector in the living room.', '«الشاشة الكبيرة» هي جهاز العرض في غرفة الجلوس.'), at: at(40, 18, 30)),
];

Future<void> _memory(Look l, List<MemoryNote> notes, {bool on = true, int requests = 214}) async {
  await _home(l, host: const HostState(possible: false));
  await _there(l);
  await _page(l, MemoryScreen(device: _main(l)));
  await l.s.emit(MemoryTold(Memory(id: 'home', on: on, notes: notes, requests: requests, since: requests == 0 ? 0 : at(153, 9, 0))));
  await l.s.run(500, step: 50);
}

List<Past> _asked(Look l) => [
  Past(
    at: at(0, 6, 21),
    asked: l.t('How hot is the computer, and how much space is left?', 'كم حرارة الجهاز وكم بقي من المساحة؟'),
    said: l.t('The processor is at 63.5 degrees. 412 gigabytes are free.', 'حرارة المعالج 63.5 درجة. وبقيت 412 غيغابايت فارغة.'),
    did: const [Step(Deed.read, name: 'temperature, storage')],
    usd: 0.013,
    took: 6,
  ),
  Past(
    at: at(0, 6, 9),
    asked: l.t('Delete the old downloads', 'احذف التنزيلات القديمة'),
    said: l.t('15 gigabytes are free again.', 'تحرّرت 15 غيغابايت.'),
    did: const [
      Step(Deed.run, name: 'du -sh ~/Downloads'),
      Step(Deed.run, name: "find ~/Downloads -type f -mtime +90 -not -name '*.iso' -delete"),
      Step(Deed.press, name: 'Empty the bin', ok: false, refused: true),
      Step(Deed.open, name: 'Files', ok: false),
    ],
    usd: 0.041,
    took: 74,
  ),
  Past(at: at(1, 22, 40), asked: l.t('Good night', 'تصبح على خير'), said: l.t('Good night.', 'وأنت من أهله.')),
  Past(
    at: at(1, 19, 5),
    asked: l.t('Write a short note for my brother that I will be home at eight.', 'اكتب ملاحظة قصيرة لأخي أنني سأكون في البيت عند الثامنة.'),
    said: l.t('The note is written and open.', 'الملاحظة مكتوبة ومفتوحة.'),
    did: const [
      Step(Deed.open, name: 'Notepad'),
      Step(Deed.type, name: 'Hey Omar'),
      Step(Deed.key),
    ],
    usd: 0.02,
    took: 11,
  ),
];

Future<void> _history(Look l, List<Past> list) async {
  await _home(l, host: const HostState(possible: false));
  await _page(l, const HistoryScreen('home'));
  await l.s.emit(HistoryRead('home', list));
  await l.s.run(500, step: 50);
}

Device _main(Look l) => Device(id: 'home', name: l.name, os: Os.windows, seen: film.subtract(const Duration(minutes: 12)));

Future<void> _home(Look l, {List<Device>? devices, List<Device> guests = const [], required HostState host, bool voice = true, Json more = const {}}) => l.begin(
  ready(
    language: l.language,
    guests: guests,
    more: more,
    devices:
        devices ??
        [
          _main(l),
          Device(id: 'office', name: l.t('Office', 'المكتب'), os: Os.linux, seen: film.subtract(const Duration(days: 3))),
          const Device(id: 'server', name: 'media-server', os: Os.linux),
        ],
    host: host,
    states: {'claude': KeyState.good, 'fish': voice ? KeyState.good : KeyState.none},
  ),
);

/// The computer answers, and its picture comes. `private` has the pictures of the design, which are not a part of this project.
Future<void> _there(Look l, {bool asked = true, bool viewOnly = false, String? words}) async {
  await l.s.emit(const LinkChanged('office', LinkState.lost));
  await l.s.emit(const LinkChanged('home', LinkState.direct, 9));
  await l.s.emit(MachineOpened(Machine(name: l.name, os: Os.windows, w: 1920, h: 1080, viewOnly: viewOnly)));
  await l.s.emit(const PhaseChanged(Phase.idle));
  if (asked) {
    await l.s.emit(
      HistoryRead('home', [
        Past(at: film.subtract(const Duration(minutes: 12)).millisecondsSinceEpoch, asked: words ?? l.t('Turn off Bluetooth', 'أطفئ البلوتوث'), said: 'Done.', took: 11),
      ]),
    );
  }
  final picture = await remote(l.tester, 'private/desktop') ?? await remote(l.tester, 'settings');
  if (picture != null) await l.s.show(picture);
  await l.s.run(900, step: 50);
}
