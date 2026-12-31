import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../../design/glass.dart';
import '../../design/item.dart';
import '../../design/measure.dart';
import '../../design/page.dart';
import '../../design/phone_frame.dart';
import '../../design/room.dart';
import '../../design/star.dart';
import '../../design/tokens.dart';
import '../../words/direction.dart';
import '../../words/words.dart';
import 'about.dart';

/// What this program is, and what leaves the computer.
class AboutPage extends StatelessWidget {
  const AboutPage({super.key});

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k, version = '${w.version} ${apart(appVersion)}';
    return PhoneFrame(
      title: w.about,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Group(
            k: k,
            from: 16,
            children: [
              Padding(
                padding: EdgeInsets.symmetric(horizontal: 16 * k, vertical: 18 * k),
                child: Row(
                  children: [
                    Star(40 * k),
                    SizedBox(width: 14 * k),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'Orion Dive',
                            style: display(27 * k, height: 32 / 27),
                            textDirection: TextDirection.ltr,
                          ),
                          Text(version, style: small(k, version)),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
              Item(w.licences, note: w.openSource, leads: true, high: 70, k: k, onTap: () => show<void>(context, const Licences())),
            ],
          ),
          Caption(w.whatLeaves, k: k, top: 22),
          Group(
            k: k,
            from: 16,
            children: [
              for (final (i, t) in [w.leavesModel, w.leavesVoice, w.leavesNothingElse].indexed)
                Padding(
                  padding: EdgeInsets.symmetric(horizontal: 16 * k, vertical: 14 * k),
                  child: Text(
                    bound(t),
                    style: type(15 * k, t, color: i == 2 ? Tone.accent : Tone.text, height: 21 / 15),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

/// The names of everything that is inside. Each one leads to its licence.
class LicencesPage extends StatelessWidget {
  const LicencesPage(this.all, {super.key, required this.onOpen});
  final List<String> all;
  final ValueChanged<int> onOpen;

  @override
  Widget build(BuildContext context) {
    final w = Words.of(context), k = Room.of(context).k;
    return PhoneFrame(
      title: w.licences,
      slivers: [
        if (all.isNotEmpty)
          LongGroup(
            k: k,
            from: 16,
            count: all.length,
            row: (context, i) => Item(all[i], leads: true, high: 54, k: k, onTap: () => onOpen(i)),
          ),
      ],
    );
  }
}

/// The words of one licence. They are English, whatever the program speaks.
class LicencePage extends StatelessWidget {
  const LicencePage(this.name, this.paragraphs, {super.key});
  final String name;
  final List<LicenseParagraph> paragraphs;

  @override
  Widget build(BuildContext context) {
    final k = Room.of(context).k;
    return PhoneFrame(
      title: name,
      slivers: [
        SliverList.builder(
          itemCount: paragraphs.length,
          itemBuilder: (context, i) {
            final p = paragraphs[i], middle = p.indent == LicenseParagraph.centeredIndent;
            return Padding(
              padding: EdgeInsets.only(left: (8 + (p.indent > 0 ? p.indent * 14 : 0)) * k, right: 8 * k, bottom: 10 * k),
              child: Text(
                p.text,
                style: sans(15 * k, color: Tone.second, height: 1.45),
                textDirection: TextDirection.ltr,
                textAlign: middle ? TextAlign.center : TextAlign.left,
              ),
            );
          },
        ),
      ],
    );
  }
}
