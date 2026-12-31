import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../../core/command.dart';

/// The user's own keyboard on the other computer: a real one, the one on the screen, and the row of keys that phones do not have.
class Keys extends ChangeNotifier {
  Keys({required this.send, required this.onLeave});
  final void Function(Hand) send;

  /// Escape was held down.
  final VoidCallback onLeave;

  static const leaveAfter = Duration(milliseconds: 700);

  /// `ctrl`, `alt` and `super` from the row wait for the next key.
  final Set<String> waiting = {};
  Timer? _escape;
  bool _left = false;

  /// A modifier that was pressed alone counts when it is released.
  LogicalKeyboardKey? _alone;

  /// The keys that were used when they went down. The system waits for the release of all others, like the "Back" of a phone.
  final _mine = <PhysicalKeyboardKey>{};

  void toggle(String modifier) {
    // The logo key twice means the key itself: it opens the menu of the other computer.
    if (modifier == 'super' && waiting.contains('super') && waiting.length == 1) {
      waiting.clear();
      send(Hand.key('super'));
    } else {
      waiting.contains(modifier) ? waiting.remove(modifier) : waiting.add(modifier);
    }
    notifyListeners();
  }

  void press(String key) => _chord(const [], key);

  void _chord(List<String> held, String key) {
    final all = {...held, ...waiting};
    send(
      Hand.key(
        [
          for (final m in const ['ctrl', 'alt', 'shift', 'super'])
            if (all.contains(m)) m,
          key,
        ].join('+'),
      ),
    );
    _used();
  }

  void _used() {
    if (waiting.isEmpty) return;
    waiting.clear();
    notifyListeners();
  }

  void type(String text) {
    if (text.isEmpty) return;
    if (waiting.isNotEmpty && text.length == 1) return _chord(const [], text.toLowerCase());
    send(Hand.text(text));
    _used();
  }

  /// A key of a real keyboard. Returns whether it was used.
  bool event(KeyEvent e, HardwareKeyboard keyboard) {
    if (e is KeyUpEvent) {
      _up(e.logicalKey);
      return _mine.remove(e.physicalKey);
    }
    final used = _down(e, keyboard);
    if (used) _mine.add(e.physicalKey);
    return used;
  }

  void _up(LogicalKeyboardKey key) {
    if (key == LogicalKeyboardKey.escape && _escape != null) {
      _escape!.cancel();
      _escape = null;
      if (!_left) press('esc');
    }
    if (_alone == key) press(_modifier(key) == 'alt' ? 'alt' : 'super');
    _alone = null;
  }

  bool _down(KeyEvent e, HardwareKeyboard keyboard) {
    final key = e.logicalKey;
    final modifier = _modifier(key);
    if (modifier != null) {
      if (e is KeyDownEvent) _alone = modifier == 'super' || modifier == 'alt' ? key : null;
      return true;
    }
    _alone = null;
    if (key == LogicalKeyboardKey.escape) {
      if (e is KeyDownEvent) {
        _left = false;
        _escape = Timer(leaveAfter, () {
          _left = true;
          _escape = null;
          onLeave();
        });
      }
      return true;
    }
    final (ctrl, alt, shift, meta) = (keyboard.isControlPressed, keyboard.isAltPressed, keyboard.isShiftPressed, keyboard.isMetaPressed);
    final special = _names[key];
    final char = e.character;
    final printable = char != null && char.isNotEmpty && char.codeUnitAt(0) >= 0x20 && char.codeUnitAt(0) != 0x7F;
    // Ctrl and Alt together with a character are AltGr on Windows.
    if (special == null && printable && !meta && ctrl == alt) {
      type(char);
      return true;
    }
    final name = special ?? _letter(e);
    if (name == null) return false;
    _chord([if (ctrl) 'ctrl', if (alt) 'alt', if (shift) 'shift', if (meta) 'super'], name);
    return true;
  }

  static String? _modifier(LogicalKeyboardKey k) => switch (k) {
    LogicalKeyboardKey.controlLeft || LogicalKeyboardKey.controlRight || LogicalKeyboardKey.control => 'ctrl',
    LogicalKeyboardKey.shiftLeft || LogicalKeyboardKey.shiftRight || LogicalKeyboardKey.shift => 'shift',
    LogicalKeyboardKey.altLeft || LogicalKeyboardKey.alt => 'alt',
    LogicalKeyboardKey.metaLeft || LogicalKeyboardKey.metaRight || LogicalKeyboardKey.meta || LogicalKeyboardKey.superKey => 'super',
    LogicalKeyboardKey.altRight || LogicalKeyboardKey.altGraph || LogicalKeyboardKey.capsLock || LogicalKeyboardKey.fn => 'none',
    _ => null,
  };

  /// The letter that a key has on a Latin keyboard, because "ctrl" with an Arabic letter means nothing to a program.
  static String? _letter(KeyEvent e) {
    final label = e.logicalKey.keyLabel;
    if (label.length == 1 && label.codeUnitAt(0) > 0x20 && label.codeUnitAt(0) < 0x7F) return label.toLowerCase();
    return latin[e.physicalKey];
  }

  // dart format off
  static final Map<PhysicalKeyboardKey, String> latin = {
    for (final (k, c) in const [
      (PhysicalKeyboardKey.keyA, 'a'), (PhysicalKeyboardKey.keyB, 'b'), (PhysicalKeyboardKey.keyC, 'c'), (PhysicalKeyboardKey.keyD, 'd'),
      (PhysicalKeyboardKey.keyE, 'e'), (PhysicalKeyboardKey.keyF, 'f'), (PhysicalKeyboardKey.keyG, 'g'), (PhysicalKeyboardKey.keyH, 'h'),
      (PhysicalKeyboardKey.keyI, 'i'), (PhysicalKeyboardKey.keyJ, 'j'), (PhysicalKeyboardKey.keyK, 'k'), (PhysicalKeyboardKey.keyL, 'l'),
      (PhysicalKeyboardKey.keyM, 'm'), (PhysicalKeyboardKey.keyN, 'n'), (PhysicalKeyboardKey.keyO, 'o'), (PhysicalKeyboardKey.keyP, 'p'),
      (PhysicalKeyboardKey.keyQ, 'q'), (PhysicalKeyboardKey.keyR, 'r'), (PhysicalKeyboardKey.keyS, 's'), (PhysicalKeyboardKey.keyT, 't'),
      (PhysicalKeyboardKey.keyU, 'u'), (PhysicalKeyboardKey.keyV, 'v'), (PhysicalKeyboardKey.keyW, 'w'), (PhysicalKeyboardKey.keyX, 'x'),
      (PhysicalKeyboardKey.keyY, 'y'), (PhysicalKeyboardKey.keyZ, 'z'), (PhysicalKeyboardKey.digit0, '0'), (PhysicalKeyboardKey.digit1, '1'),
      (PhysicalKeyboardKey.digit2, '2'), (PhysicalKeyboardKey.digit3, '3'), (PhysicalKeyboardKey.digit4, '4'), (PhysicalKeyboardKey.digit5, '5'),
      (PhysicalKeyboardKey.digit6, '6'), (PhysicalKeyboardKey.digit7, '7'), (PhysicalKeyboardKey.digit8, '8'), (PhysicalKeyboardKey.digit9, '9'),
    ])
      k: c,
  };

  static final Map<LogicalKeyboardKey, String> _names = {
    LogicalKeyboardKey.enter: 'enter', LogicalKeyboardKey.numpadEnter: 'enter', LogicalKeyboardKey.tab: 'tab', LogicalKeyboardKey.backspace: 'backspace',
    LogicalKeyboardKey.delete: 'delete', LogicalKeyboardKey.insert: 'insert', LogicalKeyboardKey.home: 'home', LogicalKeyboardKey.end: 'end',
    LogicalKeyboardKey.pageUp: 'pageup', LogicalKeyboardKey.pageDown: 'pagedown', LogicalKeyboardKey.arrowUp: 'up', LogicalKeyboardKey.arrowDown: 'down',
    LogicalKeyboardKey.arrowLeft: 'left', LogicalKeyboardKey.arrowRight: 'right', LogicalKeyboardKey.contextMenu: 'menu', LogicalKeyboardKey.printScreen: 'printscreen',
    LogicalKeyboardKey.f1: 'f1', LogicalKeyboardKey.f2: 'f2', LogicalKeyboardKey.f3: 'f3', LogicalKeyboardKey.f4: 'f4', LogicalKeyboardKey.f5: 'f5', LogicalKeyboardKey.f6: 'f6',
    LogicalKeyboardKey.f7: 'f7', LogicalKeyboardKey.f8: 'f8', LogicalKeyboardKey.f9: 'f9', LogicalKeyboardKey.f10: 'f10', LogicalKeyboardKey.f11: 'f11', LogicalKeyboardKey.f12: 'f12',
  };
  // dart format on

  // The keyboard on the screen

  /// One character always stands in the hidden field, so that the backspace of an empty field is noticed.
  static const seed = TextEditingValue(text: ' ', selection: TextSelection.collapsed(offset: 1));
  TextEditingValue _written = seed;

  /// The hidden field has changed. Sends the difference and returns what the field should hold now.
  TextEditingValue written(TextEditingValue now) {
    final (a, b) = (_written.text, now.text);
    var same = 0;
    while (same < a.length && same < b.length && a.codeUnitAt(same) == b.codeUnitAt(same)) {
      same++;
    }
    // Half of a character outside the first 65536 is no character.
    if (same > 0 && a.codeUnitAt(same - 1) & 0xFC00 == 0xD800) same--;
    for (var i = a.substring(same).runes.length; i > 0; i--) {
      press('backspace');
    }
    final parts = b.substring(same).split('\n');
    for (final (i, part) in parts.indexed) {
      if (i > 0) press('enter');
      type(part);
    }
    final whole = !now.composing.isValid || now.composing.isCollapsed;
    _written = b.isEmpty || b.contains('\n') || whole && b.length > 120 ? seed : now;
    return _written;
  }

  void letGo() {
    _escape?.cancel();
    _escape = null;
    _alone = null;
    _written = seed;
    if (waiting.isNotEmpty) {
      waiting.clear();
      notifyListeners();
    }
  }

  @override
  void dispose() {
    _escape?.cancel();
    super.dispose();
  }
}
