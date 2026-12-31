import 'dart:async';
import 'dart:ui' show AppExitResponse;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'core/state.dart';
import 'design/light.dart';
import 'design/measure.dart';
import 'design/page.dart';
import 'design/room.dart';
import 'design/star.dart';
import 'design/tokens.dart';
import 'design/waves.dart';
import 'features/devices/devices_screen.dart';
import 'features/pairing/code.dart';
import 'features/pairing/enter_code.dart';
import 'features/session/session_screen.dart';
import 'features/session/session_state.dart';
import 'features/start/first_start.dart';
import 'words/words.dart';

final _navigator = GlobalKey<NavigatorState>(), _shell = GlobalKey<_ShellState>();

/// The program: one dark ground with the waves for all screens, and what stands on it.
class DiveApp extends ConsumerStatefulWidget {
  const DiveApp({super.key, this.code});

  /// From the link that a desktop has started the program with.
  final String? code;
  @override
  ConsumerState<DiveApp> createState() => _DiveAppState();
}

class _DiveAppState extends ConsumerState<DiveApp> with WidgetsBindingObserver {
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  /// The window closes. The other devices still hear a last word, which takes less than a second.
  @override
  Future<AppExitResponse> didRequestAppExit() async {
    ref.read(coreProvider).close();
    return AppExitResponse.exit;
  }

  /// The camera of the phone, or another program, has opened a link of ours. This widget hears it before the navigator, which would take
  /// the link for the name of a page.
  @override
  Future<bool> didPushRouteInformation(RouteInformation information) async {
    final code = Code.inLink(information.uri.toString());
    if (code != null) _shell.currentState?.pair(code);
    return true;
  }

  @override
  Widget build(BuildContext context) {
    final (setting, calm) = ref.watch(appProvider.select((a) => (a.settings.language, a.settings.calm)));
    return MaterialApp(
      title: 'Orion Dive',
      debugShowCheckedModeBanner: false,
      navigatorKey: _navigator,
      color: Tone.ground,
      locale: setting == 'system' ? null : Words.choose(setting, const []).locale,
      supportedLocales: Words.locales,
      localeListResolutionCallback: (system, _) => Words.choose('system', system ?? const []).locale,
      localizationsDelegates: const [GlobalWidgetsLocalizations.delegate, GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate],
      theme: _theme(),
      home: Shell(key: _shell, code: widget.code),
      builder: (context, child) => Speech(
        words: Words.choose(Localizations.localeOf(context).languageCode, const []),
        child: Calm(
          on: calm || MediaQuery.disableAnimationsOf(context),
          child: MediaQuery(
            data: MediaQuery.of(context).copyWith(textScaler: CalmScaler.of(MediaQuery.textScalerOf(context))),
            child: AnnotatedRegion<SystemUiOverlayStyle>(
              value: const SystemUiOverlayStyle(
                statusBarColor: Color(0x00000000),
                systemNavigationBarColor: Color(0x00000000),
                statusBarIconBrightness: Brightness.light,
                systemNavigationBarIconBrightness: Brightness.light,
                systemNavigationBarContrastEnforced: false,
              ),
              // Escape goes back wherever nothing nearer has a use for it.
              child: CallbackShortcuts(
                bindings: {const SingleActivator(LogicalKeyboardKey.escape, includeRepeats: false): () => _navigator.currentState?.maybePop()},
                child: DefaultTextStyle(
                  style: sans(18),
                  child: Stack(fit: StackFit.expand, children: [const _Ground(), const _Water(), ?child]),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  static ThemeData _theme() => ThemeData(
    brightness: Brightness.dark,
    colorScheme: const ColorScheme.dark(primary: Tone.accent, onPrimary: Tone.ground, surface: Color(0xFF14161B), onSurface: Tone.text),
    scaffoldBackgroundColor: Tone.ground,
    // On a desktop Flutter makes everything a little smaller, and with that too small for the touch screen of a handheld.
    visualDensity: VisualDensity.standard,
    canvasColor: const Color(0x00000000),
    splashFactory: NoSplash.splashFactory,
    fontFamily: 'Orion Sans',
    fontFamilyFallback: const ['Plex Arabic'],
    textSelectionTheme: const TextSelectionThemeData(cursorColor: Tone.accent, selectionColor: Color(0x55A8CCD8), selectionHandleColor: Tone.accent),
    pageTransitionsTheme: PageTransitionsTheme(builders: {for (final p in TargetPlatform.values) p: const Through()}),
  );
}

/// The wall behind everything. On a phone the picture of the computer lights it, elsewhere there is only a little light in the corner.
class _Ground extends ConsumerWidget {
  const _Ground();
  static final _off = ValueNotifier<Hues?>(null);

  @override
  Widget build(BuildContext context, WidgetRef ref) => shapeOf(MediaQuery.sizeOf(context)) != Shape.upright
      ? const Glow()
      : ColoredBox(
          color: Tone.ground,
          child: ValueListenableBuilder(
            valueListenable: ref.watch(lampProvider),
            builder: (context, lamp, _) => WallLight(
              hues: lamp?.hues ?? _off,
              lamp: lamp?.at ?? Rect.zero,
              tint: lamp?.tint ?? WallLight.cool,
              strength: lamp?.strength ?? 0,
              corner: lamp == null ? 1 : 0,
            ),
          ),
        );
}

class _Water extends ConsumerWidget {
  const _Water();
  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final live = ref.watch(liveProvider);
    return Waves(levels: live.levels, beat: live.beat, tide: ref.watch(tideProvider), still: Calm.of(context));
  }
}

/// Decides what the program shows: the first start, the devices, or the open one.
class Shell extends ConsumerStatefulWidget {
  const Shell({super.key, this.code});
  final String? code;
  @override
  ConsumerState<Shell> createState() => _ShellState();
}

class _ShellState extends ConsumerState<Shell> {
  /// Null until the core has said what there is.
  bool? _starting;

  /// A code from a link that has to wait until the core is ready, or the first start is over.
  String? _link;
  Timer? _moment;

  /// Home is still needed over the session that it has opened.
  final _stays = ValueNotifier(false);

  @override
  void initState() {
    super.initState();
    ref.listenManual(appProvider.select((a) => a.ready), (_, ready) {
      if (ready && _starting == null) _begin();
    }, fireImmediately: true);
  }

  @override
  void dispose() {
    _moment?.cancel();
    _stays.dispose();
    super.dispose();
  }

  void _begin({bool waited = false}) {
    final app = ref.read(appProvider), first = app.devices.where((d) => d.id == app.settings.startWith).firstOrNull;
    // Whether this device is already controlled is known by the program in the background, which answers a moment later.
    if (app.untouched && app.host.possible && !waited) {
      _moment = Timer(const Duration(milliseconds: 350), () => _begin(waited: true));
      return;
    }
    _link ??= widget.code ?? Code.inLink(WidgetsBinding.instance.platformDispatcher.defaultRouteName);
    setState(() => _starting = app.untouched);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _starting!) return;
      if (_link != null) {
        pair(_link!);
      } else if (first != null) {
        ref.read(sessionProvider.notifier).open(first);
      }
    });
  }

  /// What leaves the computer is said once, also to somebody who begins with the link of a code. Anybody can write a link, so an open device
  /// stays open and its work goes on. Only the hands come back from it, because its screen is covered.
  void pair(String code) {
    if (_starting ?? true) return setState(() => _link = code);
    _link = null;
    ref.read(sessionProvider.notifier).setHands(false);
    _navigator.currentState
      ?..popUntil((r) => r.isFirst)
      ..push(route<void>(EnterCode(code: code)));
  }

  void _started() {
    setState(() => _starting = false);
    if (_link != null) pair(_link!);
  }

  @override
  Widget build(BuildContext context) {
    // What home only looks at is shown by home.
    final open = ref.watch(sessionProvider.select((s) => s == null || s.glance ? null : s.device.id));
    return _Stages(
      stays: _stays,
      name: switch (_starting) {
        null => 'wait',
        true => 'start',
        false => open == null ? _Stages.home : '${_Stages.session} $open',
      },
      page: ({required arrives}) => switch (_starting) {
        null => const _Wait(),
        true => FirstStart(onDone: _started, short: _link != null),
        false => open == null ? DevicesScreen(arrives: arrives, stays: _stays) : const SessionScreen(),
      },
    );
  }
}

/// The pages of the program that take each other's place. One goes out while the next one comes in.
///
/// On a phone home and the session have the picture of the computer in common, and it must not move or blink when one becomes the other. There
/// home lies over the session and lets its parts go one by one, and the session comes in under them.
class _Stages extends StatefulWidget {
  const _Stages({required this.name, required this.page, required this.stays});

  /// Another name is another page.
  final String name;
  final Widget Function({required bool arrives}) page;
  final ValueListenable<bool> stays;

  static const home = 'home', session = 'open';

  @override
  State<_Stages> createState() => _StagesState();
}

class _Stage {
  _Stage(this.name, this.number, this.page, this.c);
  final String name;
  final int number;
  final AnimationController c;
  Widget page;

  /// It shares the picture with the page before or after it.
  bool joined = false;
  Animation<double> seen = kAlwaysCompleteAnimation;
}

class _StagesState extends State<_Stages> with TickerProviderStateMixin {
  /// The last one is the page that is there, the others are on their way out.
  final _stages = <_Stage>[];
  int _count = 0;

  @override
  void initState() {
    super.initState();
    widget.stays.addListener(_clear);
    _stages.add(_make(arrives: false)..c.value = 1);
  }

  @override
  void didUpdateWidget(_Stages old) {
    super.didUpdateWidget(old);
    if (_stages.last.name == widget.name) {
      _stages.last.page = widget.page(arrives: false);
    } else {
      _turn();
    }
  }

  @override
  void dispose() {
    widget.stays.removeListener(_clear);
    for (final s in _stages) {
      s.c.dispose();
    }
    super.dispose();
  }

  _Stage _make({required bool arrives}) {
    final c = AnimationController(vsync: this, duration: Motion.long);
    c.addStatusListener((status) {
      if (status.isDismissed) _clear();
    });
    return _Stage(widget.name, _count++, widget.page(arrives: arrives), c);
  }

  static bool _opens(String name) => name.startsWith(_Stages.session);

  void _turn() {
    final old = _stages.last, upright = shapeOf(MediaQuery.sizeOf(context)) == Shape.upright, calm = Calm.of(context);
    final joined = upright && (old.name == _Stages.home && _opens(widget.name) || _opens(old.name) && widget.name == _Stages.home);
    // Somebody comes back before home has gone.
    final again = joined && widget.name == _Stages.home ? _stages.where((s) => s.name == _Stages.home).firstOrNull : null;
    final next = again ?? _make(arrives: joined);
    _stages
      ..remove(next)
      ..add(next);
    for (final s in [old, next]) {
      s
        ..joined = joined
        ..c.duration = joined && calm ? Motion.quick : Motion.long
        ..seen = !joined
            ? CurvedAnimation(
                parent: s.c,
                curve: const Interval(0.3, 1, curve: Motion.enter),
                reverseCurve: const Interval(0.62, 1),
              )
            : s.name == _Stages.home
            ? kAlwaysCompleteAnimation
            : calm
            ? s.c
            : CurvedAnimation(
                parent: s.c,
                curve: const Interval(0.2, 0.61, curve: Curves.easeOut),
                reverseCurve: const Interval(0.61, 1),
              );
    }
    old.c.reverse();
    next.c.forward();
  }

  /// Takes away what nobody sees any more.
  void _clear() {
    final gone = [
      for (final s in _stages)
        if (s != _stages.last && s.c.isDismissed && !(s.joined && s.name == _Stages.home && widget.stays.value)) s,
    ];
    if (gone.isEmpty) return;
    setState(() => _stages.removeWhere(gone.contains));
    for (final s in gone) {
      s.c.dispose();
    }
  }

  @override
  Widget build(BuildContext context) {
    final now = _stages.last;
    bool over(_Stage s) => s.joined && s.name == _Stages.home;
    return Stack(
      fit: StackFit.expand,
      children: [
        for (final s in [..._stages.where((s) => !over(s)), ..._stages.where(over)])
          FadeTransition(
            key: ValueKey(s.number),
            opacity: s.seen,
            child: IgnorePointer(
              ignoring: s.joined && s != now,
              child: ExcludeSemantics(
                excluding: s.joined && s != now,
                child: Fresh(goes: s != now, child: s.page),
              ),
            ),
          ),
      ],
    );
  }
}

class _Wait extends ConsumerWidget {
  const _Wait();
  @override
  Widget build(BuildContext context, WidgetRef ref) => const TideHere(Tide(strength: 0.75, lift: -46), child: Center(child: Star(40)));
}

/// Shown when the library of the core is not there.
class Broken extends StatelessWidget {
  const Broken({super.key});
  @override
  Widget build(BuildContext context) {
    final words = Words.choose('system', WidgetsBinding.instance.platformDispatcher.locales);
    return Directionality(
      textDirection: words.direction,
      child: ColoredBox(
        color: Tone.ground,
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(32),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Star(40),
                const SizedBox(height: 20),
                Even(words.missingCore, style: sans(21), align: TextAlign.center),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
