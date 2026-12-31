import 'package:flutter/widgets.dart';

import '../core/model.dart';
import 'arabic.dart';
import 'direction.dart';
import 'english.dart';

typedef Reason = ({String text, bool heavy});

/// How a question is put.
class Asked {
  const Asked(this.title, {required this.yes, required this.no, this.at = '', this.detail = '', this.code = false, this.why = const [], this.always = ''});
  final String title, yes, no;

  /// The window or the folder, as the end of the title.
  final String at;

  /// The exact thing it is about: a command or paths (`code`), or a text.
  final String detail;
  final bool code;

  /// What it does and why it is asked, the most important first. `heavy` for what it does, not for what is only said about it.
  final List<Reason> why;

  /// The yes that holds for more than this step. Empty when there is none.
  final String always;
}

/// What was typed into a field for passwords is not told, only how long it is. Null for everything else.
int? hiddenLength(String typed) => int.tryParse(RegExp(r'^(\d+) characters$').firstMatch(typed)?[1] ?? '');

/// Every text of the interface, in one language.
abstract class Words {
  const Words();

  static Words of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Speech>()!.words;

  static const List<Locale> locales = [Locale('en'), Locale('ar')];

  /// `setting` is `system`, `en` or `ar`.
  static Words choose(String setting, Iterable<Locale> system) {
    final code = setting == 'system' ? system.map((l) => l.languageCode).firstWhere((c) => c == 'ar' || c == 'en', orElse: () => 'en') : setting;
    return code == 'ar' ? const Arabic() : const English();
  }

  static bool arabic(String text) => hasArabic(text);

  Locale get locale;
  TextDirection get direction;

  String get back;
  String get close;
  String get done;
  String get cancel;
  String get next;
  String get later;
  String get remove;
  String get change;
  String get tryAgain;
  String get on;
  String get off;

  // The session

  /// `order` is the one after which the computer went away: `shutdown`, `restart` or `sleep`. Without `reached` it has not answered yet.
  String state(LinkState link, Phase phase, {bool speech = false, bool answers = false, bool stopped = false, bool reached = true, String order = ''});
  String way(LinkState link, int ms);

  /// Why nothing is connected, and what happens next. Null while there is nothing to explain.
  String? apartFrom(LinkState link, String machine, {bool reached = true, String order = ''});
  String get talk;
  String get microphoneOn;
  String get type;
  String get send;
  String get stop;
  String get resume;
  String get pausedWhy;
  String get sayHint;
  String get holdHint;
  String get writeHint;
  String get typeHint;
  String screenOf(String name);

  /// Why there is no new picture. Empty when there is one.
  String noPicture(Sight why);
  String get viewOnly;
  String get takeOver;
  String get orHoldEscape;
  String get keyboard;
  String get history;
  String get noHistory;
  String get disconnect;
  String spent(double usd, double limit);
  String stillWorking(String name);
  String get stay;

  // What was done
  String told(Step s) => s.ok
      ? did(s)
      : s.refused
      ? leftOut(s)
      : notDone(s);
  String did(Step step);
  String notDone(Step step);

  /// It was not allowed, so it did not happen.
  String leftOut(Step step);
  String valueLabel(String label);

  // How freely Orion works
  String get mode;
  String modeName(Mode m);
  String modeHow(Mode m);
  String get fullHow;

  /// Before a freer mode is given that was asked for aloud, and always before the freest one.
  Asked freer(Mode m, String machine);

  // Questions
  Asked question(Question q, String machine) {
    final (title, at, yes) = asks(q, machine);
    final paths = switch (q.deed) {
      Deed.open || Deed.moveFiles || Deed.copyFiles || Deed.trash => true,
      _ => false,
    };
    return Asked(
      title,
      at: at,
      detail: q.detail == q.name && q.deed != Deed.type && q.deed != Deed.fill ? '' : q.detail,
      code: paths || q.deed == Deed.run,
      why: why(q),
      yes: yes,
      no: no,
      always: q.session ? always : '',
    );
  }

  /// The question itself, where it happens, and the word for yes.
  (String, String, String) asks(Question q, String machine);
  String get no;
  String get always;

  /// A spoken yes does not count.
  String get byHand;

  /// What a step does and why it is asked, the most important first.
  List<Reason> why(Question q) {
    final f = q.files, gone = q.effect == Effect.delete && q.deed != Deed.trash;
    final counted = f != null && f.files + f.folders > (gone ? 0 : 1), written = f != null && f.replaced > 0;
    final what = [
      if (counted) amount(f, gone: gone),
      if (q.deed != Deed.trash && !(gone && (counted || written))) ?does(q),
      if (written) overwrites(f.replaced),
      if (q.effect case Effect.delete || Effect.install || Effect.change || Effect.guard) ?undoes(q.undo),
    ].join(' ');
    return [
      if (q.tricked.isNotEmpty) ...[(text: steered, heavy: true), (text: quoted(apart(q.tricked)), heavy: false)],
      if (q.critical) (text: atStake, heavy: true),
      if (what.isNotEmpty) (text: what, heavy: true),
      if (q.unasked) (text: beyond, heavy: false),
      if (q.effect == null && q.deed != Deed.ask) (text: unchecked, heavy: false),
    ];
  }

  String? does(Question q);
  String? undoes(Undo? u);

  /// How many files, and how large. `gone` when they will be deleted.
  String amount(Files f, {required bool gone});
  String overwrites(int files);
  String get steered;
  String get atStake;
  String get beyond;
  String get unchecked;

  /// The question as it is said aloud, with the most important reason. The exact thing it is about is there to be read.
  String saidAloud(Asked a, {bool finger = false}) {
    final end = a.title.isEmpty ? 0 : a.title.length - 1;
    final title = a.at.isEmpty ? a.title : '${a.title.substring(0, end)} ${a.at}${a.title.substring(end)}';
    return [title, ?a.why.firstOrNull?.text, if (finger) byHand].join(' ').replaceAll(isolates, '').replaceAll('\u00A0', ' ');
  }

  /// A sentence of somebody else.
  String quoted(String text);

  /// Large numbers in groups, such as 48,210.
  static String number(int n) => n < 10000 ? '$n' : '$n'.replaceAllMapped(RegExp(r'(?<=\d)(?=(\d{3})+$)'), (_) => ',');

  /// An amount of data, such as 3.2 GB.
  static String size(int bytes) {
    var (n, unit) = (bytes.toDouble(), 0);
    while (n >= 999.5 && unit < 4) {
      n /= 1000;
      unit++;
    }
    return apart('${unit == 0 || n >= 9.95 ? n.round() : n.toStringAsFixed(1)} ${const ['B', 'KB', 'MB', 'GB', 'TB'][unit]}');
  }

  String trouble(Fault f, {required String machine, required String voice, required double limit});

  /// The word for what can be done about it, or null when there is nothing.
  String? remedy(Fault f);

  // Devices
  String get devices;
  String get addDevice;
  String get thisDevice;
  String get settings;
  String get noDevices;
  String get connectedNow;
  String get neverSeen;
  String seen(String ago);
  String get rename;
  String get name;

  // Pairing
  String get enterCode;
  String get showCode;
  String get enterWhere;

  /// Under a code that nobody has typed or scanned here.
  String get fromLink;

  /// The way from one of the two pairing screens to the other.
  String otherWay({required bool shows});
  String get scan;
  String get scanHint;
  String get noCamera;
  String get typeInstead;
  String get showWhere;
  String left(String time);
  String get codeOver;
  String get codeFailed;
  String get newCode;
  String get searching;
  String added(String name);
  String mayControl(String name, {bool watches = false});

  // This device as the one that is controlled
  String get canBeControlled;
  String get controlledHow;
  String get staysAwake;
  String get staysAwakeHow;
  String get guests;
  String get noGuests;

  /// Where the devices are removed that control this one, said to somebody who removes one that is controlled from here.
  String get guestsWhere;
  String cannotHost(HostReason reason);
  String get openSystem;

  // Settings
  String get model;
  String care(Care c);
  String careFor(Care c);
  String get ownChoice;
  String get highEffort;
  String get limit;
  String get limitHow;
  String get keys;
  String get keysHow;
  String get keysInFile;
  String get paste;
  String keyState(KeyState s);
  String get pasteKey;
  String keyFrom(String place);
  String get voice;
  String get usualVoice;
  String get searchVoices;
  String get speak;
  String get speakHow;
  String get openMicrophone;
  String get openMicrophoneHow;
  String get speechLanguage;
  String get automatic;
  String get display;
  String get language;
  String get asSystem;
  String get calm;
  String get calmHow;
  String get marks;
  String get marksHow;
  String get picture;
  String pictureKind(String kind);
  String get startWith;
  String get nothing;
  String get about;
  String get version;
  String get openSource;
  String get licences;
  String get whatLeaves;
  String get leavesModel;
  String get leavesVoice;
  String get leavesNothingElse;

  // First start
  String get welcome;
  String get welcomeHow;
  String get whichUse;
  String get useControls;
  String get useControlsHow;
  String get useControlled;
  String get useControlledHow;
  String get claudeKey;
  String get claudeKeyHow;
  String get voiceKey;
  String get voiceKeyHow;
  String get letHear;
  String get letHearHow;
  String get hearsWhileHeld;
  String get hearsOnlyOn;
  String get allowMicrophone;
  String get missingCore;

  // The pages of a phone
  String get addComputer;
  String get noComputer;
  String get noComputerHow;

  /// It is on, and the most important thing about it: its system, or that its screen is locked.
  String running(String what);
  String get locked;
  String usedAgo(String ago);

  /// Without a time it was never used.
  String notReachable(String? ago);
  String get neverOpened;
  String get inUse;
  String talkTo(String name);
  String writeTo(String name);
  String watch(String name);
  String get liftToSend;
  String get throwAway;
  String get lastRequest;

  /// This phone, or in a narrow window of a computer this computer, as something that others may control.
  String controlThis({required bool phone});
  String get controlFrom;

  String thisOne({required bool phone});

  /// The same as `guestsWhere`, for the settings of a phone.
  String guestsIn({required bool phone});
  String keysWork(int good, int all);
  String get checkAgain;
  String get listensWhile;
  String get noVoice;
  String get memory;
  String removeWhat(String name);
  String get removeHow;
  String removeGuestHow({required bool phone});
  String get slideToRemove;
  String get keepIt;
  String took(int seconds);
  String get askAgain;
  String get remembers;
  String get remembersOff;
  String requestsSince(int n, DateTime? since, DateTime now);
  String get noNotes;
  String noteFrom(DateTime then, DateTime now, {required bool orion});
  String get writeNote;
  String get changeNote;
  String get noteHint;
  String lettersOf(int n, int most);
  String get save;
  String get delete;
  String get noteGone;
  String get undo;
  String get notesFull;
  String noteRefused(NoteRefusal why);
  String noteUnheard(String name);
  String get forgetAll;
  String get forgetAllWhat;
  String forgetAllHow(String name, {required bool phone});
  String get slideToForget;
  String get keepThem;
  String get onlyHints;
  String memoryApart(String name);
  String memoryWatches(String name);
  String openIt(String name);

  /// The system of a computer. It has the same name in every language.
  static String system(Os os) => switch (os) {
    Os.windows => 'Windows',
    Os.linux => 'Linux',
    Os.android => 'Android',
    Os.other => '',
  };

  // The session on a phone
  String get holdToTalk;
  String get hushVoice;
  String workingAt(int step, int of);

  /// What Orion is about to touch or does at this moment. `kind` is null when only the thing itself is known.
  String doing(MarkKind? kind, String name);

  /// The seconds of a step that still runs.
  String seconds(int seconds);
  String doneAlready(int steps);

  /// The user has ended it after so many steps.
  String stoppedAfter(int steps);
  String get wholeScreen;
  String get fullScreen;
  String get leaveFullScreen;
  String get you;
  String get piece;
  String spentOf(double limit);

  /// What the button does that has to be pulled, in the word for this very step.
  String slideTo(Question q);
  String get slideToFull;

  /// The white key of a question. What would be deleted stays.
  String keep(Question q);

  // Time and money
  String ago(DateTime then, DateTime now);
  String day(DateTime then, DateTime now);
  String steps(int n);

  /// Two facts beside each other.
  String both(String a, String b);

  String usd(double v) => '\$${v.toStringAsFixed(v > 0 && v < 0.1 ? 3 : 2)}';
  String clock(DateTime t) => '${t.hour}:${t.minute.toString().padLeft(2, '0')}';
}

class Speech extends InheritedWidget {
  const Speech({super.key, required this.words, required super.child});
  final Words words;
  @override
  bool updateShouldNotify(Speech old) => old.words.locale != words.locale;
}

/// The part of a command's result that a person wants to see: its output without the wrapping for the model.
String plainOutput(String detail) {
  final m = RegExp(r'^exit -?\d+\s*(?:<output>)?\s*([\s\S]*?)\s*(?:</output>)?\s*$').firstMatch(detail);
  return (m?[1] ?? detail).trim();
}
