import 'dart:async';

import 'package:flutter/semantics.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/command.dart';
import '../../core/core.dart';
import '../../core/event.dart';
import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/bar.dart';
import '../../design/below.dart';
import '../../design/entry.dart';
import '../../design/field.dart';
import '../../design/frame.dart';
import '../../design/glass.dart';
import '../../design/glyphs.dart';
import '../../design/item.dart';
import '../../design/measure.dart';
import '../../design/phone_frame.dart';
import '../../design/press.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../session/session_state.dart';
import '../settings/settings_page.dart';

/// What Orion remembers about one computer. Only the computer itself knows it, so it has to be connected.
class MemoryPage extends ConsumerStatefulWidget {
  const MemoryPage(this.device, {super.key});
  final Device device;

  /// How long a note that was deleted can be brought back.
  static const back = Duration(seconds: 5);
  @override
  ConsumerState<MemoryPage> createState() => _MemoryPageState();
}

class _MemoryPageState extends ConsumerState<MemoryPage> {
  late final Core _core;

  /// Deleted here a moment ago. The computer hears of it when nobody has wanted it back.
  int? _gone;
  Timer? _off;

  /// The computer was told to delete these and has not answered yet.
  final _told = <int>{};

  /// Where there is room for two columns, a note is written beside the others: a new one, or this one is changed.
  bool _writes = false, _sure = false;
  MemoryNote? _changes;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
  }

  @override
  void dispose() {
    _really();
    super.dispose();
  }

  void _really() {
    _off?.cancel();
    final n = _gone;
    if (n == null) return;
    _gone = null;
    _told.add(n);
    _core.send(Remember.delete(n));
  }

  void _delete(MemoryNote note) {
    _really();
    setState(() => _gone = note.n);
    _off = Timer(MemoryPage.back, () => setState(_really));
  }

  void _undo() {
    _off?.cancel();
    setState(() => _gone = null);
  }

  Future<void> _write([MemoryNote? note]) async {
    final gone = await showBelow<bool>(
      context,
      label: note == null ? Words.of(context).writeNote : Words.of(context).changeNote,
      builder: (context, k) => _Editor(widget.device, note: note, k: k, onEnd: ({gone = false}) => Navigator.of(context).pop(gone)),
    );
    if (gone == true && mounted && note != null) _delete(note);
  }

  Future<void> _forget() async {
    final w = Words.of(context);
    final sure = await askBelow(
      context,
      title: w.forgetAllWhat,
      text: w.forgetAllHow(widget.device.name, phone: onAPhone),
      yes: w.slideToForget,
      no: w.keepThem,
      slide: Signs.trash,
    );
    if (!sure || !mounted) return;
    _undo();
    ref.read(memoryProvider.notifier).nothing();
  }

  void _beside({bool writes = false, MemoryNote? note}) => setState(() {
    _writes = writes;
    _changes = note;
    _sure = false;
  });

  /// Two columns: the notes, and beside them what can be done with them. The second one becomes the place to write.
  Widget _wide(Words w, double k, DateTime now, {required bool apart, required bool watches, Memory? m, List<MemoryNote> notes = const [], bool full = false}) {
    final d = widget.device, set = ref.read(memoryProvider.notifier);
    if (apart || watches) {
      return Frame(
        title: w.memory,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Note(watches ? w.memoryWatches(d.name) : w.memoryApart(d.name), size: 20, top: 8, bottom: 14),
            if (!watches)
              Word(
                w.openIt(d.name),
                size: 22 * k,
                color: Tone.accent,
                autofocus: true,
                align: AlignmentDirectional.centerStart,
                onTap: () {
                  ref.read(sessionProvider.notifier).open(d);
                  Navigator.of(context).popUntil((r) => r.isFirst);
                },
              ),
          ],
        ),
      );
    }
    if (m == null) return Frame(title: w.memory, child: const SizedBox());
    // The note that is being changed may have gone meanwhile.
    final changes = _changes == null ? null : notes.where((n) => n.n == _changes!.n).firstOrNull, writes = _writes && m.on && (_changes == null || changes != null);
    final list = ListView(
      padding: EdgeInsets.only(bottom: 40 * k),
      children: [
        Label(d.name, top: 6),
        if (notes.isEmpty) Note(w.noNotes, size: 20, top: 6),
        for (final (i, n) in notes.indexed)
          _Line(
            n,
            key: ValueKey(n.n),
            now: now,
            faint: !m.on,
            chosen: writes && changes?.n == n.n,
            last: i == notes.length - 1,
            onTap: m.on ? () => _beside(writes: true, note: n) : null,
            onGone: () => _delete(n),
          ),
      ],
    );
    final does = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Entry(
          w.remembers,
          note: m.on ? w.requestsSince(m.requests, m.since == 0 ? null : DateTime.fromMillisecondsSinceEpoch(m.since), now) : w.remembersOff,
          value: m.on ? w.on : w.off,
          toggled: m.on,
          size: 22 * k,
          onTap: () => set.turn(on: !m.on),
        ),
        SizedBox(height: 8 * k),
        AnimatedSwitcher(
          duration: Motion.quick,
          layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.centerStart, children: [...before, ?now]),
          child: _gone != null
              ? Semantics(
                  key: const ValueKey('back'),
                  liveRegion: true,
                  child: Row(
                    children: [
                      Flexible(
                        child: Text(
                          w.noteGone,
                          style: sans(19 * k, color: Tone.second),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                      SizedBox(width: 24 * k),
                      Word(w.undo, size: 21 * k, color: Tone.accent, onTap: _undo),
                    ],
                  ),
                )
              : full
              ? Note(w.notesFull, key: const ValueKey('full'), size: 17)
              : m.on
              ? Align(
                  key: const ValueKey('write'),
                  alignment: AlignmentDirectional.centerStart,
                  child: Word(w.writeNote, glyph: Glyph.plus, size: 21 * k, color: Tone.accent, onTap: () => _beside(writes: true)),
                )
              : const SizedBox(key: ValueKey('off'), width: double.infinity),
        ),
        SizedBox(height: 14 * k),
        AnimatedSwitcher(
          duration: Motion.quick,
          layoutBuilder: (now, before) => Stack(alignment: AlignmentDirectional.topStart, children: [...before, ?now]),
          child: _sure
              ? Column(
                  key: const ValueKey(true),
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Wrap(
                      spacing: 32 * k,
                      children: [
                        // Under the finger that has just asked for it, so that a second touch changes nothing.
                        Word(w.cancel, size: 21 * k, autofocus: true, align: AlignmentDirectional.centerStart, onTap: () => setState(() => _sure = false)),
                        Word(
                          w.forgetAll,
                          size: 21 * k,
                          color: Tone.accent,
                          onTap: () {
                            _off?.cancel();
                            setState(() {
                              _gone = null;
                              _sure = false;
                            });
                            set.nothing();
                          },
                        ),
                      ],
                    ),
                    Note(w.forgetAllHow(d.name, phone: onAPhone), size: 17, top: 8),
                  ],
                )
              : Align(
                  key: const ValueKey(false),
                  alignment: AlignmentDirectional.centerStart,
                  child: Word(
                    w.forgetAll,
                    size: 21 * k,
                    color: Tone.second,
                    lined: false,
                    align: AlignmentDirectional.centerStart,
                    onTap: () => setState(() => _sure = true),
                  ),
                ),
        ),
        Note(w.onlyHints, size: 16, top: 12),
      ],
    );
    return Frame(
      title: w.memory,
      scroll: false,
      child: Columns(
        share: 0.58,
        first: list,
        second: AnimatedSwitcher(
          duration: Motion.short,
          switchInCurve: const Interval(0.3, 1, curve: Motion.enter),
          switchOutCurve: const Interval(0.7, 1),
          layoutBuilder: (now, before) => Stack(alignment: Alignment.topCenter, children: [...before, ?now]),
          child: SingleChildScrollView(
            key: ValueKey(writes ? changes?.n ?? 0 : null),
            padding: EdgeInsets.only(bottom: 40 * k),
            child: !writes
                ? does
                : _Editor(
                    d,
                    note: changes,
                    k: k,
                    beside: true,
                    onEnd: ({gone = false}) {
                      final note = changes;
                      _beside();
                      if (gone && note != null) _delete(note);
                    },
                  ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), room = Room.of(context), k = room.k, d = widget.device, now = ref.watch(nowProvider)();
    final (there, watches) = ref.watch(sessionProvider.select((s) => s != null && s.device.id == d.id && s.connected && s.reached ? (true, s.watches) : (false, false)));
    if (!there || watches) {
      _told.clear();
      if (room.wide) return _wide(w, k, now, apart: !there, watches: watches);
      return PhoneFrame(
        title: w.memory,
        note: d.name,
        foot: watches
            ? null
            : TalkBar(
                k: k,
                main: WideKey(
                  w.openIt(d.name),
                  k: k,
                  onTap: () {
                    ref.read(sessionProvider.notifier).open(d);
                    Navigator.of(context).popUntil((r) => r.isFirst);
                  },
                ),
              ),
        child: _Told(watches ? w.memoryWatches(d.name) : w.memoryApart(d.name), k: k),
      );
    }
    ref.listen(memoryProvider, (_, m) => _told.removeWhere((n) => m == null || m.notes.every((x) => x.n != n)));
    final told = ref.watch(memoryProvider), m = told?.id == d.id ? told : null, set = ref.read(memoryProvider.notifier);
    final notes = [
      for (final n in m?.notes ?? const <MemoryNote>[])
        if (n.n != _gone && !_told.contains(n.n)) n,
    ]..sort((a, b) => b.at != a.at ? b.at.compareTo(a.at) : b.n.compareTo(a.n));
    final full = (m?.notes.length ?? 0) >= Memory.most && notes.length >= Memory.most;
    if (room.wide) return _wide(w, k, now, apart: false, watches: false, m: m, notes: notes, full: full);
    Widget box(Widget child, {double top = 14}) => SliverToBoxAdapter(
      child: Padding(
        padding: EdgeInsets.only(top: top * k),
        child: child,
      ),
    );
    return PhoneFrame(
      title: w.memory,
      note: d.name,
      foot: m == null || (!m.on || full) && _gone == null
          ? null
          : AnimatedSwitcher(
              duration: Motion.quick,
              child: _gone != null
                  ? _Back(onTap: _undo, k: k)
                  : TalkBar(
                      key: const ValueKey('write'),
                      k: k,
                      main: WideKey(w.writeNote, sign: Signs.notePencil, k: k, onTap: _write),
                    ),
            ),
      slivers: m == null
          ? const []
          : [
              box(
                top: 0,
                Group(
                  k: k,
                  children: [
                    Item(
                      w.remembers,
                      note: m.on ? w.requestsSince(m.requests, m.since == 0 ? null : DateTime.fromMillisecondsSinceEpoch(m.since), now) : w.remembersOff,
                      toggled: m.on,
                      high: 70,
                      k: k,
                      onTap: () => set.turn(on: !m.on),
                    ),
                  ],
                ),
              ),
              if (notes.isEmpty)
                box(top: 20, _Told(w.noNotes, k: k))
              else ...[
                box(const SizedBox()),
                LongGroup(
                  k: k,
                  from: 16,
                  count: notes.length,
                  row: (context, i) => _Note(notes[i], now: now, k: k, faint: !m.on, onTap: () => _write(notes[i]), onGone: () => _delete(notes[i])),
                ),
                if (full) box(top: 0, Footnote(w.notesFull, k: k)),
              ],
              box(
                top: notes.isEmpty ? 24 : 14,
                Group(
                  k: k,
                  children: [Item(w.forgetAll, sign: Signs.trash, signSize: 25, signColor: Tone.warm, color: Tone.warm, high: 62, k: k, onTap: _forget)],
                ),
              ),
              box(top: 0, Footnote(w.onlyHints, k: k)),
            ],
    );
  }
}

/// Plain words where a list would be.
class _Told extends StatelessWidget {
  const _Told(this.text, {required this.k});
  final String text;
  final double k;
  @override
  Widget build(BuildContext context) => Padding(
    padding: EdgeInsets.symmetric(horizontal: 8 * k),
    child: Text(
      bound(text),
      style: type(17 * k, text, color: Tone.second, height: 24 / 17),
    ),
  );
}

/// One note, with its day and who wrote it. Pushed to the side it goes.
class _Note extends StatelessWidget {
  const _Note(this.note, {required this.now, required this.k, required this.faint, required this.onTap, required this.onGone});
  final MemoryNote note;
  final DateTime now;
  final double k;

  /// The memory is off, so nothing of it is used.
  final bool faint;
  final VoidCallback onTap, onGone;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), from = w.noteFrom(note.time, now, orion: note.by == Writer.orion);
    return Dismissible(
      key: ValueKey(note.n),
      direction: DismissDirection.endToStart,
      dismissThresholds: const {DismissDirection.endToStart: 0.35},
      movementDuration: Motion.quick,
      resizeDuration: Calm.of(context) ? null : Motion.quick,
      onDismissed: (_) => onGone(),
      background: ColoredBox(
        color: const Color(0xFF33231F),
        child: Align(
          alignment: AlignmentDirectional.centerEnd,
          child: Padding(
            padding: EdgeInsets.symmetric(horizontal: 22 * k),
            child: Icon(Signs.trash, size: 25 * k, color: Tone.warm),
          ),
        ),
      ),
      // One thing for a screen reader: the note, its day, and that it can be changed or deleted.
      child: MergeSemantics(
        child: Semantics(
          customSemanticsActions: {CustomSemanticsAction(label: w.delete): onGone},
          child: Press(
            onTap: onTap,
            keeps: true,
            fades: false,
            label: w.both(note.text, from),
            min: Size(double.infinity, 70 * k),
            align: AlignmentDirectional.centerStart,
            builder: (context, t) => AnimatedContainer(
              duration: t.down ? Duration.zero : Motion.short,
              constraints: BoxConstraints(minHeight: 70 * k),
              width: double.infinity,
              color: t.down || t.hover ? Tone.low : const Color(0x00BED8E8),
              foregroundDecoration: t.focus
                  ? BoxDecoration(
                      border: Border.all(color: Tone.accent, width: 2),
                      borderRadius: BorderRadius.circular(20 * k),
                    )
                  : null,
              padding: EdgeInsets.symmetric(horizontal: 16 * k, vertical: 12 * k),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisAlignment: MainAxisAlignment.center,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Named(
                    note.text,
                    style: type(17 * k, note.text, color: faint ? Tone.second : Tone.text, height: 23 / 17),
                    lines: 5,
                  ),
                  Padding(
                    padding: EdgeInsets.only(top: 3 * k),
                    child: Text(
                      from,
                      style: type(13 * k, from, color: Tone.third, height: 18 / 13),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// One note in the column of a wide page. The key "Delete" takes it away.
class _Line extends StatelessWidget {
  const _Line(this.note, {super.key, required this.now, required this.faint, required this.chosen, required this.last, required this.onTap, required this.onGone});
  final MemoryNote note;
  final DateTime now;
  final bool faint, chosen, last;
  final VoidCallback? onTap;
  final VoidCallback onGone;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, from = w.noteFrom(note.time, now, orion: note.by == Writer.orion);
    return CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.delete): onGone, const SingleActivator(LogicalKeyboardKey.backspace): onGone},
      child: MergeSemantics(
        child: Semantics(
          customSemanticsActions: {CustomSemanticsAction(label: w.delete): onGone},
          child: Press(
            onTap: onTap,
            keeps: true,
            selected: chosen,
            label: w.both(note.text, from),
            min: Size(double.infinity, 52 * k),
            align: AlignmentDirectional.centerStart,
            builder: (context, t) => Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                SizedBox(height: 10 * k),
                Named(note.text, style: sans(19 * k, color: t.lit || chosen ? Tone.accent : (faint ? Tone.second : Tone.text), height: 1.4), lines: 5),
                Padding(
                  padding: EdgeInsets.only(top: 2 * k, bottom: 11 * k),
                  child: Text(from, style: sans(15 * k, color: Tone.off)),
                ),
                if (!last) Hairline(lit: t.focus),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// The way back after a note was deleted, for a few seconds in the place of the key.
class _Back extends StatelessWidget {
  const _Back({required this.onTap, required this.k});
  final VoidCallback onTap;
  final double k;
  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return Glass(
      color: Tone.bar,
      radius: 32 * k,
      child: Container(
        constraints: BoxConstraints(minHeight: 64 * k),
        padding: EdgeInsetsDirectional.only(start: 22 * k, end: 12 * k),
        child: Row(
          children: [
            Expanded(
              child: Semantics(
                liveRegion: true,
                child: Text(w.noteGone, style: type(17 * k, w.noteGone, height: 22 / 17)),
              ),
            ),
            SmallKey(w.undo, onTap: onTap, k: k, size: 17),
          ],
        ),
      ),
    );
  }
}

/// Where a note is written or changed. It stays until the computer has taken it, or has said why not.
class _Editor extends ConsumerStatefulWidget {
  const _Editor(this.device, {required this.note, required this.k, required this.onEnd, this.beside = false});
  final Device device;
  final MemoryNote? note;
  final double k;

  /// The note is written, nothing was changed, or it is `gone`.
  final void Function({bool gone}) onEnd;

  /// It stands in a column beside the notes, not on a sheet.
  final bool beside;
  @override
  ConsumerState<_Editor> createState() => _EditorState();
}

class _EditorState extends ConsumerState<_Editor> {
  late final _text = TextEditingController(text: widget.note?.text);
  String _why = '';
  bool _waits = false;
  StreamSubscription<CoreEvent>? _answer;
  Timer? _silence;

  @override
  void dispose() {
    _answer?.cancel();
    _silence?.cancel();
    _text.dispose();
    super.dispose();
  }

  String get _now => _text.text.replaceAll(RegExp(r'\s+'), ' ').trim();

  void _save() {
    final w = Words.of(context), text = _now, note = widget.note, before = ref.read(memoryProvider)?.notes.length ?? 0;
    if (_waits || text.isEmpty) return;
    if (text == note?.text) return widget.onEnd();
    setState(() {
      _waits = true;
      _why = '';
    });
    _answer = ref.read(coreProvider).events.listen((e) {
      if (e is! MemoryTold) return;
      final m = e.memory;
      if (m.refused != null) return _done(w.noteRefused(m.refused!));
      if (m.notes.length > before || m.notes.any((n) => n.text == text)) _done('');
    });
    _silence = Timer(const Duration(seconds: 6), () => _done(w.noteUnheard(widget.device.name)));
    ref.read(memoryProvider.notifier).write(text, n: note?.n);
  }

  /// `why` is empty when the computer has taken the note.
  void _done(String why) {
    _answer?.cancel();
    _silence?.cancel();
    if (!mounted) return;
    if (why.isEmpty) return widget.onEnd();
    setState(() {
      _waits = false;
      _why = why;
    });
  }

  Widget _column(Words w, double k, String title, int letters) => CallbackShortcuts(
    bindings: {const SingleActivator(LogicalKeyboardKey.escape): widget.onEnd},
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Label(title, top: 6),
        Field(
          controller: _text,
          hint: w.noteHint,
          label: title,
          size: 20 * k,
          lines: 7,
          most: Memory.longest,
          onChanged: (_) => setState(() => _why = ''),
          onDone: (_) => _save(),
        ),
        AnimatedSize(
          duration: Calm.of(context) ? Duration.zero : Motion.quick,
          alignment: Alignment.topCenter,
          child: _why.isEmpty && letters < 240
              ? const SizedBox(width: double.infinity)
              : Semantics(
                  liveRegion: _why.isNotEmpty,
                  child: Note(_why.isEmpty ? w.lettersOf(letters, Memory.longest) : _why, color: _why.isEmpty ? Tone.second : Tone.accent, size: 17, top: 8),
                ),
        ),
        SizedBox(height: 12 * k),
        Wrap(
          spacing: 28 * k,
          runSpacing: 4 * k,
          children: [
            Word(w.save, size: 21 * k, color: Tone.accent, align: AlignmentDirectional.centerStart, onTap: _now.isEmpty || _waits ? null : _save),
            Word(w.cancel, size: 21 * k, color: Tone.second, lined: false, onTap: widget.onEnd),
            if (widget.note != null) Word(w.delete, size: 21 * k, color: Tone.second, lined: false, onTap: () => widget.onEnd(gone: true)),
          ],
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = widget.k, note = widget.note, title = note == null ? w.writeNote : w.changeNote, letters = _text.text.length;
    if (widget.beside) return _column(w, k, title, letters);
    return Padding(
      padding: EdgeInsets.fromLTRB(12 * k, 8 * k, 12 * k, 4 * k),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: EdgeInsets.symmetric(horizontal: 8 * k),
            child: Row(
              children: [
                Expanded(
                  child: Semantics(
                    header: true,
                    child: Text(
                      title,
                      style: type(22 * k, title, weight: FontWeight.w600, height: 28 / 22),
                    ),
                  ),
                ),
                if (note != null) SmallKey(w.delete, color: Tone.warm, k: k, align: AlignmentDirectional.centerEnd, onTap: () => widget.onEnd(gone: true)),
              ],
            ),
          ),
          SizedBox(height: 10 * k),
          WriteBox(controller: _text, hint: w.noteHint, lines: 6, most: Memory.longest, k: k, onChanged: (_) => setState(() => _why = '')),
          AnimatedSize(
            duration: Calm.of(context) ? Duration.zero : Motion.quick,
            alignment: Alignment.topCenter,
            child: _why.isEmpty && letters < 240
                ? const SizedBox(width: double.infinity)
                : Semantics(
                    liveRegion: _why.isNotEmpty,
                    child: Footnote(_why.isEmpty ? w.lettersOf(letters, Memory.longest) : _why, color: _why.isEmpty ? Tone.second : Tone.warm, k: k),
                  ),
          ),
          SizedBox(height: 14 * k),
          WideKey(w.save, k: k, high: 62, look: KeyLook.quiet, onTap: _now.isEmpty || _waits ? null : _save),
        ],
      ),
    );
  }
}
