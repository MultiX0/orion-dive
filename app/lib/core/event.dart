/// Everything the core tells the interface. See docs/CORE.md.
library;

import 'dart:convert';

import 'model.dart';

sealed class CoreEvent {
  const CoreEvent();

  /// Null for a message that this version does not know, or that is broken.
  static CoreEvent? parse(String text) {
    try {
      return of(asJson(jsonDecode(text)));
    } on FormatException {
      return null;
    }
  }

  static CoreEvent? of(Json j) => switch (j['on']) {
    'ready' => Ready(
      me: Device.of(j.object('me')),
      settings: Settings(j.object('settings')),
      keys: {for (final e in _keyStates(j['keys'])) e.provider: e},
      devices: [for (final d in j.objects('devices')) Device.of(d)],
      guests: [for (final d in j.objects('guests')) Device.of(d)],
      host: HostState.of(j.object('host')),
    ),
    'settings' => SettingsChanged(Settings(j.object('settings'))),
    'key' => KeyChanged.of(j),
    'voices' => VoicesListed(j.text('provider'), [for (final v in j.objects('list')) VoiceName.of(v)]),
    'devices' => DevicesChanged([for (final d in j.objects('list')) Device.of(d)]),
    'guests' => GuestsChanged([for (final d in j.objects('list')) Device.of(d)]),
    'host' => HostChanged(HostState.of(j)),
    'invite' => InviteChanged(j.text('code') == '' ? null : j.text('code'), j.text('link'), j.whole('seconds')),
    'paired' => Paired(j.text('side') == 'guest' ? PairSide.guest : PairSide.controls, Device.of(j.object('device'))),
    'link' => LinkChanged(j.text('id'), named(LinkState.values, j.text('state'), LinkState.closed), j.whole('ms')),
    'machine' => MachineOpened(Machine.of(j)),
    'phase' => PhaseChanged(named(Phase.values, j.text('phase'), Phase.idle)),
    // An older core calls the first field `on`, which is also the name of the event.
    'listening' => ListeningChanged(j.flag('open', j.flag('on')), j.flag('speech')),
    'heard' => Heard(j.text('text'), j.whole('settled'), j.flag('final')),
    'asked' => Requested(j.whole('id'), j.text('text')),
    'say' => Say(j.whole('id'), j.text('text'), j.flag('end')),
    'spoken' => Spoken(j.whole('id'), j.whole('chars'), j.flag('end')),
    'level' => Level(j.number('mic').clamp(0, 1).toDouble(), j.number('voice').clamp(0, 1).toDouble()),
    'mark' => Mark.of(j),
    'pointer' => PointerMoved(j.number('x').clamp(0, 1).toDouble(), j.number('y').clamp(0, 1).toDouble()),
    'did' => Did(Step.of(j)),
    'job' => JobChanged([for (final p in j.objects('parts')) Part.of(p)]),
    'value' => ValueRead(Figure.of(j)),
    'mode' => ModeChanged(j.text('id'), named(Mode.values, j.text('mode'), Mode.ask), known(Mode.values, j.text('wanted'))),
    'confirm' => Confirm(Question.of(j)),
    'touch' => TouchNeeded(j.whole('id')),
    'settled' => Settled(j.whole('id'), j.flag('yes')),
    'cost' => Cost(Spending.of(j)),
    'picture' => PictureReady(j.whole('n'), j.whole('w'), j.whole('h')),
    'sight' => SightChanged(j.text('id'), j.text('why').isEmpty ? Sight.clear : named(Sight.values, j.text('why'), Sight.other)),
    'memory' => MemoryTold(Memory.of(j)),
    'history' => HistoryRead(j.text('id'), [for (final p in j.objects('list')) Past.of(p)]),
    'trouble' => Troubled(Fault.of(j)),
    _ => null,
  };

  /// The document does not say whether `keys` in `ready` is a list or an object. Both are read.
  static Iterable<KeyChanged> _keyStates(Object? keys) => switch (keys) {
    final List<Object?> l => l.whereType<Map<Object?, Object?>>().map((m) => KeyChanged.of(asJson(m))),
    final Map<Object?, Object?> m => asJson(
      m,
    ).entries.map((e) => KeyChanged.of(e.value is Map ? {...asJson(e.value), 'provider': e.key} : {'provider': e.key, 'state': e.value})),
    _ => const [],
  };
}

final class Ready extends CoreEvent {
  const Ready({required this.me, required this.settings, this.keys = const {}, this.devices = const [], this.guests = const [], this.host = const HostState()});
  final Device me;
  final Settings settings;
  final Map<String, KeyChanged> keys;
  final List<Device> devices, guests;
  final HostState host;
}

final class SettingsChanged extends CoreEvent {
  const SettingsChanged(this.settings);
  final Settings settings;
}

final class KeyChanged extends CoreEvent {
  const KeyChanged(this.provider, this.state, {this.detail = '', this.inFile = false});
  KeyChanged.of(Json j) : this(j.text('provider'), named(KeyState.values, j.text('state'), KeyState.none), detail: j.text('detail'), inFile: j.text('kept') == 'file');
  final String provider, detail;
  final KeyState state;

  /// It lies in a file, because this system has no secret store.
  final bool inFile;
}

final class VoicesListed extends CoreEvent {
  const VoicesListed(this.provider, this.list);
  final String provider;
  final List<VoiceName> list;
}

final class DevicesChanged extends CoreEvent {
  const DevicesChanged(this.list);
  final List<Device> list;
}

final class GuestsChanged extends CoreEvent {
  const GuestsChanged(this.list);
  final List<Device> list;
}

final class HostChanged extends CoreEvent {
  const HostChanged(this.host);
  final HostState host;
}

final class InviteChanged extends CoreEvent {
  const InviteChanged(this.code, this.link, this.seconds);

  /// Null when the code is over.
  final String? code;
  final String link;
  final int seconds;
}

enum PairSide { controls, guest }

final class Paired extends CoreEvent {
  const Paired(this.side, this.device);
  final PairSide side;
  final Device device;
}

final class LinkChanged extends CoreEvent {
  const LinkChanged(this.id, this.state, [this.ms = 0]);
  final String id;
  final LinkState state;
  final int ms;
}

final class MachineOpened extends CoreEvent {
  const MachineOpened(this.machine);
  final Machine machine;
}

final class PhaseChanged extends CoreEvent {
  const PhaseChanged(this.phase);
  final Phase phase;
}

final class ListeningChanged extends CoreEvent {
  const ListeningChanged(this.on, this.speech);
  final bool on, speech;
}

/// The sentence so far. Its first `settled` code points will not change.
final class Heard extends CoreEvent {
  const Heard(this.text, this.settled, this.last);
  final String text;
  final int settled;
  final bool last;
}

/// The sentence has become a request and is on its way. A yes, a stop or another mode is none.
final class Requested extends CoreEvent {
  const Requested(this.id, this.text);
  final int id;
  final String text;
}

final class Say extends CoreEvent {
  const Say(this.id, this.text, this.end);
  final int id;
  final String text;
  final bool end;
}

/// How far the voice is in one answer, in code points. With `end` it is silent again, also when it was cut off.
final class Spoken extends CoreEvent {
  const Spoken(this.id, this.chars, [this.end = false]);
  final int id, chars;
  final bool end;
}

final class Level extends CoreEvent {
  const Level(this.mic, this.voice);
  final double mic, voice;
}

/// What the model is about to touch, in parts of the screen. Without a size it is a point.
final class Mark extends CoreEvent {
  const Mark(this.kind, this.x, this.y, {this.w = 0, this.h = 0, this.text = ''});
  Mark.of(Json j)
    : this(
        named(MarkKind.values, j.text('kind'), MarkKind.move),
        j.number('x').clamp(0, 1).toDouble(),
        j.number('y').clamp(0, 1).toDouble(),
        w: j.number('w').clamp(0, 1).toDouble(),
        h: j.number('h').clamp(0, 1).toDouble(),
        text: j.text('text'),
      );
  final MarkKind kind;
  final double x, y, w, h;
  final String text;
}

final class PointerMoved extends CoreEvent {
  const PointerMoved(this.x, this.y);
  final double x, y;
}

final class Did extends CoreEvent {
  const Did(this.step);
  final Step step;
}

/// The parts of a longer request, all of them each time. Empty when it is over or has none.
final class JobChanged extends CoreEvent {
  const JobChanged(this.parts);
  final List<Part> parts;
}

final class ValueRead extends CoreEvent {
  const ValueRead(this.figure);
  final Figure figure;
}

/// `wanted` is a freer mode that was asked for aloud. That takes a finger.
final class ModeChanged extends CoreEvent {
  const ModeChanged(this.id, this.mode, [this.wanted]);
  final String id;
  final Mode mode;
  final Mode? wanted;
}

final class Confirm extends CoreEvent {
  const Confirm(this.question);
  final Question question;
}

/// Somebody has said yes to a question for which that is not enough.
final class TouchNeeded extends CoreEvent {
  const TouchNeeded(this.id);
  final int id;
}

final class Settled extends CoreEvent {
  const Settled(this.id, this.yes);
  final int id;
  final bool yes;
}

final class Cost extends CoreEvent {
  const Cost(this.spending);
  final Spending spending;
}

final class PictureReady extends CoreEvent {
  const PictureReady(this.n, this.w, this.h);
  final int n, w, h;
}

final class SightChanged extends CoreEvent {
  const SightChanged(this.id, this.why);
  final String id;
  final Sight why;
}

/// What the open computer remembers. Comes again whenever a note comes, changes or goes.
final class MemoryTold extends CoreEvent {
  const MemoryTold(this.memory);
  final Memory memory;
}

final class HistoryRead extends CoreEvent {
  const HistoryRead(this.id, this.list);
  final String id;
  final List<Past> list;
}

final class Troubled extends CoreEvent {
  const Troubled(this.fault);
  final Fault fault;
}
