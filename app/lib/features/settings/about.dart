import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../../design/entry.dart';
import '../../design/frame.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import 'about_page.dart';

/// The same number as in pubspec.yaml.
const appVersion = '0.1.0';

class About extends StatelessWidget {
  const About({super.key});

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Star(34 * k),
            SizedBox(width: 13 * k),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Orion Dive', style: display(27 * k, height: 1.25), textDirection: TextDirection.ltr),
                Text('${w.version} ${apart(appVersion)}', style: sans(16.5 * k, color: Tone.second)),
              ],
            ),
          ],
        ),
        Note(w.openSource, top: 12),
        Label(w.whatLeaves, top: 20),
        Leaves(size: 18.5 * k),
        SizedBox(height: 10 * k),
        Entry(w.licences, leads: true, size: 22 * k, onTap: () => show<void>(context, const Licences())),
      ],
    );
  }
}

/// What leaves the computer, in the words of docs/SECURITY.md for people.
class Leaves extends StatelessWidget {
  const Leaves({super.key, required this.size, this.gap = 0.5});
  final double size, gap;
  @override
  Widget build(BuildContext context) {
    final w = Words.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final (i, t) in [w.leavesModel, w.leavesVoice, w.leavesNothingElse].indexed)
          Padding(
            padding: EdgeInsets.only(top: i == 0 ? 0 : size * gap),
            child: Text(bound(t), style: sans(size, height: 1.45, color: i == 2 ? Tone.accent : Tone.text)),
          ),
      ],
    );
  }
}

/// The licences of everything that is inside.
class Licences extends StatefulWidget {
  const Licences({super.key});
  @override
  State<Licences> createState() => _LicencesState();
}

class _LicencesState extends State<Licences> {
  late final Future<List<(String, List<LicenseEntry>)>> _all = _read();

  static Future<List<(String, List<LicenseEntry>)>> _read() async {
    final by = <String, List<LicenseEntry>>{};
    await for (final l in LicenseRegistry.licenses) {
      for (final p in l.packages) {
        (by[p] ??= []).add(l);
      }
    }
    // What the project brought itself comes first.
    int rank(String p) => p == 'Orion Dive' ? 0 : (p.contains(' ') ? 1 : 2);
    final names = by.keys.toList()..sort((a, b) => rank(a) != rank(b) ? rank(a) - rank(b) : a.toLowerCase().compareTo(b.toLowerCase()));
    return [for (final n in names) (n, by[n]!)];
  }

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), room = Room.of(context), k = room.k;
    if (!room.wide) {
      return FutureBuilder(
        future: _all,
        builder: (context, all) {
          final list = all.data ?? const <(String, List<LicenseEntry>)>[];
          return LicencesPage([for (final (name, _) in list) name], onOpen: (i) => show<void>(context, _Licence(list[i].$1, list[i].$2)));
        },
      );
    }
    return Frame(
      title: w.licences,
      scroll: false,
      child: FutureBuilder(
        future: _all,
        builder: (context, all) => ListView(
          padding: EdgeInsets.only(bottom: 30 * k),
          children: [
            for (final (name, entries) in all.data ?? const <(String, List<LicenseEntry>)>[])
              Entry(name, leads: true, size: 20 * k, high: 46 * k, onTap: () => show<void>(context, _Licence(name, entries))),
          ],
        ),
      ),
    );
  }
}

class _Licence extends StatelessWidget {
  const _Licence(this.name, this.entries);
  final String name;
  final List<LicenseEntry> entries;
  @override
  Widget build(BuildContext context) {
    final room = Room.of(context), k = room.k;
    if (!room.wide) return LicencePage(name, [for (final e in entries) ...e.paragraphs]);
    return Frame(
      title: name,
      child: Directionality(
        textDirection: TextDirection.ltr,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (final e in entries)
              for (final p in e.paragraphs)
                Padding(
                  padding: EdgeInsets.only(left: (p.indent > 0 ? p.indent * 14 : 0) * k, bottom: 10 * k),
                  child: Text(
                    p.text,
                    style: sans(15 * k, color: Tone.second, height: 1.5),
                    textAlign: p.indent == LicenseParagraph.centeredIndent ? TextAlign.center : TextAlign.left,
                  ),
                ),
          ],
        ),
      ),
    );
  }
}
