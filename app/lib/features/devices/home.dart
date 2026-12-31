import 'dart:async';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/bar.dart';
import '../../design/below.dart';
import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/light.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/room.dart';
import '../../design/signs.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../design/waves.dart';
import '../../words/words.dart';
import '../pairing/enter_code.dart';
import '../pairing/show_code.dart';
import '../session/places.dart';
import '../session/session_state.dart';
import '../settings/settings_screen.dart';
import 'dark_screen.dart';
import 'device_screen.dart';
import 'glance.dart';
import 'home_picture.dart';
import 'news.dart';
import 'standing.dart';

/// The first page of a phone: the computer that was used last with its picture, the others under it, and at the lower edge the bar to talk.
///
/// The picture stands where it stands in the session, so it stays while everything else goes. Home lies over the session for that moment.
class Home extends ConsumerStatefulWidget {
  const Home({super.key, this.arrives = false, this.stays});

  /// It comes in the place of a session.
  final bool arrives;

  /// True while home has to be there although the session is open: a finger is still on its bar, or a screen is on its way.
  final ValueNotifier<bool>? stays;

  @override
  ConsumerState<Home> createState() => _HomeState();
}

class _HomeState extends ConsumerState<Home> with TickerProviderStateMixin {
  /// 0 while home is there, 1 when the session has taken its place.
  late final AnimationController _go = AnimationController(vsync: this, duration: Motion.long, value: widget.arrives ? 1 : 0);

  /// What stays longest goes with this one: the bar under a finger, and a screen that has just arrived.
  late final AnimationController _rest = AnimationController(vsync: this, duration: Motion.quick, value: 1);

  /// The words go before anything comes in their place, and come when the other words have gone.
  late final Animation<double> _early = ReverseAnimation(
    CurvedAnimation(
      parent: _go,
      curve: const Interval(0, 0.39, curve: Curves.easeOut),
      reverseCurve: const Interval(0.41, 0.8, curve: Curves.easeIn),
    ),
  );
  late final Animation<double> _late = ReverseAnimation(CurvedAnimation(parent: _go, curve: const Interval(0.61, 1), reverseCurve: const Interval(0.61, 1)));
  late final _words = ProxyAnimation(_early), _picture = ProxyAnimation(_late);

  final _scroll = ScrollController(), _moved = ValueNotifier<double>(0);
  final _tiles = <String, GlobalKey>{};
  late bool _away = _entered(ref.read(sessionProvider));

  /// The finger is on the bar, or has been: the bar stayed with it.
  bool _held = false, _stayed = false;

  /// Another computer grows from its row to the place of the picture.
  ({Rect from, IconData sign})? _flight;

  /// Home as it was when it went. What happens in the session is not for it.
  _Shown? _kept;
  Timer? _minute;

  static bool _entered(SessionState? s) => s != null && !s.glance;

  /// A finger can still be on the bar when the page goes, and its end is told a moment later.
  late final SessionNotifier _session;

  @override
  void initState() {
    super.initState();
    _session = ref.read(sessionProvider.notifier);
    _scroll.addListener(() => _moved.value = max(0, _scroll.offset));
    _go.addStatusListener((status) {
      if (status.isCompleted && _flight != null) _release();
    });
    if (_away) _go.value = 1;
    if (widget.arrives && !_away) _go.reverse();
    // The times on the page grow old.
    _minute = Timer.periodic(const Duration(minutes: 1), (_) {
      if (mounted && !_away) setState(() {});
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final calm = Calm.of(context);
    _go.duration = calm ? Motion.quick : Motion.long;
    _words.parent = calm ? ReverseAnimation(_go) : _early;
  }

  @override
  void dispose() {
    _minute?.cancel();
    _go.dispose();
    _rest.dispose();
    _scroll.dispose();
    _moved.dispose();
    super.dispose();
  }

  void _turn(bool away) {
    setState(() => _away = away);
    if (away) {
      // The picture goes back to where the session has it.
      if (_flight == null && _scroll.hasClients && _scroll.offset > 0) {
        Calm.of(context) ? _scroll.jumpTo(0) : _scroll.animateTo(0, duration: Motion.short, curve: Motion.move);
      }
      _go.forward();
    } else {
      _flight = null;
      _stayed = false;
      _picture.parent = _late;
      _rest.value = 1;
      _go.reverse();
    }
  }

  /// Nothing holds home any more.
  void _release() {
    if (!mounted) return;
    _rest.reverse().whenComplete(() {
      if (mounted && _away) widget.stays?.value = false;
    });
  }

  Future<void> _open(Device d) async {
    final s = ref.read(sessionProvider), w = Words.of(context);
    if (s != null && s.device.id != d.id && s.busy) {
      final yes = await askBelow(context, title: w.stillWorking(s.name), yes: w.disconnect, no: w.stay);
      if (!yes || !mounted) return;
    }
    if (!mounted) return;
    final tile = _tiles[d.id]?.currentContext?.findRenderObject(), page = context.findRenderObject();
    if (tile is RenderBox && page is RenderBox && !Calm.of(context)) {
      final news = ref.read(newsProvider), now = ref.read(nowProvider)();
      _flight = (from: tile.localToGlobal(Offset.zero, ancestor: page) & tile.size, sign: _signOf(d, news, now));
      _picture.parent = _words;
      widget.stays?.value = true;
    }
    HapticFeedback.lightImpact();
    _session.open(d);
  }

  /// The finger is on the bar. It leads into the session and is heard from the first moment. Until it goes the bar stays where it is.
  void _hold(Device d, bool down) {
    if (down) {
      setState(() => _held = _stayed = true);
      widget.stays?.value = true;
      _session
        ..open(d)
        ..talk(down: true);
    } else {
      _session.talk(down: false);
      _lift();
    }
  }

  void _throwAway() {
    _session
      ..stop()
      ..talk(down: false);
    _lift();
  }

  void _lift() {
    if (!mounted || !_held) return;
    setState(() => _held = false);
    _release();
  }

  void _write(Device d) => _session
    ..open(d)
    ..setTyping(true);

  void _again(Device d) => ref.read(sessionProvider) == null ? _session.look(d) : _session.openAgain();

  static IconData _signOf(Device d, News news, DateTime now) => news.answersNot(d.id, now)
      ? Signs.wifiSlash
      : d.os == Os.android
      ? Signs.deviceMobile
      : Signs.desktop;

  @override
  Widget build(BuildContext context) {
    ref.listen(sessionProvider.select(_entered), (_, away) => _turn(away));
    final shown = _away && _kept != null ? _kept! : _kept = _look(context);
    final size = MediaQuery.sizeOf(context), k = Room.of(context).k, safe = MediaQuery.viewPaddingOf(context), low = barLow(safe, k);
    return IgnorePointer(
      ignoring: _away,
      child: ExcludeSemantics(
        excluding: _away,
        child: ExcludeFocus(
          excluding: _away,
          child: Glance(
            pixels: shown.rest.size * MediaQuery.devicePixelRatioOf(context),
            away: _away,
            child: TideHere(
              const Tide(strength: 0),
              child: _Lit(
                shown.standing?.lit ?? false ? shown.rest : null,
                scroll: _moved,
                child: Stack(
                  children: [
                    shown.page,
                    Positioned(
                      left: 12 * k,
                      right: 12 * k,
                      bottom: low,
                      child: AnimatedBuilder(
                        animation: Listenable.merge([_late, _rest]),
                        builder: (context, child) => Opacity(opacity: _stayed ? _rest.value : _late.value, child: child),
                        child: _bar(shown.main, shown.standing, k),
                      ),
                    ),
                    if (_flight case final f?)
                      Positioned.fill(
                        child: _Flight(f.from, pictureAtRest(size, safe, k, 16 / 9), sign: f.sign, go: _go, rest: _rest, k: k),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  _Shown _look(BuildContext context) {
    final app = ref.watch(appProvider), news = ref.watch(newsProvider), now = ref.watch(nowProvider)(), w = Words.of(context);
    final s = ref.watch(sessionProvider.select((s) => _entered(s) ? null : s));
    final devices = [...app.devices]..sort((a, b) => (b.seen ?? DateTime(1970)).compareTo(a.seen ?? DateTime(1970)));
    final last = usedLast(devices);
    // A computer that did not answer when it was tried out does not take the first place from the one that was used.
    final open = s != null && (s.reached || s.device.id == last?.id) ? devices.where((d) => d.id == s.device.id).firstOrNull : null;
    final main = open ?? last ?? devices.firstOrNull, phone = defaultTargetPlatform == TargetPlatform.android || defaultTargetPlatform == TargetPlatform.iOS;

    final size = MediaQuery.sizeOf(context), k = Room.of(context).k, safe = MediaQuery.viewPaddingOf(context), low = barLow(safe, k);
    final machine = open == null ? null : s?.machine, still = ref.watch(stillProvider), old = main != null && still.id == main.id ? still.image.value : null;
    final aspect = machine != null && machine.h > 0
        ? machine.w / machine.h
        : old != null
        ? old.width / old.height
        : 16 / 9;
    final rest = pictureAtRest(size, safe, k, aspect);
    final standing = main == null ? null : Standing.of(w, main, s: open == null ? null : s, app: app, news: news, now: now);

    // From here on the page lies under the header and goes out.
    const under = 16.0;
    final page = Positioned.fill(
      child: Stack(
        children: [
          Positioned.fill(
            top: safe.top + (headHigh - under) * k,
            child: Fades(
              controller: _scroll,
              top: under * k,
              bottom: 32 * k,
              gone: low + 40 * k,
              child: SingleChildScrollView(
                controller: _scroll,
                padding: EdgeInsets.only(top: under * k, bottom: low + 78 * k),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (main == null) _Nobody(rest.size, words: _words, k: k) else _main(main, standing!, open != null, rest.size, news, now),
                    SizedBox(height: 22.75 * k),
                    FadeTransition(
                      opacity: _words,
                      child: Padding(
                        padding: EdgeInsets.symmetric(horizontal: 12 * k),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            if (main != null)
                              Padding(
                                padding: EdgeInsets.only(bottom: 14 * k),
                                child: Group(
                                  k: k,
                                  from: 98,
                                  children: [
                                    for (final d in devices)
                                      if (d.id != main.id) _row(d, news, now, k),
                                    Item(
                                      w.addComputer,
                                      lead: DarkScreen(Signs.plusBold, empty: true, color: Tone.accent, k: k),
                                      from: 14,
                                      high: 84,
                                      k: k,
                                      onTap: () => show<void>(context, const EnterCode()),
                                    ),
                                  ],
                                ),
                              ),
                            if (app.host.possible)
                              Group(
                                k: k,
                                children: [
                                  Item(
                                    w.controlThis(phone: phone),
                                    note: w.controlFrom,
                                    lead: DarkScreen(Signs.power, phone: phone, k: k),
                                    from: 14,
                                    high: 84,
                                    k: k,
                                    toggled: app.host.on,
                                    onTap: () => letControl(context, ref, on: !app.host.on),
                                  ),
                                ],
                              ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
          Positioned(
            top: safe.top,
            left: 0,
            right: 0,
            height: headHigh * k,
            child: FadeTransition(
              opacity: _words,
              child: Padding(
                padding: EdgeInsetsDirectional.only(start: 20 * k, end: 6 * k),
                child: Row(
                  children: [
                    _Name(k: k),
                    const Spacer(),
                    BarSign(Signs.gearSix, label: w.settings, k: k, onTap: () => show<void>(context, const SettingsScreen())),
                  ],
                ),
              ),
            ),
          ),
        ],
      ),
    );
    return (main: main, standing: standing, rest: rest, page: page);
  }

  /// The picture and the words about it are one place to touch, and lead into the session.
  Widget _main(Device d, Standing standing, bool open, Size size, News news, DateTime now) {
    final w = Words.of(context), k = Room.of(context).k, asking = news.asking;
    final list = ref.watch(historyProvider(d.id).select((h) => h.list?.firstOrNull));
    // What runs now stands in the list only when it is over.
    final fresh = asking != null && asking.id == d.id && (list == null || asking.at.isAfter(list.time));
    final (text, at) = fresh ? (asking.text, asking.at) : (list?.asked ?? '', list?.time);
    final asked = text.trim().isEmpty || at == null ? null : (text: text.trim(), ago: w.ago(at, now));
    return Press(
      onTap: () => _open(d),
      onHold: (down) {
        if (down) show<void>(context, DeviceScreen(d.id));
      },
      haptic: false,
      fades: false,
      label: [d.name, standing.text, if (asked != null) '${w.lastRequest}: ${asked.text}, ${asked.ago}'].join('. '),
      align: Alignment.topCenter,
      min: const Size(double.infinity, 0),
      builder: (context, t) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Center(
            child: AnimatedContainer(
              duration: Motion.short,
              curve: Motion.enter,
              width: size.width,
              height: size.height,
              foregroundDecoration: BoxDecoration(
                borderRadius: BorderRadius.circular(corner * k),
                border: t.focus ? Border.all(color: Tone.accent, width: 2.5 * k) : null,
                color: Color(t.down ? 0x2609090B : 0x0009090B),
              ),
              child: FadeTransition(
                opacity: _picture,
                child: HomePicture(id: d.id, open: open, lit: standing.lit, waits: standing.waits, sign: standing.sign, k: k),
              ),
            ),
          ),
          SizedBox(height: 16 * k),
          FadeTransition(
            opacity: _words,
            child: _Info(name: d.name, standing: standing, asked: asked, k: k),
          ),
        ],
      ),
    );
  }

  Widget _row(Device d, News news, DateTime now, double k) {
    final w = Words.of(context), silent = news.answersNot(d.id, now), ago = d.seen == null ? null : w.ago(d.seen!, now);
    return Item(
      d.name,
      key: ValueKey(d.id),
      note: silent
          ? w.notReachable(ago)
          : ago == null
          ? w.neverOpened
          : w.usedAgo(ago),
      value: Words.system(d.os),
      lead: DarkScreen(_signOf(d, news, now), key: _tiles[d.id] ??= GlobalKey(), phone: d.os == Os.android, k: k),
      from: 14,
      high: 84,
      k: k,
      lines: 2,
      color: silent ? const Color(0xFFC4C6CC) : Tone.text,
      onTap: () => _open(d),
      onHold: () => show<void>(context, DeviceScreen(d.id)),
    );
  }

  Widget _bar(Device? d, Standing? standing, double k) {
    final w = Words.of(context);
    if (d == null || standing == null) {
      return TalkBar(
        k: k,
        main: WideKey(w.addComputer, sign: Signs.plusBold, k: k, onTap: () => show<void>(context, const EnterCode())),
      );
    }
    final speaks = standing.reach == Reach.talk;
    return TalkBar(
      k: k,
      side: !speaks
          ? null
          : _held
          ? SideKey(Signs.x, key: const ValueKey('away'), label: w.throwAway, onTap: _throwAway, k: k)
          : SideKey(Signs.keyboard, key: const ValueKey('write'), label: w.type, onTap: () => _write(d), size: 26, k: k),
      main: LayoutBuilder(
        builder: (context, box) {
          final room = box.maxWidth - 58 * k;
          // A long name stands over the bar already.
          String fitting(String long, String short) =>
              widthOf(long, type(17 * k, long, weight: FontWeight.w600), MediaQuery.textScalerOf(context)) <= room ? long : short;
          return switch (standing.reach) {
            Reach.talk => WideKey(
              _held ? w.liftToSend : fitting(w.talkTo(d.name), w.talk),
              sign: mic,
              look: _held ? KeyLook.lit : KeyLook.quiet,
              k: k,
              away: 10 * k,
              onHold: (down) => _hold(d, down),
              onAway: _throwAway,
              onTap: () => _session
                ..open(d)
                ..listen(true),
            ),
            Reach.write => WideKey(fitting(w.writeTo(d.name), w.type), sign: Signs.keyboard, k: k, onTap: () => _write(d)),
            Reach.watch => WideKey(fitting(w.watch(d.name), w.viewOnly), sign: Signs.eye, k: k, onTap: () => _open(d)),
            Reach.again => WideKey(w.tryAgain, sign: Signs.arrowClockwise, k: k, onTap: () => _again(d)),
            Reach.code => WideKey(w.enterCode, sign: Signs.qrCode, k: k, onTap: () => show<void>(context, const EnterCode())),
          };
        },
      ),
    );
  }
}

/// The picture lights the wall from where it stands, also while the page is scrolled.
class _Lit extends ConsumerWidget {
  const _Lit(this.rest, {required this.scroll, required this.child});
  final Rect? rest;
  final ValueListenable<double> scroll;
  final Widget child;
  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final rest = this.rest, hues = ref.watch(liveProvider).hues;
    return ValueListenableBuilder(
      valueListenable: scroll,
      builder: (context, by, child) => LampHere(
        rest == null ? null : Lamp(hues: hues, at: rest.shift(Offset(0, -by))),
        child: child!,
      ),
      child: child,
    );
  }
}

/// Home at one moment.
typedef _Shown = ({Device? main, Standing? standing, Rect rest, Widget page});

/// Lets others control this phone, or ends it. Where nobody is allowed to yet, a code is the next step.
void letControl(BuildContext context, WidgetRef ref, {required bool on}) {
  ref.read(appProvider.notifier).setHost(on: on);
  if (on && ref.read(appProvider).guests.isEmpty) show<void>(context, const ShowCode());
}

/// The star and the name. They never turn around.
class _Name extends ConsumerWidget {
  const _Name({required this.k});
  final double k;
  @override
  Widget build(BuildContext context, WidgetRef ref) => Semantics(
    header: true,
    label: 'Orion',
    excludeSemantics: true,
    child: Directionality(
      textDirection: TextDirection.ltr,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Star(20 * k, beat: ref.watch(liveProvider).beat),
          SizedBox(width: 9 * k),
          Text(
            'Orion',
            style: display(27 * k, height: 32 / 27),
            textScaler: TextScaler.noScaling,
          ),
        ],
      ),
    ),
  );
}

/// The name and how the computer stands, and at the other side what was asked last.
class _Info extends StatelessWidget {
  const _Info({required this.name, required this.standing, required this.asked, required this.k});
  final String name;
  final Standing standing;
  final ({String text, String ago})? asked;
  final double k;

  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsetsDirectional.only(start: 20 * k, end: 12 * k),
    child: ConstrainedBox(
      // As high as with a request, so that the groups under it stay where they are when there is none.
      constraints: BoxConstraints(minHeight: 59 * k),
      child: LayoutBuilder(
        builder: (context, box) {
          final scaler = MediaQuery.textScalerOf(context), asked = this.asked, gap = 12 * k;
          TextStyle title(double size) => type(size, name, weight: FontWeight.w600, height: 32 / 25);
          final state = type(15 * k, standing.text, color: Tone.second, height: 20 / 15), own = type(17 * k, asked?.text ?? '', color: Tone.mine, height: 24 / 17);
          final whole = widthOf(name, title(25 * k), scaler), first = max(whole, widthOf(standing.text, state, scaler) + 15 * k) + 1;
          final ago = type(13 * k, asked?.ago ?? '', color: Tone.third, height: 18 / 13);
          // A short request is narrower than its time.
          final wants = asked == null ? 0.0 : max(widthOf(asked.text, own, scaler) + 30 * k, widthOf(asked.ago, ago, scaler) + 14 * k) + 1;
          final gets = asked == null ? 0.0 : min(wants, max(box.maxWidth * 0.46, box.maxWidth - gap - first)), left = box.maxWidth - (asked == null ? 0 : gap + gets);
          // A name that is too long for its line even in a smaller size gets a second one.
          final twice = widthOf(name, title(20 * k), scaler) > left, size = twice ? 19 * k : sizeFor(name, left, 25 * k, 20 * k, title, scaler);
          return Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              SizedBox(
                width: left,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Transform.translate(
                      offset: Offset(0, -k),
                      child: Named(
                        name,
                        style: title(size).copyWith(height: twice ? 24 / 19 : 32 * k / size),
                        lines: twice ? 2 : 1,
                      ),
                    ),
                    SizedBox(height: 2 * k),
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        SizedBox(
                          height: scaler.scale(15 * k) * 20 / 15,
                          child: Center(
                            child: AnimatedContainer(
                              duration: Motion.short,
                              width: 8 * k,
                              height: 8 * k,
                              decoration: BoxDecoration(shape: BoxShape.circle, color: standing.dot),
                            ),
                          ),
                        ),
                        SizedBox(width: 7 * k),
                        Expanded(
                          child: AnimatedSwitcher(
                            duration: Motion.quick,
                            layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.topStart, children: [...before, ?now]),
                            child: Text(standing.text, key: ValueKey(standing.text), style: state, maxLines: 2, overflow: TextOverflow.ellipsis),
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
              if (asked != null) ...[
                SizedBox(width: gap),
                SizedBox(
                  width: gets,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      Glass(
                        color: Tone.mid,
                        radius: 22 * k,
                        padding: EdgeInsets.symmetric(horizontal: 15 * k, vertical: 6 * k),
                        child: Named(asked.text, style: own, lines: 2),
                      ),
                      Padding(
                        padding: EdgeInsetsDirectional.only(top: 5 * k, end: 14 * k),
                        child: Text(asked.ago, style: ago),
                      ),
                    ],
                  ),
                ),
              ],
            ],
          );
        },
      ),
    ),
  );
}

/// There is no computer yet: the outline of a screen, and what to do.
class _Nobody extends StatelessWidget {
  const _Nobody(this.size, {required this.words, required this.k});
  final Size size;
  final Animation<double> words;
  final double k;
  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return FadeTransition(
      opacity: words,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Center(
            child: Press(
              label: w.addComputer,
              onTap: () => show<void>(context, const EnterCode()),
              builder: (context, t) => EmptyScreen(size: size, lit: t.lit, k: k),
            ),
          ),
          Padding(
            padding: EdgeInsets.fromLTRB(20 * k, 16 * k, 20 * k, 0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  w.noComputer,
                  style: type(25 * k, w.noComputer, weight: FontWeight.w600, height: 32 / 25),
                ),
                SizedBox(height: 4 * k),
                Text(
                  bound(w.noComputerHow),
                  style: type(15 * k, w.noComputerHow, color: Tone.second, height: 21 / 15),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// A small dark screen on its way from its row to the place of the picture. Its light comes on with the first picture of the session, which
/// lies under it.
class _Flight extends StatelessWidget {
  const _Flight(this.from, this.to, {required this.sign, required this.go, required this.rest, required this.k});
  final Rect from, to;
  final IconData sign;
  final Animation<double> go, rest;
  final double k;
  @override
  Widget build(BuildContext context) => FadeTransition(
    opacity: rest,
    child: CustomPaint(painter: _FlightPainter(from, to, sign, go, k)),
  );
}

class _FlightPainter extends CustomPainter {
  _FlightPainter(this.from, this.to, this.sign, this.go, this.k) : super(repaint: go);
  final Rect from, to;
  final IconData sign;
  final Animation<double> go;
  final double k;

  @override
  void paint(Canvas canvas, Size size) {
    final t = Motion.move.transform(go.value), rect = Rect.lerp(from, to, t)!;
    paintDark(canvas, rect, (5 + (corner - 5) * t) * k);
    final seen = 1 - (go.value / 0.45).clamp(0, 1).toDouble();
    if (seen == 0) return;
    final letter = TextPainter(
      text: TextSpan(
        text: String.fromCharCode(sign.codePoint),
        style: TextStyle(
          fontFamily: sign.fontFamily,
          fontSize: 20 * k * rect.width / from.width,
          height: 1,
          color: Tone.second.withValues(alpha: seen),
        ),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    letter.paint(canvas, rect.center - Offset(letter.width / 2, letter.height / 2));
    letter.dispose();
  }

  @override
  bool shouldRepaint(_FlightPainter old) => old.from != from || old.to != to || old.sign != sign || old.k != k;
}
