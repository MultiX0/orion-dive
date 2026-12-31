import 'package:flutter/widgets.dart';

import '../../core/model.dart';
import '../../core/state.dart';
import '../../design/signs.dart';
import '../../design/tokens.dart';
import '../../words/words.dart';
import '../session/session_state.dart';
import 'news.dart';

/// What the wide key of home does with the computer over it.
enum Reach { talk, write, watch, again, code }

/// How a computer stands, in the few words that home has room for.
class Standing {
  const Standing(this.text, this.dot, {this.reach = Reach.talk, this.lit = false, this.waits = false, this.sign = Signs.desktop});

  /// `s` is the session with this computer, also one that home only looks at. Null when none is open.
  factory Standing.of(Words w, Device d, {required SessionState? s, required AppState app, required News news, required DateTime now}) {
    final ago = d.seen == null ? null : w.ago(d.seen!, now);
    Standing gone() => Standing(w.notReachable(ago), Tone.off, reach: Reach.again, sign: Signs.wifiSlash);
    final speaks = app.hears ? Reach.talk : Reach.write;
    if (s == null) {
      if (news.answersNot(d.id, now)) return gone();
      return Standing(ago == null ? w.neverOpened : w.usedAgo(ago), Tone.off, reach: speaks);
    }
    String told() => w.state(s.link, s.shown, answers: s.answers, stopped: s.stopped, reached: s.reached, order: s.order);
    return switch (s.link) {
      LinkState.connecting => Standing(told(), Tone.off, reach: speaks, waits: true),
      LinkState.lost => s.reached ? Standing(told(), Tone.off, reach: speaks) : gone(),
      LinkState.off => Standing(told(), Tone.off, reach: Reach.again, sign: Signs.power),
      LinkState.refused => Standing(told(), Tone.warm, reach: Reach.code, sign: Signs.lock),
      LinkState.closed => Standing(w.inUse, Tone.off, reach: speaks, sign: Signs.users),
      _ when s.phase != Phase.idle || s.waits => Standing(
        told(),
        switch (s.shown) {
          Phase.asking || Phase.failed => Tone.warm,
          Phase.done => Tone.good,
          _ => Tone.accent,
        },
        reach: s.watches ? Reach.watch : speaks,
        lit: s.sight == Sight.clear,
        waits: true,
      ),
      _ => Standing(
        w.running(switch (s.sight) {
          _ when s.watches => w.viewOnly.toLowerCase(),
          Sight.locked => w.locked,
          _ => Words.system(s.machine?.os ?? d.os),
        }),
        Tone.good,
        reach: s.watches ? Reach.watch : speaks,
        lit: s.sight == Sight.clear,
        waits: true,
        sign: s.sight == Sight.locked ? Signs.lock : Signs.desktop,
      ),
    };
  }

  final String text;
  final Color dot;
  final Reach reach;

  /// It is there and its picture is new.
  final bool lit;

  /// A picture is about to come, or an answer.
  final bool waits;

  /// Says on a dark screen why it is dark.
  final IconData sign;
}
