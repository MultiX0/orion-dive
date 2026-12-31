import 'dart:math';

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../../core/live.dart';
import '../../design/measure.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import 'session_state.dart';

/// A size of the letters, and how many lines of it may stand on the screen.
typedef Fit = ({double size, int lines});

/// What the line shows, already in words.
@immutable
class LineText {
  const LineText({required this.key, required this.who, required this.text, this.settled = 0, this.ended = true, this.id = -1, this.command = 0});
  final int key;
  final Speaker who;
  final String text;

  /// How much of it is certain, in UTF-16 units.
  final int settled;
  final bool ended;
  final int id;

  /// The first part is a command of this length, the rest its result.
  final int command;

  @override
  bool operator ==(Object other) =>
      other is LineText && other.key == key && other.who == who && other.text == text && other.settled == settled && other.ended == ended && other.command == command;
  @override
  int get hashCode => Object.hash(key, who, text, settled, ended, command);
}

/// How far a line has been shown. A line that comes back, after the menu or a question, stands there at once as it was.
class LineMemory {
  int _key = -99;
  double _reached = 0;
}

/// The one line of speech. Words rise as they are said and glide aside when others join them. An answer that is longer than the
/// place for it goes by in pages, at the pace of the voice, or at a reading pace when there is none.
///
/// It paints itself, word by word, and rebuilds nothing while it moves.
class SpokenLine extends StatefulWidget {
  const SpokenLine({super.key, required this.line, required this.fits, required this.spoken, required this.speaks, this.over = false, this.align = 0, this.memory});
  final LineText? line;
  final LineMemory? memory;

  /// From the largest to the smallest.
  final List<Fit> fits;
  final ValueNotifier<Voice> spoken;

  /// A voice will read the answers.
  final bool speaks;

  /// The user has begun to speak, and his first words are not here yet. What stands here steps back.
  final bool over;

  /// -1 puts the text at the top of the place, 0 in the middle, 1 at the bottom.
  final double align;

  @override
  State<SpokenLine> createState() => SpokenLineState();
}

class SpokenLineState extends State<SpokenLine> with SingleTickerProviderStateMixin {
  late final Ticker _ticker;
  late final _scene = _Scene(widget.memory ?? LineMemory());
  Duration _started = Duration.zero;
  Size _size = Size.zero;

  @override
  void initState() {
    super.initState();
    _ticker = createTicker(_tick);
    widget.spoken.addListener(_heardVoice);
  }

  @override
  void didUpdateWidget(SpokenLine oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.spoken != widget.spoken) {
      oldWidget.spoken.removeListener(_heardVoice);
      widget.spoken.addListener(_heardVoice);
    }
    if (oldWidget.line != widget.line || oldWidget.align != widget.align || oldWidget.speaks != widget.speaks || oldWidget.over != widget.over || !_same(oldWidget.fits, widget.fits)) _apply();
  }

  /// The words that are to be seen, where they are going to stand, and where they are now.
  @visibleForTesting
  List<(String, Rect)> get places => _scene.places((w) => w.at);
  @visibleForTesting
  List<(String, Rect)> get placesNow => _scene.places((w) => w.now);

  @visibleForTesting
  double get light => _scene.light;

  static bool _same(List<Fit> a, List<Fit> b) => a.length == b.length && [for (var i = 0; i < a.length; i++) a[i] == b[i]].every((x) => x);

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_size != Size.zero) _apply();
  }

  void _heardVoice() {
    final v = widget.spoken.value;
    if (widget.line?.id == v.id && widget.line?.who == Speaker.orion) {
      _scene.voice(v.chars, end: v.end);
      _wake();
    }
  }

  void _apply() {
    final v = widget.spoken.value, id = widget.line?.id ?? -1;
    _scene.show(
      widget.line,
      _size,
      widget.fits,
      MediaQuery.textScalerOf(context),
      Directionality.of(context),
      calm: Calm.of(context),
      // The numbers of the answers grow, so the voice is through with all the ones before.
      speaks: widget.speaks && v.id <= id && !(v.id == id && v.end),
      over: widget.over,
      align: widget.align,
      chars: v.id == id ? v.chars : 0,
    );
    _wake();
  }

  void _wake() {
    if (_ticker.isActive) return;
    _started = _scene.now;
    _ticker.start();
  }

  void _tick(Duration t) {
    if (!_scene.advance(_started + t)) _ticker.stop();
  }

  @override
  void dispose() {
    widget.spoken.removeListener(_heardVoice);
    _ticker.dispose();
    _scene.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      if (box.biggest != _size) {
        _size = box.biggest;
        _apply();
      }
      return Semantics(
        liveRegion: true,
        label: widget.line?.text,
        textDirection: directionOf(widget.line?.text ?? '') ?? Directionality.of(context),
        child: RepaintBoundary(
          child: CustomPaint(size: Size.infinite, painter: _LinePainter(_scene)),
        ),
      );
    },
  );
}

const double _never = double.infinity;

typedef _Run = ({int start, int end, TextBox box});

/// The parts of a word that run in one direction without a break. A path with an Arabic name in it has several, and between two of them can
/// stand those of its neighbour.
List<_Run> _runs(TextPainter p, int start, int end) {
  // The signs that keep a name together have no width, and their places are those of the whole name.
  Iterable<TextBox> boxes(int from, int to) => p.getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: to)).where((b) => b.right - b.left > 0.01);
  final all = boxes(start, end).toList();
  if (all.length < 2) return [for (final b in all) (start: start, end: end, box: b)];
  final runs = <_Run>[];
  for (var i = start; i < end; i++) {
    for (final b in boxes(i, i + 1)) {
      final last = runs.lastOrNull;
      if (last != null && last.box.direction == b.direction && b.left < last.box.right + 1 && b.right > last.box.left - 1) {
        final both = last.box.toRect().expandToInclude(b.toRect());
        runs.last = (start: last.start, end: end, box: TextBox.fromLTRBD(both.left, both.top, both.right, both.bottom, b.direction));
      } else {
        if (last != null) runs.last = (start: last.start, end: i, box: last.box);
        runs.add((start: runs.isEmpty ? start : i, end: end, box: b));
      }
    }
  }
  return runs;
}

/// One word, or a part of it, with its own place, light and time.
class _Word {
  _Word(this.text, this.start, this.end, this.style, this.direction, {required this.goesOn});
  final String text;
  int start, end;
  final TextStyle style;
  final TextDirection direction;

  /// The part before it belongs to the same word.
  final bool goesOn;

  Offset at = Offset.zero, now = Offset.zero, speed = Offset.zero;
  int line = 0;

  /// Where it ends in the paragraph. Only used while the line is laid out.
  double right = 0;

  /// When it begins to appear, in seconds. `_never` while it has not been said.
  double born = _never;
  double? died;
  bool rises = true;

  /// 1, or less while it may still change.
  double light = 1, lightNow = 1;
  final _painters = <(int, int), (TextPainter, double)>{};

  double seen(double t) => born == _never ? 0 : Motion.enter.transform(((t - born) / 0.26).clamp(0, 1));
  double gone(double t) => died == null ? 0 : ((t - died!) / 0.12).clamp(0, 1);

  /// The light changes in 16 steps, so that a word is laid out a few times and not on every frame. A word that is less certain is
  /// darker and not transparent: joined Arabic letters overlap, and that would show.
  void paint(Canvas canvas, Offset move, double alpha, double light) {
    final step = (alpha * 16).round(), glow = (lightNow * light * 16).round();
    if (step == 0 || glow == 0) return;
    final (painter, baseline) = _painters[(step, glow)] ??= () {
      final a = step / 16;
      final p = TextPainter(
        text: TextSpan(
          text: text,
          style: style.copyWith(
            color: Color.lerp(Tone.ground, style.color, glow / 16)!.withValues(alpha: a),
            shadows: [Shadow(offset: const Offset(0, 1), blurRadius: 9, color: Color.fromRGBO(0, 0, 0, 0.8 * a))],
          ),
        ),
        textDirection: direction,
      )..layout();
      return (p, p.computeDistanceToActualBaseline(TextBaseline.alphabetic));
    }();
    painter.paint(canvas, now + move - Offset(0, baseline));
  }

  double get width {
    final p = TextPainter(
      text: TextSpan(text: text, style: style),
      textDirection: direction,
    )..layout();
    final w = p.width;
    p.dispose();
    return w;
  }

  void dispose() {
    for (final (p, _) in _painters.values) {
      p.dispose();
    }
    _painters.clear();
  }
}

/// A text with the places of its words.
class _Block {
  _Block(this.key, this.who);
  final int key;
  final Speaker who;
  List<_Word> words = [];
  final List<_Word> ghosts = [];

  /// The star stands in front of what Orion says.
  Offset? star, starNow;
  Offset starSpeed = Offset.zero;
  double starSize = 0, starBorn = _never;
  double? leaves;
  int start = 0, end = 0;
  double opened = 0, light = 1;

  double left(double t) => leaves == null ? 0 : Motion.move.transform(((t - leaves!) / 0.18).clamp(0, 1));

  void dispose() {
    for (final w in [...words, ...ghosts]) {
      w.dispose();
    }
  }
}

class _Scene extends ChangeNotifier {
  _Scene(this._memory);
  final LineMemory _memory;
  final List<_Block> _blocks = [];
  _Block? _open;
  LineText? _line;
  Duration now = Duration.zero;
  double get _t => now.inMicroseconds / 1e6;

  Size _size = Size.zero;
  List<Fit> _fits = const [];
  TextScaler _scaler = TextScaler.noScaling;
  TextDirection _reading = TextDirection.ltr;
  bool _calm = false, _over = false;
  double _align = 0;

  double get light => _open?.light ?? 1;

  // An answer
  List<(int, int)> _pages = const [];
  int _page = 0, _sentences = -1;

  /// How far the answer has been revealed, in UTF-16 units.
  double _reached = 0;
  double _lastVoice = 0;
  bool _silent = false;

  /// Nothing has been shown yet, so what comes first is not new to anybody and comes as a whole.
  bool _first = true;

  void show(
    LineText? line,
    Size size,
    List<Fit> fits,
    TextScaler scaler,
    TextDirection reading, {
    required bool calm,
    required bool speaks,
    required bool over,
    required double align,
    required int chars,
  }) {
    final moved = size != _size || scaler != _scaler || align != _align || !SpokenLineState._same(fits, _fits);
    _size = size;
    _fits = fits;
    _scaler = scaler;
    _reading = reading;
    _calm = calm;
    _over = over;
    _align = align;
    if (size.isEmpty) return;
    final old = _line, same = line != null && old != null && old.key == line.key;
    _line = line;
    if (line == null) {
      _leave();
    } else if (line.who == Speaker.orion) {
      if (!same) {
        _leave();
        _page = 0;
        _sentences = -1;
        _silent = !speaks;
        _lastVoice = _t;
        _pages = const [];
        _reached = max(unitsOf(line.text, chars).toDouble(), _first && _memory._key == line.key ? _memory._reached : 0);
      }
      _paginate(line, force: moved);
      if (moved && same && _open != null) _lay(_open!, line.text, _pages.isEmpty ? (0, 0) : _pages[_page], jump: true);
      _reveal();
    } else {
      if (!same) _leave();
      final block = _open ??= _add(_Block(line.key, line.who));
      _lay(block, line.text, (0, line.text.length), jump: moved && same);
    }
    _first = false;
    if (line != null) _memory._key = line.key;
    _memory._reached = _reached;
    notifyListeners();
  }

  TextDirection _directionFor(LineText l) => l.command > 0 ? TextDirection.ltr : directionOf(l.text) ?? _reading;

  _Block _add(_Block b) {
    _blocks.add(b..opened = _t);
    return b;
  }

  void _leave() {
    _open?.leaves ??= _t;
    _open = null;
  }

  void voice(int chars, {required bool end}) {
    final l = _line;
    if (l == null) return;
    final to = unitsOf(l.text, chars).toDouble();
    if (to > _reached || !_silent) _lastVoice = _t;
    // What a voice leaves unsaid can still be read.
    if (to > 0 || end) _silent = end;
    _reached = max(_reached, to);
    _reveal();
    notifyListeners();
  }

  // Layout

  TextStyle _style(LineText l, double size, int offset) => switch (l.who) {
    Speaker.user => sans(size, weight: FontWeight.w600, color: Tone.accent, height: 1.36),
    Speaker.orion => sans(size, weight: FontWeight.w600, height: 1.36),
    Speaker.notice => sans(size, weight: FontWeight.w600, height: 1.36),
    Speaker.deed when l.command > 0 => mono(size * 0.86, color: offset < l.command ? Tone.second : Tone.text, height: 1.5),
    Speaker.deed || Speaker.hint => sans(size * (l.who == Speaker.hint ? 0.8 : 1), color: Tone.second, height: 1.36),
  };

  TextPainter _paragraph(LineText l, String text, double size, double width) =>
      TextPainter(
          text: TextSpan(
            children: [
              if (l.who == Speaker.orion)
                WidgetSpan(
                  alignment: PlaceholderAlignment.middle,
                  child: SizedBox(width: size * 0.95, height: size * 0.62),
                ),
              TextSpan(text: text, style: _style(l, size, 0)),
            ],
          ),
          textAlign: TextAlign.center,
          textDirection: _directionFor(l),
        )
        ..setPlaceholderDimensions([if (l.who == Speaker.orion) PlaceholderDimensions(size: Size(size * 0.95, size * 0.62), alignment: PlaceholderAlignment.middle)])
        ..layout(minWidth: width, maxWidth: width);

  int _linesOf(LineText l, String text, double size) {
    final p = _paragraph(l, text, size, _size.width);
    final n = p.computeLineMetrics().length;
    p.dispose();
    return n;
  }

  /// The largest letters with which the text keeps to its lines, or the smallest there are. A command and its result stay in one line each.
  (Fit, bool) _choose(LineText l, String text) {
    final own = l.command > 0 ? '\n'.allMatches(text).length + 1 : 99;
    for (final f in _fits) {
      if (_linesOf(l, text, _scaler.scale(f.size)) <= min(own, f.lines)) return (f, true);
    }
    return (_fits.last, false);
  }

  static final _sentenceEnd = RegExp(r'''[.!?؟…]+["'»”)\]]*(?=\s|$)|\n+''');

  /// Cuts an answer into pages: whole sentences, as many as fit in the largest letters, and parts of a sentence only when it is too long.
  void _paginate(LineText l, {bool force = false}) {
    final ends = [for (final m in _sentenceEnd.allMatches(l.text)) m.end];
    final whole = l.ended && (ends.isEmpty || l.text.substring(ends.last).trim().isNotEmpty);
    if (whole) ends.add(l.text.length);
    if (!l.ended && ends.isNotEmpty && ends.last == l.text.length && !l.text.endsWith('\n')) ends.removeLast(); // "3." may become "3.5"
    final count = ends.length * 2 + (l.ended ? 1 : 0);
    if (count == _sentences && !force) return;
    _sentences = count;
    final pages = <(int, int)>[];
    var from = 0;
    for (final end in ends) {
      final piece = l.text.substring(from, end);
      if (piece.trim().isEmpty) continue;
      final broken = piece.trimLeft() != piece && piece.startsWith('\n');
      if (pages.isNotEmpty && !broken && !l.text.substring(pages.last.$1, from).endsWith('\n')) {
        final both = l.text.substring(pages.last.$1, end).trim();
        if (_linesOf(l, both, _scaler.scale(_fits.first.size)) <= _fits.first.lines) {
          pages.last = (pages.last.$1, end);
          from = end;
          continue;
        }
      }
      pages.addAll(_cut(l, from, end));
      from = end;
    }
    _pages = pages;
    final b = _open;
    // The page on the screen may have got another sentence.
    if (b != null && _page < pages.length && b.end != pages[_page].$2) _lay(b, l.text, pages[_page]);
  }

  List<(int, int)> _cut(LineText l, int from, int end) {
    if (_choose(l, l.text.substring(from, end).trim()).$2) return [(from, end)];
    final breaks = [for (final m in RegExp(r'\s+').allMatches(l.text.substring(from, end))) from + m.end, end];
    final out = <(int, int)>[];
    var start = from;
    while (start < end) {
      var best = breaks.firstWhere((b) => b > start, orElse: () => end);
      var comma = -1;
      for (final b in breaks.where((b) => b > start)) {
        final piece = l.text.substring(start, b).trim();
        if (!_choose(l, piece).$2) break;
        best = b;
        if (RegExp(r'[,،;؛:]$').hasMatch(piece)) comma = b;
      }
      if (best < end && comma > start + (best - start) ~/ 3) best = comma;
      out.add((start, best));
      start = best;
    }
    return out;
  }

  void _lay(_Block b, String all, (int, int) range, {bool jump = false}) {
    final l = _line!;
    var (from, to) = range;
    while (from < to && all[from].trim().isEmpty) {
      from++;
    }
    while (to > from && all[to - 1].trim().isEmpty) {
      to--;
    }
    b
      ..start = range.$1
      ..end = range.$2;
    final text = all.substring(from, to);
    final (fit, fitsIn) = _choose(l, text);
    final size = _scaler.scale(fit.size);
    var width = _size.width;
    var p = _paragraph(l, text, size, width);
    final lines = p.computeLineMetrics().length;
    // Lines of the same length look calm. What the user is still saying keeps its breaks, so that no word jumps to another line. Only when he is
    // through, a last word does not stay alone.
    if (lines > 1 && l.command == 0 && (l.who != Speaker.user || l.ended && p.computeLineMetrics().last.width < width * 0.25)) {
      // Every sentence begins a line of its own when that costs none.
      final own = bySentence(text), shown = own != null && _linesOf(l, own, size) <= lines ? own : text;
      var (low, high) = (width / lines * 0.9, width);
      for (var i = 0; i < 7; i++) {
        final middle = (low + high) / 2;
        final q = _paragraph(l, shown, size, middle);
        if (q.computeLineMetrics().length > lines) {
          low = middle;
          q.dispose();
        } else {
          high = middle;
          p.dispose();
          (p, width) = (q, middle);
        }
      }
    }
    final metrics = p.computeLineMetrics();
    final shift = Offset((_size.width - width) / 2, 0);
    final tall = metrics.fold(0.0, (h, m) => h + m.height);
    final most = fitsIn ? metrics.length : fit.lines;
    // Of a text that is too long the newest lines are shown.
    final over = metrics.take(metrics.length - most).fold(0.0, (h, m) => h + m.height);
    final top = (_size.height - (tall - over)) * (_align + 1) / 2 - over;
    var y = 0.0;
    final rows = [for (final m in metrics) (top: y, end: y += m.height, baseline: m.baseline)];
    final lead = l.who == Speaker.orion ? 1 : 0;

    final fresh = <_Word>[];
    for (final m in RegExp(r'\S+').allMatches(text)) {
      // A word that is longer than a line, such as a path, is broken by the paragraph and drawn in as many pieces.
      for (var start = m.start, end = m.end; start < m.end; start = end, end = m.end) {
        end = min(m.end, max(start + 1, p.getLineBoundary(TextPosition(offset: start + lead)).end - lead));
        for (final (i, run) in _runs(p, start + lead, end + lead).indexed) {
          final (first, last, box) = (run.start - lead, run.end - lead, run.box);
          final row = max(0, rows.indexWhere((r) => box.top + box.bottom < r.end * 2));
          fresh.add(
            _Word(text.substring(first, last).replaceAll(isolates, ''), from + first, from + last, _style(l, size, first), box.direction, goesOn: i > 0)
              ..line = row
              ..at = shift + Offset(box.left, top + rows[row].baseline)
              ..right = shift.dx + box.right
              ..light = !fitsIn && row < metrics.length - most
                  ? 0
                  : l.who == Speaker.user && from + last > l.settled
                  ? 0.55
                  : 1,
          );
        }
      }
    }
    // A space at which a line ends can stay inside a name of the other direction, where it would be seen as a gap.
    final space = size * 0.25;
    var closed = 0.0;
    for (var row = 0; row < metrics.length && l.command == 0; row++) {
      final line = [
        for (final w in fresh)
          if (w.line == row) w,
      ]..sort((a, b) => a.at.dx.compareTo(b.at.dx));
      var pull = 0.0;
      for (var i = 1; i < line.length; i++) {
        final gap = line[i].at.dx - line[i - 1].right;
        if (gap > space * 1.6) pull += gap - space;
        line[i].at -= Offset(pull, 0);
      }
      if (row == 0) closed = pull;
    }
    if (l.who == Speaker.orion) {
      final box = p.inlinePlaceholderBoxes?.firstOrNull;
      if (box != null) {
        b.starSize = size * 0.62;
        final x = p.textDirection == TextDirection.rtl ? box.right - b.starSize - closed : box.left;
        // In the middle of the height of the letters, not of the line.
        b.star = shift + Offset(x, top + rows.first.baseline - size * 0.345 - b.starSize / 2);
        if (jump || b.starNow == null) b.starNow = b.star;
      }
    }
    p.dispose();
    _mingle(b, fresh, jump: jump);
  }

  /// Keeps the words that are still there and lets the others come and go.
  void _mingle(_Block b, List<_Word> fresh, {required bool jump}) {
    final old = b.words;
    bool alike(_Word a, _Word c) => a.text == c.text;
    var head = 0;
    while (head < old.length && head < fresh.length && alike(old[head], fresh[head])) {
      head++;
    }
    var tail = 0;
    while (tail < old.length - head && tail < fresh.length - head && alike(old[old.length - 1 - tail], fresh[fresh.length - 1 - tail])) {
      tail++;
    }
    final appended = head == old.length;
    // The words of the line before go first.
    final wait = old.isEmpty && _blocks.any((x) => x != b && x.leaves != null && _t - x.leaves! < 0.2 && x.words.any((w) => w.born < _t)) ? 0.13 : 0.0;
    var n = 0;
    for (var i = 0; i < fresh.length; i++) {
      final w = fresh[i];
      final twin = i < head
          ? old[i]
          : i >= fresh.length - tail
          ? old[old.length - (fresh.length - i)]
          : null;
      if (twin != null) {
        final sameLine = twin.line == w.line || twin.born == _never;
        w
          ..born = twin.born
          ..rises = twin.rises
          ..lightNow = twin.lightNow
          ..now = jump || !sameLine ? w.at : twin.now
          ..speed = jump || !sameLine ? Offset.zero : twin.speed;
        if (!sameLine && !jump) w.born = _t - 0.05;
      } else {
        // The parts of a word come together.
        final step = w.goesOn && n > 0 ? n - 1 : n++;
        // It comes in where its neighbour is at this moment and glides with it, so that the two never touch.
        final by = i > 0 && fresh[i - 1].line == w.line && fresh[i - 1].born != _never ? fresh[i - 1] : null;
        w
          ..now = by == null || jump ? w.at : w.at + by.now - by.at
          ..speed = by == null || jump ? Offset.zero : by.speed
          ..lightNow = w.light
          ..rises = appended
          ..born = switch (b.who) {
            Speaker.orion => _never,
            Speaker.user =>
              _t +
                  wait +
                  (_first
                      ? 0
                      : appended
                      ? 0.045 * step
                      : 0.07 + 0.045 * step),
            _ => _t + wait + (_first ? 0 : 0.022 * step),
          };
      }
    }
    for (var i = head; i < old.length - tail; i++) {
      if (old[i].born < _t) b.ghosts.add(old[i]..died = _t);
    }
    final kept = fresh.toSet();
    for (final w in old) {
      if (!kept.contains(w) && w.died == null) w.dispose();
    }
    b.words = fresh;
  }

  // Time

  /// Shows every word that has been reached, on the page where the voice is.
  void _reveal() {
    final l = _line;
    if (l == null || l.who != Speaker.orion || _pages.isEmpty || _reached <= 0) return;
    while (_page < _pages.length - 1 && _reached > _pages[_page + 1].$1) {
      _page++;
      _leave();
    }
    _page = min(_page, _pages.length - 1);
    var b = _open;
    if (b == null) {
      b = _open = _add(_Block(l.key, l.who));
      _lay(b, l.text, _pages[_page]);
    }
    final leaving = _blocks.any((x) => x != b && x.leaves != null && _t - x.leaves! < 0.18) ? 0.13 : 0.0;
    var n = 0;
    for (final w in b.words) {
      if (w.born == _never && w.start < _reached) w.born = _t + leaving + (_first ? 0 : 0.05 * (w.goesOn && n > 0 ? n - 1 : n++));
    }
    _memory._reached = _reached;
    if (b.starBorn == _never && b.words.any((w) => w.born != _never)) b.starBorn = _t + leaving - 0.1;
  }

  /// Without a voice the words come at a pace at which they can be read.
  bool _read(double dt) {
    final l = _line;
    if (l == null || l.who != Speaker.orion) return false;
    final length = l.text.trimRight().length;
    if (_reached >= length && l.ended) return false;
    if (!_silent) {
      // The voice does not come, or it was stopped. The text goes on alone.
      if (_pages.isNotEmpty && _t - _lastVoice > 2.5) _silent = true;
      return true;
    }
    if (_pages.isEmpty) return true;
    final (_, end) = _pages[_page];
    if (_reached < end) {
      _reached = min(end.toDouble(), max(_reached, _pages[_page].$1.toDouble()) + dt * 60);
    } else if (_page < _pages.length - 1 && _open != null && _t - _open!.opened > max(1.6, (_open!.end - _open!.start) / 15)) {
      _reached = _pages[_page + 1].$1 + 1;
    }
    _reveal();
    return true;
  }

  /// A spring without a swing: the next place, the next speed, and whether it still moves. It keeps its speed when the goal changes
  /// under way, so a line that grows word by word flows aside.
  (Offset, Offset, bool) _glide(Offset now, Offset speed, Offset goal, double dt) {
    final off = now - goal;
    if (_calm || off.distanceSquared < 0.04 && speed.distanceSquared < 4) return (goal, Offset.zero, false);
    const stiff = 18.0;
    final pull = speed + off * stiff, fade = exp(-stiff * dt);
    return (goal + (off + pull * dt) * fade, (speed - pull * (stiff * dt)) * fade, true);
  }

  /// Returns false when nothing moves any more.
  bool advance(Duration to) {
    final dt = min(0.1, (to - now).inMicroseconds / 1e6);
    now = to;
    var moving = _read(dt);
    final glow = 1 - exp(-dt / 0.09);
    for (final b in _blocks) {
      final light = b != _open ? b.light : _over ? 0.42 : 1.0;
      if ((b.light - light).abs() > 0.02) {
        b.light += (light - b.light) * glow;
        moving = true;
      } else {
        b.light = light;
      }
      for (final w in b.words) {
        if (w.born != _never && _t - w.born < 0.3) moving = true;
        final (now, speed, moves) = _glide(w.now, w.speed, w.at, dt);
        w
          ..now = now
          ..speed = speed;
        moving |= moves;
        if ((w.lightNow - w.light).abs() > 0.02) {
          w.lightNow += (w.light - w.lightNow) * glow;
          moving = true;
        } else {
          w.lightNow = w.light;
        }
      }
      final (star, starNow) = (b.star, b.starNow);
      if (star != null && starNow != null) {
        final (now, speed, moves) = _glide(starNow, b.starSpeed, star, dt);
        b
          ..starNow = now
          ..starSpeed = speed;
        moving |= moves;
      }
      b.ghosts.removeWhere((g) {
        final over = g.gone(_t) >= 1;
        if (over) g.dispose();
        return over;
      });
      if (b.ghosts.isNotEmpty || b.leaves != null || b.starBorn != _never && _t - b.starBorn < 0.4) moving = true;
    }
    _blocks.removeWhere((b) {
      final over = b.left(_t) >= 1;
      if (over) b.dispose();
      return over;
    });
    notifyListeners();
    return moving;
  }

  List<(String, Rect)> places(Offset Function(_Word) at) => [
    for (final w in _open?.words ?? const <_Word>[])
      if (w.born != _never && w.light > 0) (w.text, at(w) & Size(w.width, 1)),
  ];

  void paint(Canvas canvas) {
    for (final b in _blocks) {
      final left = b.left(_t), stay = 1 - left;
      final up = Offset(0, _calm ? 0 : -8 * left);
      final starNow = b.starNow;
      if (starNow != null && b.starBorn != _never) {
        final e = Motion.enter.transform(((_t - b.starBorn) / 0.3).clamp(0, 1));
        canvas.save();
        final at = starNow + up;
        canvas.translate(at.dx, at.dy);
        canvas.drawPath(starPath(b.starSize), Paint()..color = Color.lerp(Tone.ground, Tone.text, b.light)!.withValues(alpha: e * stay));
        canvas.restore();
      }
      for (final g in b.ghosts) {
        g.paint(canvas, up, g.seen(_t) * (1 - g.gone(_t)) * stay, b.light);
      }
      for (final w in b.words) {
        final e = w.seen(_t);
        if (e > 0) w.paint(canvas, up + Offset(0, _calm || !w.rises ? 0 : (1 - e) * 9), e * stay, b.light);
      }
    }
  }

  @override
  void dispose() {
    for (final b in _blocks) {
      b.dispose();
    }
    super.dispose();
  }
}

class _LinePainter extends CustomPainter {
  _LinePainter(this.scene) : super(repaint: scene);
  final _Scene scene;
  @override
  void paint(Canvas canvas, Size size) => scene.paint(canvas);
  @override
  bool shouldRepaint(_LinePainter old) => old.scene != scene;
}
