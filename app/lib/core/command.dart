/// Everything the interface asks of the core. See docs/CORE.md.
library;

import 'model.dart';

sealed class Command {
  const Command();
  String get name;
  Json get fields => const {};
  Json toJson() => {'do': name, ...fields};
}

final class Start extends Command {
  const Start({required this.dataDir, required this.device, required this.os});
  final String dataDir, device;
  final Os os;
  @override
  String get name => 'start';
  @override
  Json get fields => {'data_dir': dataDir, 'name': device, 'os': wire(os)};
}

/// Any part of the settings object.
final class ChangeSettings extends Command {
  const ChangeSettings(this.patch);
  final Json patch;
  @override
  String get name => 'settings';
  @override
  Json get fields => patch;
}

/// Stores a key and checks it. An empty value removes it.
final class SetKey extends Command {
  const SetKey(this.provider, this.value);
  final String provider, value;
  @override
  String get name => 'key';
  @override
  Json get fields => {'provider': provider, 'value': value};
}

final class CheckKey extends Command {
  const CheckKey(this.provider);
  final String provider;
  @override
  String get name => 'check_key';
  @override
  Json get fields => {'provider': provider};
}

final class ListVoices extends Command {
  const ListVoices(this.provider);
  final String provider;
  @override
  String get name => 'voices';
  @override
  Json get fields => {'provider': provider};
}

/// Lets this device be controlled, or no longer. With `awake` it does not fall asleep on its own meanwhile.
final class SetHost extends Command {
  const SetHost({this.on, this.awake});
  final bool? on, awake;
  @override
  String get name => 'host';
  @override
  Json get fields => {'on': ?on, 'awake': ?awake};
}

final class Invite extends Command {
  const Invite(this.on);
  final bool on;
  @override
  String get name => 'invite';
  @override
  Json get fields => {'on': on};
}

final class Pair extends Command {
  const Pair(this.code);
  final String code;
  @override
  String get name => 'pair';
  @override
  Json get fields => {'code': code};
}

final class Rename extends Command {
  const Rename(this.id, this.to);
  final String id, to;
  @override
  String get name => 'rename';
  @override
  Json get fields => {'id': id, 'name': to};
}

final class Forget extends Command {
  const Forget(this.id);
  final String id;
  @override
  String get name => 'forget';
  @override
  Json get fields => {'id': id};
}

final class SetGuest extends Command {
  const SetGuest(this.id, {required this.viewOnly});
  final String id;
  final bool viewOnly;
  @override
  String get name => 'guest';
  @override
  Json get fields => {'id': id, 'view_only': viewOnly};
}

final class SetMode extends Command {
  const SetMode(this.id, this.mode);
  final String id;
  final Mode mode;
  @override
  String get name => 'mode';
  @override
  Json get fields => {'id': id, 'mode': wire(mode)};
}

final class Open extends Command {
  const Open(this.id, {this.look = false});
  final String id;

  /// Only to look at it. A device that works with it keeps it then.
  final bool look;
  @override
  String get name => 'open';
  @override
  Json get fields => {'id': id, if (look) 'look': true};
}

final class Leave extends Command {
  const Leave();
  @override
  String get name => 'leave';
}

/// The size in real pixels that the picture has on this screen.
final class Watch extends Command {
  const Watch({required this.on, this.w = 0, this.h = 0, this.fps = 0});
  final bool on;
  final int w, h, fps;
  @override
  String get name => 'view';
  @override
  Json get fields => {'on': on, 'w': w, 'h': h, 'fps': fps};
}

/// The user begins to type, so the computer can get ready.
final class Soon extends Command {
  const Soon();
  @override
  String get name => 'soon';
}

/// Says a sentence of the interface aloud, if the user is speaking and not typing.
final class Speak extends Command {
  const Speak(this.text);
  final String text;
  @override
  String get name => 'speak';
  @override
  Json get fields => {'text': text};
}

final class Ask extends Command {
  const Ask(this.text);
  final String text;
  @override
  String get name => 'ask';
  @override
  Json get fields => {'text': text};
}

final class Stop extends Command {
  const Stop();
  @override
  String get name => 'stop';
}

final class Resume extends Command {
  const Resume();
  @override
  String get name => 'resume';
}

final class Answer extends Command {
  const Answer(this.id, {required this.yes, this.session = false});
  final int id;
  final bool yes;

  /// It holds for every step of this kind, until the connection ends.
  final bool session;
  @override
  String get name => 'answer';
  @override
  Json get fields => {'id': id, 'yes': yes, 'session': session};
}

final class Listen extends Command {
  const Listen(this.on);
  final bool on;
  @override
  String get name => 'listen';
  @override
  Json get fields => {'on': on};
}

final class Talk extends Command {
  const Talk({required this.down});
  final bool down;
  @override
  String get name => 'talk';
  @override
  Json get fields => {'down': down};
}

final class Hush extends Command {
  const Hush();
  @override
  String get name => 'hush';
}

final class ReadHistory extends Command {
  const ReadHistory(this.id, {this.before, this.count = 30});
  final String id;
  final int? before;
  final int count;
  @override
  String get name => 'history';
  @override
  Json get fields => {'id': id, 'before': ?before, 'count': count};
}

/// What is done with the memory of the open computer. The answer to all of them is what it remembers now.
final class Remember extends Command {
  const Remember.list() : fields = const {'what': 'list'};

  /// A new note, or one in the place of the note `n`.
  Remember.write(String text, {int? n}) : fields = {'what': 'write', 'n': ?n, 'text': text};
  Remember.delete(int n) : fields = {'what': 'delete', 'n': n};
  Remember.turn({required bool on}) : fields = {'what': 'switch', 'on': on};

  /// Forgets everything, also the earlier requests on this device.
  const Remember.nothing() : fields = const {'what': 'clear'};
  @override
  final Json fields;
  @override
  String get name => 'memory';
}

enum HandButton { left, middle, right }

/// The user's own mouse and keyboard, as `Input` in docs/PROTOCOL.md. Coordinates run from 0 to 1 over the other screen.
final class Hand extends Command {
  Hand.move(double x, double y) : fields = {'kind': 'move', 'x': _part(x), 'y': _part(y)};
  Hand.down(double x, double y, [HandButton button = HandButton.left]) : fields = {'kind': 'down', 'x': _part(x), 'y': _part(y), 'button': button.name};
  Hand.up(double x, double y, [HandButton button = HandButton.left]) : fields = {'kind': 'up', 'x': _part(x), 'y': _part(y), 'button': button.name};

  /// Wheel steps. Positive `dy` scrolls down, positive `dx` right.
  Hand.scroll(double x, double y, int dx, int dy) : fields = {'kind': 'scroll', 'x': _part(x), 'y': _part(y), 'dx': dx, 'dy': dy};
  Hand.text(String text) : fields = {'kind': 'text', 'text': text};

  /// A chord such as `ctrl+shift+t`.
  Hand.key(String key) : fields = {'kind': 'key', 'key': key};

  @override
  final Json fields;
  @override
  String get name => 'hand';

  /// Five digits are finer than any screen.
  static double _part(double v) => (v.clamp(0, 1) * 1e5).roundToDouble() / 1e5;
}
