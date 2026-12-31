import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:orion_dive_system/system.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/page.dart' as pages;
import '../../design/room.dart';
import '../../words/words.dart';
import '../hands/keys.dart';
import '../history/history_screen.dart';
import '../memory/memory_screen.dart';
import '../pairing/enter_code.dart';
import '../pairing/scan.dart';
import '../pairing/show_code.dart';
import '../settings/settings_screen.dart';
import 'layout.dart';
import 'lens.dart';
import 'line.dart';
import 'phone_view.dart';
import 'session_state.dart';
import 'wide_view.dart';

/// The open device: its picture, what Orion does there, and what is said.
class SessionScreen extends ConsumerStatefulWidget {
  const SessionScreen({super.key});
  @override
  ConsumerState<SessionScreen> createState() => SessionScreenState();
}

/// What the user can do on this screen and what follows from it, the same on every shape. How it looks is the matter of the two views.
class SessionScreenState extends ConsumerState<SessionScreen> {
  final lens = Lens();
  final root = FocusNode(debugLabel: 'session'), pad = FocusNode(debugLabel: 'hands');
  final soft = FocusNode(debugLabel: 'keyboard'), pen = FocusNode(debugLabel: 'field');
  final typed = TextEditingController();

  /// The device this screen was made for. While it fades out another one can already be open.
  late final String? _id;
  late final SessionNotifier session;
  late final Keys keys;
  late final AppLifecycleListener _life;

  Aside aside = Aside.none;

  /// The menu was opened with a key.
  bool byKey = false;

  /// It begins with the modes.
  bool toModes = false;

  /// The user wants to leave while something is still running.
  bool leaving = false;

  /// The question came while he was busy with something else.
  bool sudden = false;

  /// He was writing when it came.
  bool wrote = false;

  /// A mode is being picked in the menu at this moment.
  bool _picks = false;

  /// On a phone on its side the controls go away by themselves, but not while something is going on.
  bool controls = true;
  bool keyboard = false;

  /// The keyboard of the phone covers a part of the screen.
  bool _covered = false;
  Timer? _hide, _space, _look;

  /// The words under the line have just come. A key and a finger are meant for something else, until nobody has pressed anything for a moment.
  Timer? _fresh;
  bool talking = false, _lit = false;

  /// The system is asking for the microphone at this moment.
  bool _asksToHear = false;
  Size _size = Size.zero;

  final told = LineMemory();

  (Size, String) _shown = (Size.zero, '');

  @override
  void initState() {
    super.initState();
    _id = ref.read(sessionProvider)?.device.id;
    session = ref.read(sessionProvider.notifier);
    keys = Keys(send: session.hand, onLeave: endHands);
    _life = AppLifecycleListener(onInactive: letGo, onHide: () => _seen(false), onShow: () => _seen(true));
    lens.addListener(_zoomed);
    _hideSoon();
    _light(true);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final covered = !(ModalRoute.isCurrentOf(context) ?? true);
    // While widgets are built nobody may be told.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _now != null) session.cover(covered);
    });
  }

  @override
  void dispose() {
    _light(false);
    if (_turned) turn(aside: false);
    System.immersive(false);
    _life.dispose();
    for (final t in [_hide, _space, _look, _fresh]) {
      t?.cancel();
    }
    keys.dispose();
    lens.dispose();
    typed.dispose();
    for (final f in [root, pad, soft, pen]) {
      f.dispose();
    }
    super.dispose();
  }

  /// What is true now. A finger or a key can come before this screen has been drawn again, and does something else then than what stands there.
  SessionState? get _now {
    final s = ref.read(sessionProvider);
    return s?.device.id == _id ? s : null;
  }

  /// What is asked now: a question, a freer mode, or whether to leave. Nothing opens over it.
  Object? get topic => leaving ? 'leave' : _now?.wanted ?? _now?.question;
  bool get asks => topic != null;

  /// The window went to the background or came back.
  void _seen(bool on) {
    _light(on && (_now?.there ?? false));
    session.awake(on);
    if (!on) return;
    // It may have been allowed in the settings of the phone meanwhile, or forbidden.
    final heard = System.hears;
    System.look().then((_) {
      if (mounted && System.hears && !heard && !SessionNotifier.hidden) session.awake(true);
    });
  }

  /// The screen of this device stays on while there is something to see on it.
  void _light(bool on) {
    if (_lit != on) System.keepAwake(_lit = on);
  }

  void _hideSoon() {
    _hide?.cancel();
    if (_moving(ref.read(sessionProvider))) return;
    _hide = Timer(const Duration(seconds: 4), () {
      if (mounted && aside == Aside.none && !talking) setState(() => controls = false);
    });
  }

  static bool _moving(SessionState? s) => s != null && (s.busy || !s.connected);

  void tapPicture(Shape shape) {
    if (shape == Shape.side) {
      setState(() => controls = !controls);
      if (controls) _hideSoon();
    } else {
      takeOver();
    }
  }

  /// Not over a question, which has no place on the screen while the hands are on the other computer.
  void takeOver() {
    final s = _now;
    if (s == null || asks || !s.connected || s.watches || s.sight != Sight.clear) return;
    letGo();
    setState(() => aside = Aside.none);
    session.setHands(true);
  }

  void endHands() {
    session.setHands(false);
    root.requestFocus();
  }

  /// What a question has interrupted is still there, and goes on.
  void openTyping([String first = '']) {
    if (asks || !(_now?.serves ?? false)) return;
    letGo();
    final text = typed.text + first;
    typed.value = TextEditingValue(
      text: text,
      selection: TextSelection.collapsed(offset: text.length),
    );
    setState(() => aside = Aside.none);
    session.setTyping(true);
    // The field is there only after this frame, or was about to go.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && (_now?.typing ?? false)) pen.requestFocus();
    });
  }

  /// What a key writes. Together with Ctrl, Alt or the logo key it is an order.
  static String? _letter(KeyEvent e) {
    final keyboard = HardwareKeyboard.instance, c = e.character;
    final writes = e is! KeyUpEvent && c != null && c.isNotEmpty && c.codeUnitAt(0) >= 0x20 && c.codeUnitAt(0) != 0x7F;
    return writes && !keyboard.isControlPressed && !keyboard.isAltPressed && !keyboard.isMetaPressed ? c : null;
  }

  /// Goes on where the cursor is, with a letter that comes before the field has the keyboard or after a question has taken it away.
  bool write(KeyEvent e) {
    final c = _letter(e), v = typed.value;
    if (c == null) return false;
    typed.value = v.replaced(v.selection.isValid ? v.selection : TextSelection.collapsed(offset: v.text.length), c);
    return true;
  }

  void closeTyping() {
    typed.clear();
    session.setTyping(false);
    root.requestFocus();
  }

  /// Not when a question has just come: the core would take "yes" for its answer. The words stay for later.
  void sendTyped() {
    final text = typed.text;
    if (asks || !(_now?.serves ?? false)) return;
    if (text.trim().isEmpty) return closeTyping();
    session.ask(text);
    typed.clear();
    root.requestFocus();
  }

  void microphone() {
    final s = _now, app = ref.read(appProvider), fault = s?.said?.fault;
    if (s == null || asks || !s.serves) return;
    if (!System.hears && !s.listening) return _askToHear(then: microphone);
    if (fault?.what == Trouble.noPermission) return repair(fault!);
    if (!app.hears) {
      final state = app.key(app.settings.voiceProvider);
      session.notice(
        Fault(Place.voice, switch (state) {
          KeyState.refused => Trouble.keyRefused,
          KeyState.noCredit => Trouble.noCredit,
          _ => Trouble.noKey,
        }),
      );
      return;
    }
    session.listen(!s.listening);
  }

  /// Nobody can listen before the user has allowed it, and only a question of the system can bring that about. A refusal is said, with a way back.
  void _askToHear({VoidCallback? then}) {
    if (_asksToHear) return;
    _asksToHear = true;
    System.allowMicrophone().then((yes) {
      _asksToHear = false;
      if (!mounted) return;
      yes ? then?.call() : session.notice(const Fault(Place.microphone, Trouble.noPermission));
    });
  }

  void hold(bool down) {
    if (talking == down || down && (asks || !(_now?.serves ?? false) || !ref.read(appProvider).hears)) return;
    // The question lies over the button, so the finger is gone when it has been answered.
    if (down && !System.hears) return _askToHear();
    talking = down;
    session.talk(down: down);
    if (!mounted) return;
    // The button stays for as long as it is held, also when the phone is turned. When something else has ended the talking, that has to be seen.
    setState(() => controls = controls || down);
    if (!down) _hideSoon();
  }

  /// Whatever takes the button away also ends the holding, or the microphone would stay open with nobody who knows it.
  void letGo() {
    _space?.cancel();
    _space = null;
    hold(false);
  }

  void menu({bool modes = false}) {
    if (asks) return;
    setState(() {
      aside = aside == Aside.menu && toModes == modes ? Aside.none : Aside.menu;
      toModes = modes;
      byKey = !root.hasPrimaryFocus;
    });
  }

  void pick(Mode mode) {
    _picks = true;
    session.want(mode);
    _picks = false;
  }

  void history(Shape shape, String id) {
    if (asks) return;
    if (shape == Shape.desk) {
      setState(() => aside = aside == Aside.history ? Aside.none : Aside.history);
    } else {
      setState(() => aside = Aside.none);
      pages.show<void>(context, HistoryScreen(id));
    }
  }

  void memory(Device device) {
    if (asks) return;
    setState(() => aside = Aside.none);
    pages.show<void>(context, MemoryScreen(device: device));
  }

  void settings() {
    if (asks) return;
    setState(() => aside = Aside.none);
    pages.show<void>(context, const SettingsScreen());
  }

  /// The "Back" of a phone. A question that is not drawn yet keeps it from closing the device.
  void back() {
    final s = _now;
    if (s == null || asks) return;
    if (s.hands) return endHands();
    if (s.typing) return closeTyping();
    if (aside != Aside.none) return setState(() => aside = Aside.none);
    if (_turned) return turn(aside: false);
    // On the phone home goes on looking at it.
    if (Room.of(context).shape == Shape.upright) return session.glance();
    disconnect();
  }

  /// The whole screen of the computer needs the long side of a phone. The way back is the same as from everywhere.
  bool _turned = false;
  void turn({required bool aside}) {
    _turned = aside;
    SystemChrome.setPreferredOrientations(aside ? const [DeviceOrientation.landscapeLeft, DeviceOrientation.landscapeRight] : const []);
  }

  void disconnect() {
    final s = _now;
    if (s == null) return;
    if (s.busy && !leaving) {
      setState(() {
        aside = Aside.none;
        leaving = true;
      });
    } else {
      session.leave();
    }
  }

  bool get _early => _fresh?.isActive ?? false;
  void settle() {
    _fresh?.cancel();
    _fresh = Timer(const Duration(milliseconds: 500), () {});
  }

  void act(VoidCallback does) {
    if (!_early) does();
  }

  void resume() {
    if (_now?.phase == Phase.paused) act(session.resume);
  }

  /// What the word under the line does, once.
  void repair(Fault f) {
    if (_now?.said?.fault == f) mend(f);
  }

  void mend(Fault f) {
    if (asks) return;
    final app = ref.read(appProvider);
    switch ((f.place, f.what)) {
      case (Place.microphone, Trouble.noPermission):
        System.allowMicrophone().then((ok) {
          if (ok && mounted) session.listen(true);
        });
      // The request is gone for good, on the way or on the computer. To ask it again also looks for the connection.
      case (Place.link, Trouble.network) || (_, Trouble.brokenOff):
        session.askAgain(f.detail);
      case (Place.link, _):
        session.openAgain();
      case (_, Trouble.noKey || Trouble.keyRefused):
        pages.show<void>(context, SettingsScreen(start: Section.keys, provider: f.place == Place.voice ? app.settings.voiceProvider : 'claude'));
      case (_, Trouble.limit):
        pages.show<void>(context, const SettingsScreen(start: Section.model));
      default:
        session.askAgain();
    }
  }

  KeyEventResult _key(FocusNode node, KeyEvent e) {
    final s = _now, key = e.logicalKey, own = root.hasPrimaryFocus;
    if (s == null) return KeyEventResult.ignored;
    // Its end counts whatever has come between.
    if (e is KeyUpEvent && key == LogicalKeyboardKey.space && (_space != null || talking)) {
      final short = _space != null;
      letGo();
      if (short) microphone();
      return KeyEventResult.handled;
    }
    if (s.hands || s.typing || asks) return own && s.typing && write(e) ? KeyEventResult.handled : KeyEventResult.ignored;
    if (key == LogicalKeyboardKey.space && (own && s.serves || _space != null || talking)) {
      if (e is KeyDownEvent) {
        _space ??= Timer(const Duration(milliseconds: 260), () {
          _space = null;
          hold(true);
        });
      }
      return KeyEventResult.handled;
    }
    if (e is! KeyDownEvent) return KeyEventResult.ignored;
    if (key == LogicalKeyboardKey.escape) {
      if (aside != Aside.none) {
        setState(() => aside = Aside.none);
        root.requestFocus();
      } else if (s.busy) {
        session.stop();
      }
      // Pressed a moment too late it must not close the device.
      return KeyEventResult.handled;
    }
    if (own && (key == LogicalKeyboardKey.enter || key == LogicalKeyboardKey.numpadEnter)) {
      s.phase == Phase.paused ? resume() : openTyping();
      return KeyEventResult.handled;
    }
    final c = _letter(e);
    if (c == null || c == ' ') return KeyEventResult.ignored;
    openTyping(c);
    return KeyEventResult.handled;
  }

  Asked? question(SessionState s) {
    final w = Words.of(context);
    if (leaving) return Asked(w.stillWorking(s.name), yes: w.disconnect, no: w.stay);
    if (s.wanted != null) return w.freer(s.wanted!, s.name);
    final q = s.question;
    return q == null ? null : w.question(q, s.name);
  }

  /// The answer is for what stood on the screen. Something else may be asked in the meantime.
  void answer(Object? topic, bool yes, bool always) {
    if (topic != this.topic) return;
    switch (topic) {
      case final Question q:
        session.answer(q, yes: yes, session: always);
      case final Mode m:
        yes ? session.setMode(m) : session.want(null);
      default:
        setState(() => leaving = false);
        if (yes) session.leave();
    }
    root.requestFocus();
  }

  /// Goes on under another page as well, where nothing of this screen is drawn.
  void _changed(SessionState? was, SessionState? s) {
    final gone = s == null || s.device.id != _id, talked = talking;
    if (gone || !s.serves) letGo();
    // Before the pad goes, which cannot tell the row of keys any more.
    if (gone || !s.hands) keys.letGo();
    if (gone || was == null) return;
    if (s.link != was.link || s.phase != was.phase && s.phase == Phase.paused || s.said?.fault != was.said?.fault) settle();
    _light(s.there && !SessionNotifier.hidden);
    if (was.hands && !s.hands) {
      lens.reset();
      keyboard = false;
    }
    if (s.finger && !was.finger) session.sayAloud(Words.of(context).byHand);
    final q = s.question, m = s.wanted, asks = q != null && q != was.question, frees = m != null && m != was.wanted;
    if (!asks && !frees) return;
    letGo();
    // Picked in the menu it is no surprise.
    sudden = !_picks && (talked || was.typing || was.hands || aside != Aside.none || SessionNotifier.hidden || Navigator.of(context).canPop());
    wrote = was.typing;
    if (_picks) return;
    _uncover();
    final w = Words.of(context);
    session
      ..cover(Navigator.of(context).canPop())
      ..sayAloud(asks ? w.saidAloud(w.question(q, s.name), finger: q.touch) : w.saidAloud(w.freer(m!, s.name), finger: true));
  }

  /// Nobody finds a question behind another page. A code runs out, so the pages of pairing are closed only by the user, and what lies under them
  /// when they are gone.
  void _uncover() {
    if (!mounted || !asks) return;
    Navigator.of(context).popUntil((r) {
      final pairs = switch (r.settings.arguments) {
        EnterCode() || Scan() || ShowCode() => true,
        _ => false,
      };
      if (pairs) r.popped.then((_) => _uncover());
      return pairs || r.isFirst;
    });
  }

  /// Tells the host how large its picture is here, once things have come to rest.
  void _zoomed() => sees(_shown.$1, _shown.$2);
  void sees(Size points, String kind) {
    final first = _shown.$1.isEmpty;
    _shown = (points, kind);
    if (points.isEmpty) return;
    _look?.cancel();
    void now() {
      if (!mounted) return;
      final ratio = MediaQuery.devicePixelRatioOf(context), m = ref.read(sessionProvider)?.machine;
      var size = _shown.$1 * ratio * lens.zoom;
      // More than there is cannot be seen.
      if (m != null && m.w > 0 && size.width > m.w) size = Size(m.w.toDouble(), m.h.toDouble());
      session.show(size, _shown.$2);
    }

    first ? now() : _look = Timer(const Duration(milliseconds: 300), now);
  }

  /// Why nothing is connected, unless the line already says it better.
  String? apart(SessionState s, Words w) => s.said?.fault?.place == Place.link ? null : w.apartFrom(s.link, s.name, reached: s.reached, order: s.order);

  /// The window has another size than the last time, so nothing glides to its new place.
  bool resized = false;

  @override
  Widget build(BuildContext context) {
    final s = ref.watch(sessionProvider);
    ref.listen(sessionProvider.select(_moving), (_, moving) {
      if (moving && !controls) setState(() => controls = true);
      _hideSoon();
    });
    ref.listen<SessionState?>(sessionProvider, _changed);
    if (s == null || s.device.id != _id) return const SizedBox();
    final size = MediaQuery.sizeOf(context), covers = MediaQuery.viewInsetsOf(context).bottom > 0, shape = shapeOf(size);
    resized = size != _size;
    if (s.typing && _size != Size.zero && shapeOf(_size) != shape) WidgetsBinding.instance.addPostFrameCallback((_) => _writesOn());
    _size = size;
    if (_covered && !covers) WidgetsBinding.instance.addPostFrameCallback((_) => _uncovered());
    _covered = covers;
    if (s.hands && aside != Aside.none) aside = Aside.none;
    if (shape != Shape.desk && aside == Aside.history) aside = Aside.none;
    if (leaving && !s.busy) leaving = false;
    System.immersive(shape == Shape.side);
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (popped, _) {
        // A question that stands on the screen has said no by itself.
        if (!popped && !asks) back();
      },
      child: Focus(
        focusNode: root,
        autofocus: true,
        onKeyEvent: _key,
        onFocusChange: (on) {
          if (!on) letGo();
        },
        child: Listener(
          onPointerDown: (_) {
            // The button for talking must not go in the moment in which a finger comes down on it.
            _hideSoon();
            if (_early) settle();
          },
          child: shape == Shape.upright ? PhoneView(this, s) : WideView(this, s, shape),
        ),
      ),
    );
  }

  void toggleKeyboard() {
    setState(() => keyboard = !keyboard);
    if (!keyboard) return pad.requestFocus();
    // Its field is there only after this frame.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && keyboard) soft.requestFocus();
    });
  }

  /// The phone was turned while he writes. The other page has a field of its own, and a field asks for the keyboard only when it gets the focus.
  void _writesOn() {
    if (!mounted || asks || !(_now?.typing ?? false)) return;
    pen.unfocus();
    WidgetsBinding.instance
      ..addPostFrameCallback((_) {
        if (mounted && !asks && (_now?.typing ?? false)) pen.requestFocus();
      })
      ..scheduleFrame();
  }

  /// The user has closed the keyboard of the phone without our button.
  void _uncovered() {
    if (!mounted) return;
    if (keyboard) {
      toggleKeyboard();
    } else if (typed.text.isEmpty && (ref.read(sessionProvider)?.typing ?? false)) {
      closeTyping();
    }
  }
}
