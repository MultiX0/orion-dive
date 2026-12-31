import 'package:flutter/widgets.dart';

import '../core/model.dart';
import 'direction.dart';
import 'words.dart';

class English extends Words {
  const English();
  @override
  Locale get locale => const Locale('en');
  @override
  TextDirection get direction => TextDirection.ltr;

  @override
  String get back => 'Back';
  @override
  String get close => 'Close';
  @override
  String get done => 'Done';
  @override
  String get cancel => 'Cancel';
  @override
  String get next => 'Continue';
  @override
  String get later => 'Later';
  @override
  String get remove => 'Remove';
  @override
  String get change => 'Change';
  @override
  String get tryAgain => 'Try again';
  @override
  String get on => 'On';
  @override
  String get off => 'Off';

  @override
  String state(LinkState link, Phase phase, {bool speech = false, bool answers = false, bool stopped = false, bool reached = true, String order = ''}) => switch (link) {
    LinkState.connecting => 'Connecting',
    LinkState.lost => reached ? 'Connection lost' : 'No answer',
    LinkState.off => switch (order) {
      'restart' => 'Restarting',
      'sleep' => 'Asleep',
      _ => 'Switched off',
    },
    LinkState.refused => 'Not allowed',
    LinkState.closed => 'Disconnected',
    _ when phase == Phase.asking => 'Waiting for you',
    _ when phase == Phase.paused => 'Paused',
    _ when speech => 'Listening',
    _ when answers => 'Answering',
    _ => switch (phase) {
      Phase.looking => 'Looking',
      Phase.thinking => 'Thinking',
      Phase.acting => 'Working',
      Phase.done || Phase.failed when stopped => 'Stopped',
      Phase.done => 'Done',
      Phase.failed => 'Not finished',
      _ => 'Connected',
    },
  };
  @override
  String way(LinkState link, int ms) => switch (link) {
    LinkState.direct => ms > 0 ? 'Direct connection, $ms ms' : 'Direct connection',
    LinkState.relay => ms > 0 ? 'Through a relay, $ms ms' : 'Through a relay',
    _ => state(link, Phase.idle),
  };
  @override
  String? apartFrom(LinkState link, String machine, {bool reached = true, String order = ''}) => switch (link) {
    LinkState.lost => reached ? 'Trying again' : '${apart(machine)} does not answer. Is it on?',
    LinkState.off => switch (order) {
      'restart' => 'It connects again by itself.',
      'sleep' => 'It connects again when ${apart(machine)} wakes up.',
      _ => 'It connects again when ${apart(machine)} is on.',
    },
    LinkState.refused => '${apart(machine)} does not know this device any more. Add it again with a new code.',
    LinkState.closed => 'The connection to ${apart(machine)} has ended.',
    _ => null,
  };
  @override
  String get talk => 'Talk';
  @override
  String get microphoneOn => 'Microphone is on';
  @override
  String get type => 'Type';
  @override
  String get send => 'Send';
  @override
  String get stop => 'Stop';
  @override
  String get resume => 'Go on';
  @override
  String get pausedWhy => 'Somebody is using the computer';
  @override
  String get sayHint => 'Say what you need';
  @override
  String get holdHint => 'Hold to talk, or type';
  @override
  String get writeHint => 'Write what you need';
  @override
  String get typeHint => 'Type what you need';
  @override
  String screenOf(String name) => 'Screen of $name';
  @override
  String noPicture(Sight why) => switch (why) {
    Sight.clear => '',
    Sight.locked => 'Somebody has to unlock the computer first. Orion can still open files, play music, run commands and switch it off.',
    Sight.asks => 'The computer asks something that only somebody in front of it can answer.',
    Sight.other => 'There is no new picture at the moment.',
  };
  @override
  String get viewOnly => 'View only';
  @override
  String get takeOver => 'Use it by hand';
  @override
  String get orHoldEscape => 'or hold Esc';
  @override
  String get keyboard => 'Keyboard';
  @override
  String get history => 'Earlier requests';
  @override
  String get noHistory => 'Nothing has been asked yet.';
  @override
  String get disconnect => 'Disconnect';
  @override
  String spent(double v, double limit) => '${usd(v)} of ${usd(limit)} spent';
  @override
  String stillWorking(String name) => 'Orion is still working on ${apart(name)}. Stop it and disconnect?';
  @override
  String get stay => 'Stay';

  static String _topics(String names) {
    final list = [
      for (final n in names.split(',').map((s) => s.trim()).where((s) => s.isNotEmpty))
        switch (n) {
          'temperature' => 'temperature',
          'storage' => 'storage',
          'memory' => 'memory',
          'processor' => 'processor load',
          'programs' => 'running programs',
          'uptime' => 'running time',
          _ => n,
        },
    ];
    return list.length < 2 ? list.join() : '${list.take(list.length - 1).join(', ')} and ${list.last}';
  }

  @override
  String did(Step s) => switch (s.deed) {
    Deed.read => 'Read ${_topics(s.name)}',
    Deed.open => 'Opened ${s.name}',
    Deed.focus => 'Switched to ${s.name}',
    Deed.close => 'Closed ${s.name}',
    Deed.press || Deed.click => s.name.isEmpty ? 'Clicked' : 'Pressed ${s.name}',
    Deed.fill || Deed.type => hiddenLength(s.name) == 1 ? 'Typed 1 character' : 'Typed ${s.name}',
    Deed.run => s.name,
    Deed.power => switch (s.name) {
      'shutdown' => 'Shutting down',
      'restart' => 'Restarting',
      'sleep' => 'Going to sleep',
      'lock' => 'Locked the screen',
      _ => s.name,
    },
    Deed.sound => s.name.isEmpty ? 'Read the volume' : 'Volume ${s.name}',
    Deed.media => 'Used the player',
    Deed.scroll => 'Scrolled',
    Deed.drag => 'Dragged',
    Deed.key => 'Pressed a key',
    Deed.wait => 'Waited',
    Deed.moveFiles => 'Moved ${s.name}',
    Deed.copyFiles => 'Copied ${s.name}',
    Deed.trash => 'Put ${s.name} in the recycle bin',
    Deed.newFolder => 'Made the folder ${s.name}',
    Deed.undoFiles => 'Took back the last step with files',
    Deed.ask => s.name,
    Deed.look || Deed.move => 'Looked',
  };

  @override
  String notDone(Step s) => switch (s.deed) {
    Deed.read => 'Could not read ${_topics(s.name)}',
    Deed.open => 'Could not open ${s.name}',
    Deed.focus => 'Could not switch to ${s.name}',
    Deed.close => 'Could not close ${s.name}',
    Deed.press || Deed.click => s.name.isEmpty ? 'The click did not work' : 'Could not press ${s.name}',
    Deed.fill || Deed.type => 'Could not type',
    Deed.run => s.name,
    Deed.moveFiles => 'Could not move ${s.name}',
    Deed.copyFiles => 'Could not copy ${s.name}',
    Deed.trash => 'Could not remove ${s.name}',
    Deed.newFolder => 'Could not make the folder ${s.name}',
    _ => 'That did not work',
  };

  @override
  String valueLabel(String label) => switch (label) {
    'temperature' => 'Processor',
    'free space' => 'Free space',
    'memory in use' => 'Memory in use',
    'processor load' => 'Processor load',
    'sound' => 'Volume',
    _ => label,
  };

  @override
  String leftOut(Step s) => switch (s.deed) {
    Deed.read => 'Did not read ${_topics(s.name)}',
    Deed.open => 'Did not open ${s.name}',
    Deed.focus => 'Did not switch to ${s.name}',
    Deed.close => 'Did not close ${s.name}',
    Deed.press || Deed.click => s.name.isEmpty ? 'Did not click' : 'Did not press ${s.name}',
    Deed.fill || Deed.type => 'Did not type it',
    Deed.run => 'Did not run the command',
    Deed.power => switch (s.name) {
      'shutdown' => 'Did not shut it down',
      'restart' => 'Did not restart it',
      'sleep' => 'Did not put it to sleep',
      _ => 'Did not do it',
    },
    Deed.moveFiles => 'Did not move ${s.name}',
    Deed.copyFiles => 'Did not copy ${s.name}',
    Deed.trash => 'Did not remove ${s.name}',
    _ => 'Did not do it',
  };

  @override
  String get mode => 'Mode';
  @override
  String modeName(Mode m) => switch (m) {
    Mode.look => 'Look only',
    Mode.careful => 'Careful',
    Mode.ask => 'Ask first',
    Mode.auto => 'Auto',
    Mode.full => 'Full access',
  };
  @override
  String modeHow(Mode m) => switch (m) {
    Mode.look => 'Reads and explains, changes nothing.',
    Mode.careful => 'Asks before every change.',
    Mode.ask => 'Works on its own and asks before anything risky or hard to undo.',
    Mode.auto => 'Does not ask. Leaves out what is risky, unless you asked for exactly that.',
    Mode.full => 'Asks only before payments and serious losses. Ends when you disconnect.',
  };
  @override
  String get fullHow => 'Full access can be given while connected. It ends with the connection.';
  @override
  Asked freer(Mode m, String machine) => m == Mode.full
      ? Asked('Give Orion full access?', at: 'to ${apart(machine)}', why: [(text: modeHow(m), heavy: true)], yes: 'Give access', no: no)
      : Asked('Switch to ${modeName(m)}?', at: 'on ${apart(machine)}', why: [(text: modeHow(m), heavy: true)], yes: 'Switch', no: no);

  @override
  (String, String, String) asks(Question q, String machine) {
    final name = apart(q.name), m = apart(machine), n = '\n'.allMatches(q.detail).length + 1, files = n > 1 ? 'these $n items' : name;
    final (window, folder) = q.at.isEmpty ? ('', '') : ('in ${apart(q.at)}', 'to ${apart(q.at)}');
    return switch (q.deed) {
      // Without a name there is nothing to put into the sentence.
      Deed.read || Deed.open || Deed.focus || Deed.close || Deed.newFolder when q.name.isEmpty => ('Go on?', '', 'Yes'),
      Deed.moveFiles || Deed.copyFiles || Deed.trash when q.name.isEmpty && n == 1 => ('Go on?', '', 'Yes'),
      Deed.key when q.name.isEmpty => ('Go on?', window, 'Yes'),
      Deed.read => ('Read ${_topics(q.name)}?', '', 'Read it'),
      Deed.open => ('Open $name?', '', 'Open it'),
      Deed.focus => ('Switch to $name?', '', 'Switch'),
      Deed.close => ('Close $name?', '', 'Close it'),
      Deed.press || Deed.click when q.name.isEmpty => ('Click here?', window, 'Click'),
      Deed.press || Deed.click || Deed.key => ('Press $name?', window, 'Press it'),
      Deed.fill || Deed.type => ('Type this?', window, 'Type it'),
      Deed.drag => ('Drag this?', window, 'Drag it'),
      Deed.run => ('Run this command?', window, 'Run it'),
      Deed.sound => ('Change the volume?', '', 'Change it'),
      Deed.media => ('Use the player?', '', 'Use it'),
      Deed.power => switch (q.name) {
        'shutdown' => ('Shut down $m?', '', 'Shut down'),
        'restart' => ('Restart $m?', '', 'Restart'),
        'sleep' => ('Put $m to sleep?', '', 'Sleep'),
        'lock' => ('Lock the screen of $m?', '', 'Lock it'),
        _ => ('Go on?', '', 'Yes'),
      },
      Deed.moveFiles => ('Move $files?', folder, 'Move'),
      Deed.copyFiles => ('Copy $files?', folder, 'Copy'),
      Deed.trash => ('Put $files in the recycle bin?', '', 'Remove'),
      Deed.newFolder => ('Make the folder $name?', '', 'Make it'),
      Deed.undoFiles => ('Undo the last step with files?', '', 'Undo'),
      Deed.ask when q.name.isNotEmpty => (q.name, '', 'Yes'),
      _ => ('Go on?', window, 'Yes'),
    };
  }

  @override
  String get no => 'No';
  @override
  String get always => 'Yes, and don\'t ask again';
  @override
  String get byHand => 'Answer by hand. A spoken yes is not enough here.';

  @override
  String? does(Question q) => switch (q.effect) {
    Effect.secret => 'Shows stored passwords or keys.',
    Effect.pay => 'Spends money.',
    Effect.send => switch (q.undo) {
      Undo.never => 'Goes out to others and cannot be taken back.',
      Undo.hard => 'Goes out to others and is hard to take back.',
      _ => 'Goes out to others.',
    },
    Effect.guard => 'Leaves the computer less protected.',
    Effect.power => switch (q.name) {
      'shutdown' => 'Orion cannot switch it on again from here.',
      'sleep' => 'Orion cannot wake it up from here.',
      'restart' => 'The connection ends until it is up again.',
      'lock' => null,
      _ => 'The connection can end, and Orion cannot bring it back from here.',
    },
    Effect.install => 'Installs, changes or removes programs.',
    Effect.delete => 'Deletes something.',
    Effect.change || Effect.look || null => null,
  };
  @override
  String? undoes(Undo? u) => switch (u) {
    Undo.easy => 'Can be undone.',
    Undo.hard => 'Hard to undo.',
    Undo.never => 'Cannot be undone.',
    null => null,
  };
  @override
  String amount(Files f, {required bool gone}) {
    final what = [if (f.files > 0) _n(f.files, 'file'), if (f.folders > 0) _n(f.folders, 'folder')].join(' and ');
    return '${gone ? 'Deletes ' : ''}${f.more ? '${gone ? 'm' : 'M'}ore than ' : ''}$what${f.bytes > 0 ? ', ${Words.size(f.bytes)}' : ''}.';
  }

  @override
  String overwrites(int files) => 'Overwrites ${_n(files, 'file')}.';
  @override
  String get steered => 'Text on this computer tried to give Orion orders:';
  @override
  String quoted(String text) => '“$text”';
  @override
  String get atStake => 'The whole computer or all of its data is at stake.';
  @override
  String get beyond => 'Goes beyond what you asked for.';
  @override
  String get unchecked => 'It could not be checked, so you decide.';

  @override
  String trouble(Fault f, {required String machine, required String voice, required double limit}) {
    final m = apart(machine), who = f.place == Place.model ? 'Claude' : voice;
    return switch ((f.place, f.what)) {
      (Place.microphone, Trouble.noPermission) => 'Orion Dive may not use the microphone.',
      (Place.microphone, Trouble.noDevice) => 'There is no microphone.',
      (Place.microphone, _) => 'The microphone does not work.',
      (Place.speaker, Trouble.noDevice) => 'There is no speaker.',
      (Place.speaker, _) => 'The speaker does not work.',
      (Place.link, Trouble.network) => 'Your request did not reach $m.',
      (Place.link, Trouble.notFound) => '$m does not answer. Is it on?',
      (Place.link, _) => 'The connection to $m failed.',
      (Place.pair, Trouble.wrongCode) => 'This code is not right. Look again and type it once more.',
      (Place.pair, Trouble.expired) => 'This code has ended. Let the other device show a new one.',
      (Place.pair, Trouble.network) => 'This device is not online.',
      (Place.pair, _) => 'No device shows this code. Check that both are online.',
      (Place.key, _) => 'This key could not be saved. Orion Dive forgets it when it is closed.',
      (Place.host, Trouble.machine) => '$m did not do it.',
      (Place.host, Trouble.noPermission) => 'The system does not let Orion Dive see this screen.',
      (Place.host, _) => 'This device cannot be controlled right now.',
      (_, Trouble.noKey) => f.place == Place.model ? 'There is no key for Claude yet.' : 'There is no key for $who yet, so nothing is heard or spoken.',
      (_, Trouble.keyRefused) => '$who does not accept this key.',
      (_, Trouble.noCredit) => 'The $who account has no credit left.',
      (_, Trouble.limit) => 'The spending limit of ${usd(double.tryParse(f.detail) ?? limit)} is reached.',
      (_, Trouble.busy) => '$who is busy right now.',
      (Place.model, Trouble.network) => '$m cannot reach Claude.',
      (_, Trouble.network) => '$who cannot be reached.',
      (_, Trouble.declined) => 'Claude declined this request.',
      (_, Trouble.tooLong) => 'This was too long for one request. Ask for the next part.',
      (_, Trouble.machine) => '$m did not do it.',
      (_, Trouble.brokenOff) => 'Your last request was interrupted before it was done.',
      _ => 'Something went wrong.',
    };
  }

  @override
  String? remedy(Fault f) => switch ((f.place, f.what)) {
    (Place.microphone, Trouble.noPermission) => 'Allow it',
    (Place.host, Trouble.machine) => tryAgain,
    (Place.microphone || Place.speaker || Place.host, _) => null,
    (Place.link, _) => tryAgain,
    (Place.pair, _) => null,
    (_, Trouble.noKey) => 'Add the key',
    (_, Trouble.keyRefused) => 'Change the key',
    (_, Trouble.limit) => 'Change the limit',
    (Place.model, Trouble.noCredit || Trouble.busy || Trouble.network || Trouble.machine || Trouble.brokenOff || Trouble.other) => tryAgain,
    _ => null,
  };

  @override
  String get devices => 'Devices';
  @override
  String get addDevice => 'Add a device';
  @override
  String get thisDevice => 'This device';
  @override
  String get settings => 'Settings';
  @override
  String get noDevices => 'No computer added yet.';
  @override
  String get connectedNow => 'Connected now';
  @override
  String get neverSeen => 'Not connected yet';
  @override
  String seen(String ago) => 'Last used $ago';
  @override
  String get rename => 'Rename';
  @override
  String get name => 'Name';

  @override
  String get enterCode => 'Enter a code';
  @override
  String get showCode => 'Show a code';
  @override
  String get enterWhere => 'The other computer shows it in Orion Dive under “Show a code”.';
  @override
  String get fromLink => 'This code came with a link. Continue only if you see it on the screen of your own computer.';
  @override
  String otherWay({required bool shows}) => shows ? 'Control another computer instead' : 'Control this device instead';
  @override
  String get scan => 'Scan it';
  @override
  String get scanHint => 'Point the camera at the code';
  @override
  String get noCamera => 'Orion Dive may not use the camera.';
  @override
  String get typeInstead => 'Type it';
  @override
  String get showWhere => 'Enter it on the device that should control this one. Whoever has the code can see this screen.';
  @override
  String left(String time) => '$time left';
  @override
  String get codeOver => 'This code has ended.';
  @override
  String get codeFailed => 'The code could not be made.';
  @override
  String get newCode => 'New code';
  @override
  String get searching => 'Looking for the device';
  @override
  String added(String name) => '${apart(name)} is added';
  @override
  String mayControl(String name, {bool watches = false}) => '${apart(name)} can now ${watches ? 'watch' : 'control'} this device';

  @override
  String get canBeControlled => 'Can be controlled';
  @override
  String get controlledHow => 'By the devices below, also after a restart.';
  @override
  String get staysAwake => 'Stay awake';
  @override
  String get staysAwakeHow => 'Otherwise it cannot be reached while it sleeps.';
  @override
  String get guests => 'May control it';
  @override
  String get noGuests => 'No device yet.';
  @override
  String get guestsWhere => 'Devices that may control this one are removed under ${quoted(thisDevice)}.';
  @override
  String cannotHost(HostReason r) => switch (r) {
    HostReason.noAccessibility => 'Turn on Orion Dive under Accessibility in the settings of this phone.',
    HostReason.noScreen => 'This device has no screen to show.',
    HostReason.noPortal => 'This desktop does not let programs show its screen.',
    HostReason.notSupported => 'This system cannot be controlled yet.',
    HostReason.none => 'This device cannot be controlled right now.',
  };
  @override
  String get openSystem => 'Open the settings of the phone';

  @override
  String get model => 'Model';
  @override
  String care(Care c) => switch (c) {
    Care.quick => 'Quick',
    Care.standard => 'Standard',
    Care.careful => 'Thorough',
  };
  @override
  String careFor(Care c) => switch (c) {
    Care.quick => 'For short, clear jobs',
    Care.standard => 'For everything',
    Care.careful => 'For long jobs, slower and more costly',
  };
  @override
  String get ownChoice => 'Own choice';
  @override
  String get highEffort => 'high effort';
  @override
  String get limit => 'Spending limit';
  @override
  String get limitHow => 'For one connection. Work stops when it is reached.';
  @override
  String get keys => 'Keys';
  @override
  String get keysHow => 'Kept in the key store of this device. The computer gets the Claude key over the encrypted connection and never stores it.';
  @override
  String get keysInFile => 'This system has no key store. The keys are in a file that only you can read.';
  @override
  String get paste => 'Paste';
  @override
  String keyState(KeyState s) => switch (s) {
    KeyState.none => 'No key',
    KeyState.checking => 'Checking',
    KeyState.good => 'Works',
    KeyState.refused => 'Not accepted',
    KeyState.noCredit => 'No credit left',
    KeyState.offline => 'Could not be checked',
  };
  @override
  String get pasteKey => 'Paste the key';
  @override
  String keyFrom(String place) => 'From $place';
  @override
  String get voice => 'Voice';
  @override
  String get usualVoice => 'The usual one';
  @override
  String get searchVoices => 'Search voices';
  @override
  String get speak => 'Speak answers';
  @override
  String get speakHow => 'Otherwise they are only shown.';
  @override
  String get openMicrophone => 'Open microphone';
  @override
  String get openMicrophoneHow => 'Listens the whole time while connected.';
  @override
  String get speechLanguage => 'Language you speak';
  @override
  String get automatic => 'Automatic';
  @override
  String get display => 'Display';
  @override
  String get language => 'Language';
  @override
  String get asSystem => 'System language';
  @override
  String get calm => 'Calm motion';
  @override
  String get calmHow => 'Things fade instead of moving.';
  @override
  String get marks => 'Show what Orion touches';
  @override
  String get marksHow => 'Drawn over the picture before it happens.';
  @override
  String get picture => 'Picture';
  @override
  String pictureKind(String kind) => switch (kind) {
    'sharp' => 'Sharp',
    'saving' => 'Saves data',
    _ => automatic,
  };
  @override
  String get startWith => 'Open at start';
  @override
  String get nothing => 'Nothing';
  @override
  String get about => 'About';
  @override
  String get version => 'Version';
  @override
  String get openSource => 'Open source under the MIT licence';
  @override
  String get licences => 'Licences';
  @override
  String get whatLeaves => 'What leaves the computer';
  @override
  String get leavesModel => 'Claude receives your request, the list of open windows, pictures of the screen and the output of commands. Password fields are left out.';
  @override
  String get leavesVoice => 'Your voice goes to the speech service that you choose.';
  @override
  String get leavesNothingElse => 'Nothing is sent to us.';

  @override
  String get welcome => 'Talk to your computers';
  @override
  String get welcomeHow => 'Say what you need. Orion does it on your computer while you watch.';
  @override
  String get whichUse => 'What is this device for?';
  @override
  String get useControls => 'It controls my computers';
  @override
  String get useControlsHow => 'A phone, a handheld, a laptop';
  @override
  String get useControlled => 'It is controlled';
  @override
  String get useControlledHow => 'The computer that stays at home';
  @override
  String get claudeKey => 'Your Claude key';
  @override
  String get claudeKeyHow => 'Orion works with your own account. You see the cost of every request.';
  @override
  String get voiceKey => 'Your Fish Audio key';
  @override
  String get voiceKeyHow => 'For listening and speaking. Without it you can type.';
  @override
  String get letHear => 'Let Orion hear you';
  @override
  String get letHearHow => 'Your phone will ask you for the microphone. Without it you can still type.';
  @override
  String get hearsWhileHeld => 'Hold the button and speak. Let go when you are done.';
  @override
  String get hearsOnlyOn => 'It listens only while the microphone is on, and you always see when it is.';
  @override
  String get allowMicrophone => 'Allow the microphone';
  @override
  String get missingCore => 'A part of Orion Dive is missing. Please install it again.';

  // The pages of a phone
  @override
  String get addComputer => 'Add a computer';
  @override
  String get noComputer => 'No computer yet';
  @override
  String get noComputerHow => 'Open Orion Dive on your computer and let it show a code. You enter it here once.';
  @override
  String running(String what) => what.isEmpty ? 'On' : 'On, $what';
  @override
  String get locked => 'locked';
  @override
  String usedAgo(String ago) => 'Used $ago';
  @override
  String notReachable(String? ago) => ago == null ? 'Not reachable' : 'Not reachable, used $ago';
  @override
  String get neverOpened => 'Never opened';
  @override
  String get inUse => 'In use elsewhere';
  @override
  String talkTo(String name) => 'Talk to ${apart(name)}';
  @override
  String writeTo(String name) => 'Write to ${apart(name)}';
  @override
  String watch(String name) => 'Watch ${apart(name)}';
  @override
  String get liftToSend => 'Release to send';
  @override
  String get throwAway => 'Throw it away';
  @override
  String get lastRequest => 'Last request';
  @override
  String controlThis({required bool phone}) => 'Control this ${phone ? 'phone' : 'computer'}';
  @override
  String get controlFrom => 'From your other devices';
  @override
  String thisOne({required bool phone}) => 'This ${phone ? 'phone' : 'computer'}';
  @override
  String guestsIn({required bool phone}) => 'Devices that may control this ${phone ? 'phone' : 'computer'} are removed in the settings, under ${quoted(devices)}.';
  @override
  String keysWork(int good, int all) => '$good of $all ${good == 1 ? 'works' : 'work'}';
  @override
  String get checkAgain => 'Check again';
  @override
  String get listensWhile => 'Listens while connected';
  @override
  String get noVoice => 'No voice with this name.';
  @override
  String get memory => 'What Orion remembers';
  @override
  String removeWhat(String name) => 'Remove ${apart(name)}?';
  @override
  String get removeHow => 'To control it again you need a new code.';
  @override
  String removeGuestHow({required bool phone}) => 'It can no longer see or control this ${phone ? 'phone' : 'computer'}.';
  @override
  String get slideToRemove => 'Slide to remove';
  @override
  String get keepIt => 'No, keep it';
  @override
  String took(int s) => s < 60 ? _n(s, 'second') : _n((s / 60).round(), 'minute');
  @override
  String get askAgain => 'Ask again';
  @override
  String get remembers => 'Remember';
  @override
  String get remembersOff => 'Nothing is written down, and nothing is used.';
  @override
  String requestsSince(int n, DateTime? since, DateTime now) {
    if (n == 0 || since == null) return 'No requests yet';
    final d = day(since, now);
    return '${_n(n, 'request')} since ${d == 'Today' || d == 'Yesterday' ? d.toLowerCase() : d}';
  }

  @override
  String get noNotes => 'No notes yet. Say “Remember that the invoices are in the folder Office”, or write one here.';
  @override
  String noteFrom(DateTime then, DateTime now, {required bool orion}) => '${day(then, now)}, by ${orion ? 'Orion' : 'you'}';
  @override
  String get writeNote => 'Write a note';
  @override
  String get changeNote => 'Change the note';
  @override
  String get noteHint => 'What Orion should know next time';
  @override
  String lettersOf(int n, int most) => '$n of $most letters';
  @override
  String get save => 'Save';
  @override
  String get delete => 'Delete';
  @override
  String get noteGone => 'Note deleted';
  @override
  String get undo => 'Undo';
  @override
  String get notesFull => 'There is room for ${Memory.most} notes. Delete one to write another.';
  @override
  String noteRefused(NoteRefusal why) => switch (why) {
    NoteRefusal.secret => 'This looks like a password, a key or the number of a card. Orion does not write such things down.',
    NoteRefusal.long => 'A note has at most ${Memory.longest} letters.',
    NoteRefusal.full => notesFull,
  };
  @override
  String noteUnheard(String name) => '${apart(name)} did not answer, so the note is not written.';
  @override
  String get forgetAll => 'Forget everything';
  @override
  String get forgetAllWhat => 'Forget everything?';
  @override
  String forgetAllHow(String name, {required bool phone}) =>
      'All notes and earlier requests are deleted, on ${apart(name)} and on this ${phone ? 'phone' : 'computer'}. This cannot be undone.';
  @override
  String get slideToForget => 'Slide to forget';
  @override
  String get keepThem => 'No, keep them';
  @override
  String get onlyHints =>
      'Notes are hints for Orion and never allow anything. Forgetting leaves the record of what it did on the computer, in ${apart('journal.jsonl')}.';
  @override
  String memoryApart(String name) => 'Only ${apart(name)} knows what is remembered about it. Open it to see and change that.';
  @override
  String memoryWatches(String name) => 'This device may only watch ${apart(name)}, so it does not see what is remembered.';
  @override
  String openIt(String name) => 'Open ${apart(name)}';

  // The session on a phone
  @override
  String get holdToTalk => 'Hold to talk';
  @override
  String get hushVoice => 'Stop the voice';
  @override
  String workingAt(int step, int of) => 'Working, step $step of $of';
  @override
  String doing(MarkKind? kind, String name) => switch (kind) {
    MarkKind.press => name.isEmpty ? 'Clicking' : 'Pressing $name',
    MarkKind.type => hiddenLength(name) == 1 ? 'Typing 1 character' : 'Typing $name'.trim(),
    MarkKind.scroll => 'Scrolling',
    _ => name,
  };
  @override
  String seconds(int s) => s < 60 ? '$s s' : '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
  @override
  String doneAlready(int steps) => '$steps done';
  @override
  String stoppedAfter(int steps) => steps == 0 ? 'Stopped' : '${this.steps(steps)}, then stopped';
  @override
  String get wholeScreen => 'Show the whole screen';
  @override
  String get fullScreen => 'Full screen';
  @override
  String get leaveFullScreen => 'Leave full screen';
  @override
  String get you => 'You';
  @override
  String get piece => 'A piece of the screen';
  @override
  String spentOf(double limit) => limit > 0 ? 'of ${usd(limit)} spent' : 'spent';
  @override
  String slideTo(Question q) => switch ((q.deed, q.effect)) {
    (Deed.power, _) => switch (q.name) {
      'shutdown' => 'Slide to shut down',
      'restart' => 'Slide to restart',
      'sleep' => 'Slide to put it to sleep',
      _ => 'Slide to go on',
    },
    (_, Effect.pay) => 'Slide to pay',
    (_, Effect.send) => 'Slide to send',
    (_, Effect.delete) => 'Slide to delete',
    (Deed.run, _) => 'Slide to run it',
    (Deed.press || Deed.click || Deed.key, _) => 'Slide to press it',
    _ => 'Slide to go on',
  };
  @override
  String get slideToFull => 'Slide to give access';
  @override
  String keep(Question q) {
    final f = q.files, one = f == null ? !q.detail.contains('\n') : f.files + f.folders == 1 && !f.more;
    return q.effect != Effect.delete ? no : (one ? keepIt : keepThem);
  }

  static String _n(int n, String one) => n == 1 ? '1 $one' : '${Words.number(n)} ${one}s';
  @override
  String ago(DateTime then, DateTime now) {
    final d = now.difference(then);
    if (d.inSeconds < 60) return 'just now';
    if (d.inMinutes < 60) return '${_n(d.inMinutes, 'minute')} ago';
    if (d.inHours < 24) return '${_n(d.inHours, 'hour')} ago';
    if (d.inDays < 2) return 'yesterday';
    if (d.inDays < 14) return '${d.inDays} days ago';
    if (d.inDays < 60) return '${d.inDays ~/ 7} weeks ago';
    return 'on ${day(then, now)}';
  }

  static const _months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
  @override
  String day(DateTime then, DateTime now) {
    final days = DateTime(now.year, now.month, now.day).difference(DateTime(then.year, then.month, then.day)).inHours / 24;
    if (days.round() == 0) return 'Today';
    if (days.round() == 1) return 'Yesterday';
    return '${then.day} ${_months[then.month - 1]}${then.year == now.year ? '' : ' ${then.year}'}';
  }

  @override
  String steps(int n) => _n(n, 'step');
  @override
  String both(String a, String b) => '$a, $b';
}
