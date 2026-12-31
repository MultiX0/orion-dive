import 'package:flutter/widgets.dart';

import '../core/model.dart';
import 'direction.dart';
import 'words.dart';

class Arabic extends Words {
  const Arabic();
  @override
  Locale get locale => const Locale('ar');
  @override
  TextDirection get direction => TextDirection.rtl;

  @override
  String get back => 'رجوع';
  @override
  String get close => 'إغلاق';
  @override
  String get done => 'انتهيت';
  @override
  String get cancel => 'إلغاء';
  @override
  String get next => 'متابعة';
  @override
  String get later => 'لاحقًا';
  @override
  String get remove => 'إزالة';
  @override
  String get change => 'تغيير';
  @override
  String get tryAgain => 'حاول مرة أخرى';
  @override
  String get on => 'مفعّل';
  @override
  String get off => 'معطّل';

  @override
  String state(LinkState link, Phase phase, {bool speech = false, bool answers = false, bool stopped = false, bool reached = true, String order = ''}) => switch (link) {
    LinkState.connecting => 'جارٍ الاتصال',
    LinkState.lost => reached ? 'انقطع الاتصال' : 'لا يجيب',
    LinkState.off => switch (order) {
      'restart' => 'يُعاد تشغيله',
      'sleep' => 'في السكون',
      _ => 'مطفأ',
    },
    LinkState.refused => 'غير مسموح',
    LinkState.closed => 'غير متصل',
    _ when phase == Phase.asking => 'بانتظارك',
    _ when phase == Phase.paused => 'متوقّف مؤقتًا',
    _ when speech => 'يستمع',
    _ when answers => 'يجيب',
    _ => switch (phase) {
      Phase.looking => 'ينظر',
      Phase.thinking => 'يفكّر',
      Phase.acting => 'يعمل',
      Phase.done || Phase.failed when stopped => 'توقّف',
      Phase.done => 'تمّ',
      Phase.failed => 'لم يكتمل',
      _ => 'متصل',
    },
  };
  @override
  String way(LinkState link, int ms) => switch (link) {
    LinkState.direct => ms > 0 ? 'اتصال مباشر، ${apart('$ms ms')}' : 'اتصال مباشر',
    LinkState.relay => ms > 0 ? 'عبر خادم وسيط، ${apart('$ms ms')}' : 'عبر خادم وسيط',
    _ => state(link, Phase.idle),
  };
  @override
  String? apartFrom(LinkState link, String machine, {bool reached = true, String order = ''}) => switch (link) {
    LinkState.lost => reached ? 'يحاول الاتصال من جديد' : '${apart(machine)} لا يجيب. هل هو قيد التشغيل؟',
    LinkState.off => switch (order) {
      'restart' => 'سيعود الاتصال وحده.',
      'sleep' => 'سيعود الاتصال حين يستيقظ ${apart(machine)}.',
      _ => 'سيعود الاتصال حين تشغّل ${apart(machine)}.',
    },
    LinkState.refused => '${apart(machine)} لم يعد يعرف هذا الجهاز. أضفه من جديد برمز جديد.',
    LinkState.closed => 'انتهى الاتصال ${_with(machine)}.',
    _ => null,
  };
  @override
  String get talk => 'تكلّم';
  @override
  String get microphoneOn => 'الميكروفون يعمل';
  @override
  String get type => 'اكتب';
  @override
  String get send => 'إرسال';
  @override
  String get stop => 'إيقاف';
  @override
  String get resume => 'أكمل';
  @override
  String get pausedWhy => 'أحدهم يستخدم الحاسوب الآن';
  @override
  String get sayHint => 'قل ما تريد';
  @override
  String get holdHint => 'اضغط مطوّلًا وتكلّم، أو اكتب';
  @override
  String get writeHint => 'اكتب ما تريد';
  @override
  String get typeHint => 'اكتب ما تريد';
  @override
  String noPicture(Sight why) => switch (why) {
    Sight.clear => '',
    Sight.locked => 'يجب أن يفتح أحدهم قفل الحاسوب أولًا. وما زال بإمكان Orion فتح الملفات وتشغيل الموسيقى وتنفيذ الأوامر وإطفاء الحاسوب.',
    Sight.asks => 'يسأل الحاسوب عن شيء لا يجيب عنه إلا من يجلس أمامه.',
    Sight.other => 'لا توجد صورة جديدة الآن.',
  };
  @override
  String screenOf(String name) => 'شاشة $name';
  @override
  String get viewOnly => 'للمشاهدة فقط';
  @override
  String get takeOver => 'تحكّم بيدك';
  @override
  String get orHoldEscape => 'أو اضغط ${apart('Esc')} مطوّلًا';
  @override
  String get keyboard => 'لوحة المفاتيح';
  @override
  String get history => 'الطلبات السابقة';
  @override
  String get noHistory => 'لم تطلب شيئًا بعد.';
  @override
  String get disconnect => 'قطع الاتصال';
  @override
  String spent(double v, double limit) => 'أُنفق ${apart(usd(v))} من ${apart(usd(limit))}';
  @override
  String stillWorking(String name) => 'ما زال Orion يعمل على ${apart(name)}. هل توقفه وتقطع الاتصال؟';
  @override
  String get stay => 'البقاء';

  /// The letter for "with" is written together with an Arabic word and stays apart from every other.
  static String _with(String name) => name.isNotEmpty && hasArabic(name.substring(0, 1)) ? 'ب${whole(name)}' : 'بـ ${apart(name)}';

  static String _topics(String names) => [
    for (final n in names.split(',').map((s) => s.trim()).where((s) => s.isNotEmpty))
      switch (n) {
        'temperature' => 'الحرارة',
        'storage' => 'التخزين',
        'memory' => 'الذاكرة',
        'processor' => 'حمل المعالج',
        'programs' => 'البرامج العاملة',
        'uptime' => 'مدة التشغيل',
        _ => n,
      },
  ].join(' و');

  @override
  String did(Step s) {
    final name = apart(s.name);
    return switch (s.deed) {
      Deed.read => 'قرأ ${_topics(s.name)}',
      Deed.open => 'فتح $name',
      Deed.focus => 'انتقل إلى $name',
      Deed.close => 'أغلق $name',
      Deed.press || Deed.click => s.name.isEmpty ? 'نقر' : 'ضغط $name',
      Deed.fill || Deed.type => switch (hiddenLength(s.name)) {
        final n? => 'كتب ${_n(n, 'حرفًا', 'حرفين', 'أحرف', 'حرفًا')}',
        _ => 'كتب $name',
      },
      Deed.run => s.name,
      Deed.power => switch (s.name) {
        'shutdown' => 'يُطفأ الجهاز',
        'restart' => 'يُعاد تشغيل الجهاز',
        'sleep' => 'يدخل الجهاز في السكون',
        'lock' => 'أقفل الشاشة',
        _ => s.name,
      },
      Deed.sound => s.name.isEmpty ? 'قرأ مستوى الصوت' : 'مستوى الصوت ${s.name}',
      Deed.media => 'استخدم المشغّل',
      Deed.scroll => 'مرّر الصفحة',
      Deed.drag => 'سحب',
      Deed.key => 'ضغط مفتاحًا',
      Deed.wait => 'انتظر',
      Deed.moveFiles => 'نقل $name',
      Deed.copyFiles => 'نسخ $name',
      Deed.trash => 'وضع $name في سلة المحذوفات',
      Deed.newFolder => 'أنشأ المجلد $name',
      Deed.undoFiles => 'تراجع عن آخر خطوة في الملفات',
      Deed.ask => s.name,
      Deed.look || Deed.move => 'نظر',
    };
  }

  @override
  String notDone(Step s) {
    final name = apart(s.name);
    return switch (s.deed) {
      Deed.read => 'تعذّرت قراءة ${_topics(s.name)}',
      Deed.open => 'تعذّر فتح $name',
      Deed.focus => 'تعذّر الانتقال إلى $name',
      Deed.close => 'تعذّر إغلاق $name',
      Deed.press || Deed.click => s.name.isEmpty ? 'لم ينجح النقر' : 'تعذّر ضغط $name',
      Deed.fill || Deed.type => 'تعذّرت الكتابة',
      Deed.run => s.name,
      Deed.moveFiles => 'تعذّر نقل $name',
      Deed.copyFiles => 'تعذّر نسخ $name',
      Deed.trash => 'تعذّر حذف $name',
      Deed.newFolder => 'تعذّر إنشاء المجلد $name',
      _ => 'لم ينجح ذلك',
    };
  }

  @override
  String valueLabel(String label) => switch (label) {
    'temperature' => 'حرارة المعالج',
    'free space' => 'مساحة فارغة',
    'memory in use' => 'ذاكرة مستخدمة',
    'processor load' => 'حمل المعالج',
    'sound' => 'مستوى الصوت',
    _ => label,
  };

  @override
  String leftOut(Step s) {
    final name = apart(s.name);
    return switch (s.deed) {
      Deed.read => 'لم يقرأ ${_topics(s.name)}',
      Deed.open => 'لم يفتح $name',
      Deed.focus => 'لم ينتقل إلى $name',
      Deed.close => 'لم يغلق $name',
      Deed.press || Deed.click => s.name.isEmpty ? 'لم ينقر' : 'لم يضغط $name',
      Deed.fill || Deed.type => 'لم يكتبه',
      Deed.run => 'لم يشغّل الأمر',
      Deed.power => switch (s.name) {
        'shutdown' => 'لم يطفئ الجهاز',
        'restart' => 'لم يُعد تشغيل الجهاز',
        'sleep' => 'لم يُدخل الجهاز في السكون',
        _ => 'لم يفعل ذلك',
      },
      Deed.moveFiles => 'لم ينقل $name',
      Deed.copyFiles => 'لم ينسخ $name',
      Deed.trash => 'لم يحذف $name',
      _ => 'لم يفعل ذلك',
    };
  }

  @override
  String get mode => 'الوضع';
  @override
  String modeName(Mode m) => switch (m) {
    Mode.look => 'قراءة فقط',
    Mode.careful => 'حذِر',
    Mode.ask => 'اسألني أولًا',
    Mode.auto => 'تلقائي',
    Mode.full => 'صلاحية كاملة',
  };
  @override
  String modeHow(Mode m) => switch (m) {
    Mode.look => 'يقرأ ويشرح ولا يغيّر شيئًا.',
    Mode.careful => 'يسألك قبل كل تغيير.',
    Mode.ask => 'يعمل وحده، ويسألك قبل ما فيه خطر أو يصعب التراجع عنه.',
    Mode.auto => 'يعمل دون أن يسأل، ويترك ما فيه خطر إلا إذا طلبته أنت بعينه.',
    Mode.full => 'لا يسأل إلا قبل الدفع والخسائر الكبيرة. تنتهي الصلاحية بقطع الاتصال.',
  };
  @override
  String get fullHow => 'تُمنح الصلاحية الكاملة أثناء الاتصال وتنتهي معه.';
  @override
  Asked freer(Mode m, String machine) => m == Mode.full
      ? Asked('هل تمنح Orion صلاحية كاملة؟', at: 'على ${apart(machine)}', why: [(text: modeHow(m), heavy: true)], yes: 'امنحها', no: no)
      : Asked('هل تنتقل إلى وضع «${modeName(m)}»؟', at: 'على ${apart(machine)}', why: [(text: modeHow(m), heavy: true)], yes: 'نعم', no: no);

  @override
  (String, String, String) asks(Question q, String machine) {
    final name = apart(q.name), m = apart(machine), n = '\n'.allMatches(q.detail).length + 1;
    final files = n > 1 ? _n(n, 'عنصرًا', 'عنصرين', 'عناصر', 'عنصرًا') : name;
    final (window, folder) = q.at.isEmpty ? ('', '') : ('في ${apart(q.at)}', 'إلى ${apart(q.at)}');
    return switch (q.deed) {
      // Without a name there is nothing to put into the sentence.
      Deed.read || Deed.open || Deed.focus || Deed.close || Deed.newFolder when q.name.isEmpty => ('هل أتابع؟', '', 'نعم'),
      Deed.moveFiles || Deed.copyFiles || Deed.trash when q.name.isEmpty && n == 1 => ('هل أتابع؟', '', 'نعم'),
      Deed.key when q.name.isEmpty => ('هل أتابع؟', window, 'نعم'),
      Deed.read => ('هل أقرأ ${_topics(q.name)}؟', '', 'اقرأ'),
      Deed.open => ('هل أفتح $name؟', '', 'افتحه'),
      Deed.focus => ('هل أنتقل إلى $name؟', '', 'انتقل'),
      Deed.close => ('هل أغلق $name؟', '', 'أغلقه'),
      Deed.press || Deed.click when q.name.isEmpty => ('هل أنقر هنا؟', window, 'انقر'),
      Deed.press || Deed.click || Deed.key => ('هل أضغط $name؟', window, 'اضغط'),
      Deed.fill || Deed.type => ('هل أكتب هذا؟', window, 'اكتبه'),
      Deed.drag => ('هل أسحب هذا؟', window, 'اسحبه'),
      Deed.run => ('هل أشغّل هذا الأمر؟', window, 'شغّله'),
      Deed.sound => ('هل أغيّر مستوى الصوت؟', '', 'غيّره'),
      Deed.media => ('هل أستخدم المشغّل؟', '', 'نعم'),
      Deed.power => switch (q.name) {
        'shutdown' => ('هل أطفئ $m؟', '', 'أطفئه'),
        'restart' => ('هل أعيد تشغيل $m؟', '', 'أعد التشغيل'),
        'sleep' => ('هل أُدخل $m في السكون؟', '', 'نعم'),
        'lock' => ('هل أقفل شاشة $m؟', '', 'أقفلها'),
        _ => ('هل أتابع؟', '', 'نعم'),
      },
      Deed.moveFiles => ('هل أنقل $files؟', folder, 'انقل'),
      Deed.copyFiles => ('هل أنسخ $files؟', folder, 'انسخ'),
      Deed.trash => ('هل أضع $files في سلة المحذوفات؟', '', 'احذف'),
      Deed.newFolder => ('هل أنشئ المجلد $name؟', '', 'أنشئه'),
      Deed.undoFiles => ('هل أتراجع عن آخر خطوة في الملفات؟', '', 'تراجع'),
      Deed.ask when q.name.isNotEmpty => (q.name, '', 'نعم'),
      _ => ('هل أتابع؟', window, 'نعم'),
    };
  }

  @override
  String get no => 'لا';
  @override
  String get always => 'نعم، ولا تسأل مجددًا';
  @override
  String get byHand => 'أجب بيدك. الموافقة بالصوت لا تكفي هنا.';

  @override
  String? does(Question q) => switch (q.effect) {
    Effect.secret => 'يُظهر كلمات مرور أو مفاتيح محفوظة.',
    Effect.pay => 'فيه دفع مال.',
    Effect.send => switch (q.undo) {
      Undo.never => 'يصل إلى آخرين ولا يمكن استرجاعه.',
      Undo.hard => 'يصل إلى آخرين ويصعب استرجاعه.',
      _ => 'يصل إلى آخرين.',
    },
    Effect.guard => 'يُضعف حماية الحاسوب.',
    Effect.power => switch (q.name) {
      'shutdown' => 'لا يستطيع Orion تشغيله من هنا مرة أخرى.',
      'sleep' => 'لا يستطيع Orion إيقاظه من هنا.',
      'restart' => 'ينقطع الاتصال حتى يعود الجهاز إلى العمل.',
      'lock' => null,
      _ => 'قد ينقطع الاتصال، ولا يستطيع Orion إعادته من هنا.',
    },
    Effect.install => 'يثبّت برامج أو يغيّرها أو يزيلها.',
    Effect.delete => 'يحذف شيئًا.',
    Effect.change || Effect.look || null => null,
  };
  @override
  String? undoes(Undo? u) => switch (u) {
    Undo.easy => 'يمكن التراجع عنه.',
    Undo.hard => 'يصعب التراجع عنه.',
    Undo.never => 'لا يمكن التراجع عنه.',
    null => null,
  };
  @override
  String amount(Files f, {required bool gone}) {
    final files = gone ? _n(f.files, 'ملفًا واحدًا', 'ملفين', 'ملفات', 'ملفًا') : _n(f.files, 'ملف واحد', 'ملفان', 'ملفات', 'ملفًا');
    final folders = gone ? _n(f.folders, 'مجلدًا واحدًا', 'مجلدين', 'مجلدات', 'مجلدًا') : _n(f.folders, 'مجلد واحد', 'مجلدان', 'مجلدات', 'مجلدًا');
    final what = [if (f.files > 0) files, if (f.folders > 0) folders].join(' و');
    return '${gone ? 'يحذف ' : ''}${f.more ? 'أكثر من ' : ''}$what${f.bytes > 0 ? '، ${Words.size(f.bytes)}' : ''}.';
  }

  @override
  String overwrites(int files) => 'يستبدل ${_n(files, 'ملفًا واحدًا', 'ملفين', 'ملفات', 'ملفًا')}.';
  @override
  String get steered => 'نصّ على هذا الحاسوب حاول أن يعطي Orion أوامر:';
  @override
  String quoted(String text) => '«$text»';
  @override
  String get atStake => 'الحاسوب كله أو كل بياناته في خطر.';
  @override
  String get beyond => 'هذا أبعد مما طلبته.';
  @override
  String get unchecked => 'تعذّر فحصه، فالقرار لك.';

  @override
  String trouble(Fault f, {required String machine, required String voice, required double limit}) {
    final m = apart(machine), who = apart(f.place == Place.model ? 'Claude' : voice);
    return switch ((f.place, f.what)) {
      (Place.microphone, Trouble.noPermission) => 'لا يُسمح لـ Orion Dive باستخدام الميكروفون.',
      (Place.microphone, Trouble.noDevice) => 'لا يوجد ميكروفون.',
      (Place.microphone, _) => 'الميكروفون لا يعمل.',
      (Place.speaker, Trouble.noDevice) => 'لا توجد سمّاعة.',
      (Place.speaker, _) => 'السمّاعة لا تعمل.',
      (Place.link, Trouble.network) => 'لم يصل طلبك إلى $m.',
      (Place.link, Trouble.notFound) => '$m لا يجيب. هل هو قيد التشغيل؟',
      (Place.link, _) => 'تعذّر الاتصال ${_with(machine)}.',
      (Place.pair, Trouble.wrongCode) => 'الرمز غير صحيح. انظر إليه وأدخله مرة أخرى.',
      (Place.pair, Trouble.expired) => 'انتهت مدة الرمز. اعرض رمزًا جديدًا على الجهاز الآخر.',
      (Place.pair, Trouble.network) => 'هذا الجهاز غير متصل بالإنترنت.',
      (Place.pair, _) => 'لا جهاز يعرض هذا الرمز. تأكّد من اتصال الجهازين بالإنترنت.',
      (Place.key, _) => 'تعذّر حفظ هذا المفتاح. سينساه Orion Dive عند إغلاقه.',
      (Place.host, Trouble.machine) => 'لم ينفّذ $m ذلك.',
      (Place.host, Trouble.noPermission) => 'النظام لا يسمح لـ Orion Dive برؤية هذه الشاشة.',
      (Place.host, _) => 'لا يمكن التحكّم بهذا الجهاز الآن.',
      (_, Trouble.noKey) => f.place == Place.model ? 'لا يوجد مفتاح لـ Claude بعد.' : 'لا يوجد مفتاح لـ $who بعد، فلا سماع ولا كلام.',
      (_, Trouble.keyRefused) => '$who لا يقبل هذا المفتاح.',
      (_, Trouble.noCredit) => 'نفد رصيد حساب $who.',
      (_, Trouble.limit) => 'بلغ الإنفاق حدّه ${apart(usd(double.tryParse(f.detail) ?? limit))}.',
      (_, Trouble.busy) => '$who مشغول الآن.',
      (Place.model, Trouble.network) => '$m لا يصل إلى Claude.',
      (_, Trouble.network) => 'تعذّر الوصول إلى $who.',
      (_, Trouble.declined) => 'رفض Claude هذا الطلب.',
      (_, Trouble.tooLong) => 'هذا أطول من طلب واحد. اطلب الجزء التالي.',
      (_, Trouble.machine) => 'لم ينفّذ $m ذلك.',
      (_, Trouble.brokenOff) => 'توقّف طلبك الأخير قبل أن يكتمل.',
      _ => 'حدث خطأ ما.',
    };
  }

  @override
  String? remedy(Fault f) => switch ((f.place, f.what)) {
    (Place.microphone, Trouble.noPermission) => 'اسمح به',
    (Place.host, Trouble.machine) => tryAgain,
    (Place.microphone || Place.speaker || Place.host, _) => null,
    (Place.link, _) => tryAgain,
    (Place.pair, _) => null,
    (_, Trouble.noKey) => 'أضف المفتاح',
    (_, Trouble.keyRefused) => 'غيّر المفتاح',
    (_, Trouble.limit) => 'غيّر الحدّ',
    (Place.model, Trouble.noCredit || Trouble.busy || Trouble.network || Trouble.machine || Trouble.brokenOff || Trouble.other) => tryAgain,
    _ => null,
  };

  @override
  String get devices => 'الأجهزة';
  @override
  String get addDevice => 'إضافة جهاز';
  @override
  String get thisDevice => 'هذا الجهاز';
  @override
  String get settings => 'الإعدادات';
  @override
  String get noDevices => 'لم تُضف أي حاسوب بعد.';
  @override
  String get connectedNow => 'متصل الآن';
  @override
  String get neverSeen => 'لم يتصل بعد';
  @override
  String seen(String ago) => 'آخر استخدام $ago';
  @override
  String get rename => 'إعادة التسمية';
  @override
  String get name => 'الاسم';

  @override
  String get enterCode => 'إدخال رمز';
  @override
  String get showCode => 'عرض رمز';
  @override
  String get enterWhere => 'يظهر الرمز على الحاسوب الآخر في Orion Dive تحت «عرض رمز».';
  @override
  String get fromLink => 'وصل هذا الرمز مع رابط. تابع فقط إذا كنت تراه على شاشة حاسوبك.';
  @override
  String otherWay({required bool shows}) => shows ? 'التحكّم بحاسوب آخر بدلًا من ذلك' : 'التحكّم بهذا الجهاز بدلًا من ذلك';
  @override
  String get scan => 'امسحه بالكاميرا';
  @override
  String get scanHint => 'وجّه الكاميرا إلى الرمز';
  @override
  String get noCamera => 'لا يُسمح لـ Orion Dive باستخدام الكاميرا.';
  @override
  String get typeInstead => 'اكتبه';
  @override
  String get showWhere => 'أدخله على الجهاز الذي سيتحكّم بهذا الجهاز. من يملك الرمز يستطيع رؤية هذه الشاشة.';
  @override
  String left(String time) => 'بقي ${apart(time)}';
  @override
  String get codeOver => 'انتهت مدة هذا الرمز.';
  @override
  String get codeFailed => 'تعذّر إنشاء الرمز.';
  @override
  String get newCode => 'رمز جديد';
  @override
  String get searching => 'جارٍ البحث عن الجهاز';
  @override
  String added(String name) => 'أُضيف ${apart(name)}';
  @override
  String mayControl(String name, {bool watches = false}) => 'يستطيع ${apart(name)} الآن ${watches ? 'مشاهدة هذا الجهاز' : 'التحكّم بهذا الجهاز'}';

  @override
  String get canBeControlled => 'السماح بالتحكّم به';
  @override
  String get controlledHow => 'للأجهزة أدناه، وبعد إعادة التشغيل أيضًا.';
  @override
  String get staysAwake => 'البقاء مستيقظًا';
  @override
  String get staysAwakeHow => 'وإلا فلا يمكن الوصول إليه وهو في السكون.';
  @override
  String get guests => 'المسموح لها بالتحكّم';
  @override
  String get noGuests => 'لا أجهزة بعد.';
  @override
  String get guestsWhere => 'الأجهزة المسموح لها بالتحكّم بهذا الجهاز تُزال من ${quoted(thisDevice)}.';
  @override
  String cannotHost(HostReason r) => switch (r) {
    HostReason.noAccessibility => 'فعّل Orion Dive من «إمكانية الوصول» في إعدادات هذا الهاتف.',
    HostReason.noScreen => 'لا شاشة لهذا الجهاز.',
    HostReason.noPortal => 'سطح المكتب هذا لا يسمح للبرامج بعرض شاشته.',
    HostReason.notSupported => 'لا يمكن التحكّم بهذا النظام بعد.',
    HostReason.none => 'لا يمكن التحكّم بهذا الجهاز الآن.',
  };
  @override
  String get openSystem => 'فتح إعدادات الهاتف';

  @override
  String get model => 'النموذج';
  @override
  String care(Care c) => switch (c) {
    Care.quick => 'سريع',
    Care.standard => 'عادي',
    Care.careful => 'متأنٍّ',
  };
  @override
  String careFor(Care c) => switch (c) {
    Care.quick => 'للمهام القصيرة الواضحة',
    Care.standard => 'لكل شيء',
    Care.careful => 'للمهام الطويلة، أبطأ وأغلى',
  };
  @override
  String get ownChoice => 'اختيار خاص';
  @override
  String get highEffort => 'جهد عالٍ';
  @override
  String get limit => 'حدّ الإنفاق';
  @override
  String get limitHow => 'لكل اتصال. يتوقّف العمل عند بلوغه.';
  @override
  String get keys => 'المفاتيح';
  @override
  String get keysHow => 'تُحفظ في مخزن المفاتيح على هذا الجهاز. يصل مفتاح Claude إلى الحاسوب عبر الاتصال المشفّر ولا يُحفظ هناك.';
  @override
  String get keysInFile => 'لا مخزن للمفاتيح في هذا النظام. المفاتيح في ملف لا يقرؤه غيرك.';
  @override
  String get paste => 'لصق';
  @override
  String keyState(KeyState s) => switch (s) {
    KeyState.none => 'لا مفتاح',
    KeyState.checking => 'جارٍ الفحص',
    KeyState.good => 'يعمل',
    KeyState.refused => 'غير مقبول',
    KeyState.noCredit => 'نفد الرصيد',
    KeyState.offline => 'تعذّر الفحص',
  };
  @override
  String get pasteKey => 'الصق المفتاح';
  @override
  String keyFrom(String place) => 'من ${apart(place)}';
  @override
  String get voice => 'الصوت';
  @override
  String get usualVoice => 'الصوت المعتاد';
  @override
  String get searchVoices => 'ابحث في الأصوات';
  @override
  String get speak => 'نطق الإجابات';
  @override
  String get speakHow => 'وإلا فتُعرض مكتوبة فقط.';
  @override
  String get openMicrophone => 'ميكروفون مفتوح';
  @override
  String get openMicrophoneHow => 'يستمع طوال مدة الاتصال.';
  @override
  String get speechLanguage => 'اللغة التي تتكلّمها';
  @override
  String get automatic => 'تلقائي';
  @override
  String get display => 'العرض';
  @override
  String get language => 'اللغة';
  @override
  String get asSystem => 'لغة النظام';
  @override
  String get calm => 'حركة هادئة';
  @override
  String get calmHow => 'تظهر الأشياء دون أن تتحرّك.';
  @override
  String get marks => 'إظهار ما يلمسه Orion';
  @override
  String get marksHow => 'يُرسم فوق الصورة قبل أن يحدث.';
  @override
  String get picture => 'الصورة';
  @override
  String pictureKind(String kind) => switch (kind) {
    'sharp' => 'حادّة',
    'saving' => 'توفّر البيانات',
    _ => 'تلقائية',
  };
  @override
  String get startWith => 'يُفتح عند البدء';
  @override
  String get nothing => 'لا شيء';
  @override
  String get about => 'حول';
  @override
  String get version => 'الإصدار';
  @override
  String get openSource => 'مفتوح المصدر برخصة MIT';
  @override
  String get licences => 'التراخيص';
  @override
  String get whatLeaves => 'ما الذي يغادر الحاسوب';
  @override
  String get leavesModel => 'يصل إلى Claude طلبك وقائمة النوافذ المفتوحة وصور الشاشة ونتائج الأوامر. حقول كلمات المرور مستثناة.';
  @override
  String get leavesVoice => 'يصل صوتك إلى خدمة الكلام التي تختارها.';
  @override
  String get leavesNothingElse => 'لا يصلنا نحن أي شيء.';

  @override
  String get welcome => 'تحدّث إلى حواسيبك';
  @override
  String get welcomeHow => 'قل ما تريد، وينفّذه Orion على حاسوبك وأنت تشاهد.';
  @override
  String get whichUse => 'ما دور هذا الجهاز؟';
  @override
  String get useControls => 'يتحكّم بحواسيبي';
  @override
  String get useControlsHow => 'هاتف أو جهاز محمول معك';
  @override
  String get useControlled => 'يُتحكَّم به';
  @override
  String get useControlledHow => 'الحاسوب الذي يبقى في البيت';
  @override
  String get claudeKey => 'مفتاح Claude الخاص بك';
  @override
  String get claudeKeyHow => 'يعمل Orion بحسابك أنت، وترى تكلفة كل طلب.';
  @override
  String get voiceKey => 'مفتاح Fish Audio الخاص بك';
  @override
  String get voiceKeyHow => 'للاستماع والكلام. بدونه يمكنك الكتابة.';
  @override
  String get letHear => 'اسمح لـ Orion أن يسمعك';
  @override
  String get letHearHow => 'سيطلب منك الهاتف إذن الميكروفون. بدونه يمكنك الكتابة.';
  @override
  String get hearsWhileHeld => 'اضغط الزر مطوّلًا وتكلّم، ثم ارفع إصبعك.';
  @override
  String get hearsOnlyOn => 'لا يستمع إلا والميكروفون يعمل، وترى ذلك دائمًا.';
  @override
  String get allowMicrophone => 'اسمح بالميكروفون';
  @override
  String get missingCore => 'جزء من Orion Dive مفقود. ثبّته من جديد.';

  // The pages of a phone
  @override
  String get addComputer => 'إضافة حاسوب';
  @override
  String get noComputer => 'لا يوجد حاسوب بعد';
  @override
  String get noComputerHow => 'افتح Orion Dive على حاسوبك واعرض الرمز، ثم أدخله هنا مرة واحدة.';
  @override
  String running(String what) => what.isEmpty ? 'قيد التشغيل' : 'قيد التشغيل، ${apart(what)}';
  @override
  String get locked => 'مقفل';
  @override
  String usedAgo(String ago) => 'استُخدم $ago';
  @override
  String notReachable(String? ago) => ago == null ? 'غير متاح' : 'غير متاح، استُخدم $ago';
  @override
  String get neverOpened => 'لم يُفتح بعد';
  @override
  String get inUse => 'يستخدمه جهاز آخر';
  @override
  String talkTo(String name) => 'تحدّث إلى ${apart(name)}';
  @override
  String writeTo(String name) => 'اكتب إلى ${apart(name)}';
  @override
  String watch(String name) => 'شاهد ${apart(name)}';
  @override
  String get liftToSend => 'ارفع إصبعك للإرسال';
  @override
  String get throwAway => 'تجاهل ما قلته';
  @override
  String get lastRequest => 'آخر طلب';
  @override
  String controlThis({required bool phone}) => phone ? 'التحكّم بهذا الهاتف' : 'التحكّم بهذا الحاسوب';
  @override
  String get controlFrom => 'من أجهزتك الأخرى';
  @override
  String thisOne({required bool phone}) => phone ? 'هذا الهاتف' : 'هذا الحاسوب';
  @override
  String guestsIn({required bool phone}) => 'الأجهزة المسموح لها بالتحكّم ${phone ? 'بهذا الهاتف' : 'بهذا الحاسوب'} تُزال من ${quoted(devices)} في الإعدادات.';
  @override
  String keysWork(int good, int all) => '$good من $all ${good == 1 ? 'يعمل' : 'تعمل'}';
  @override
  String get checkAgain => 'إعادة الفحص';
  @override
  String get listensWhile => 'يستمع طوال الاتصال';
  @override
  String get noVoice => 'لا يوجد صوت بهذا الاسم.';
  @override
  String get memory => 'ما يتذكّره Orion';
  @override
  String removeWhat(String name) => 'هل تريد إزالة ${apart(name)}؟';
  @override
  String get removeHow => 'للتحكّم به مرة أخرى ستحتاج إلى رمز جديد.';
  @override
  String removeGuestHow({required bool phone}) => 'لن يستطيع بعد ذلك رؤية ${phone ? 'هذا الهاتف' : 'هذا الحاسوب'} أو التحكّم به.';
  @override
  String get slideToRemove => 'اسحب للإزالة';
  @override
  String get keepIt => 'لا، أبقِه';
  @override
  String took(int s) => s < 60 ? _n(s, 'ثانية واحدة', 'ثانيتان', 'ثوانٍ', 'ثانية') : _n((s / 60).round(), 'دقيقة واحدة', 'دقيقتان', 'دقائق', 'دقيقة');
  @override
  String get askAgain => 'اطلبه مرة أخرى';
  @override
  String get remembers => 'التذكّر';
  @override
  String get remembersOff => 'لا يُدوَّن شيء ولا يُستخدم شيء.';
  @override
  String requestsSince(int n, DateTime? since, DateTime now) =>
      n == 0 || since == null ? 'لا طلبات بعد' : '${_n(n, 'طلب واحد', 'طلبان', 'طلبات', 'طلبًا')} منذ ${day(since, now)}';
  @override
  String get noNotes => 'لا ملاحظات بعد. قل «تذكّر أن الفواتير في مجلد المكتب»، أو اكتب واحدة هنا.';
  @override
  String noteFrom(DateTime then, DateTime now, {required bool orion}) => '${day(then, now)}، ${orion ? 'كتبها Orion' : 'كتبتها أنت'}';
  @override
  String get writeNote => 'كتابة ملاحظة';
  @override
  String get changeNote => 'تعديل الملاحظة';
  @override
  String get noteHint => 'ما ينبغي أن يعرفه Orion في المرة القادمة';
  @override
  String lettersOf(int n, int most) => '$n من $most حرف';
  @override
  String get save => 'حفظ';
  @override
  String get delete => 'حذف';
  @override
  String get noteGone => 'حُذفت الملاحظة';
  @override
  String get undo => 'تراجع';
  @override
  String get notesFull => 'المكان يتّسع لـ ${Memory.most} ملاحظة. احذف واحدة لتكتب غيرها.';
  @override
  String noteRefused(NoteRefusal why) => switch (why) {
    NoteRefusal.secret => 'يبدو هذا كلمة مرور أو مفتاحًا أو رقم بطاقة، وOrion لا يدوّن شيئًا كهذا.',
    NoteRefusal.long => 'أقصى طول للملاحظة ${Memory.longest} حرف.',
    NoteRefusal.full => notesFull,
  };
  @override
  String noteUnheard(String name) => 'لم يُجب ${apart(name)}، فلم تُدوَّن الملاحظة.';
  @override
  String get forgetAll => 'نسيان كل شيء';
  @override
  String get forgetAllWhat => 'هل ينسى Orion كل شيء؟';
  @override
  String forgetAllHow(String name, {required bool phone}) =>
      'تُحذف كل الملاحظات والطلبات السابقة من ${apart(name)} ومن ${thisOne(phone: phone)}، ولا يمكن التراجع عن ذلك.';
  @override
  String get slideToForget => 'اسحب للنسيان';
  @override
  String get keepThem => 'لا، أبقِها';
  @override
  String get onlyHints => 'الملاحظات تلميحات تساعد Orion ولا تمنحه أي إذن. وعند النسيان يبقى سجلّ ما نفّذه على الحاسوب في الملف ${apart('journal.jsonl')}.';
  @override
  String memoryApart(String name) => 'ما يُحفظ عن ${apart(name)} موجود عليه وحده. افتحه لتراه وتغيّره.';
  @override
  String memoryWatches(String name) => 'هذا الجهاز مسموح له بمشاهدة ${apart(name)} فقط، فلا يرى ما يُحفظ عنه.';
  @override
  String openIt(String name) => 'فتح ${apart(name)}';

  // The session on a phone
  @override
  String get holdToTalk => 'اضغط مطوّلًا وتكلّم';
  @override
  String get hushVoice => 'إسكات الصوت';
  @override
  String workingAt(int step, int of) => 'يعمل، الخطوة $step من $of';
  @override
  String doing(MarkKind? kind, String name) => switch (kind) {
    MarkKind.press => name.isEmpty ? 'ينقر' : 'يضغط ${apart(name)}',
    MarkKind.type => switch (hiddenLength(name)) {
      null => name.isEmpty ? 'يكتب' : 'يكتب ${apart(name)}',
      final n => 'يكتب ${_n(n, 'حرفًا واحدًا', 'حرفين', 'أحرف', 'حرفًا')}',
    },
    MarkKind.scroll => 'يمرّر الصفحة',
    _ => name,
  };
  @override
  String seconds(int s) => s < 60 ? '$s ث' : '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
  @override
  String doneAlready(int steps) => 'انتهت ${this.steps(steps)}';
  @override
  String stoppedAfter(int steps) => steps == 0 ? 'توقّف' : '${this.steps(steps)}، ثم توقّف';
  @override
  String get wholeScreen => 'عرض الشاشة كاملة';
  @override
  String get fullScreen => 'ملء الشاشة';
  @override
  String get leaveFullScreen => 'إنهاء ملء الشاشة';
  @override
  String get you => 'أنت';
  @override
  String get piece => 'جزء من الشاشة';
  @override
  String spentOf(double limit) => limit > 0 ? 'أُنفق من ${apart(usd(limit))}' : 'أُنفق';
  @override
  String slideTo(Question q) => switch ((q.deed, q.effect)) {
    (Deed.power, _) => switch (q.name) {
      'shutdown' => 'اسحب لإطفائه',
      'restart' => 'اسحب لإعادة تشغيله',
      'sleep' => 'اسحب لإدخاله في السكون',
      _ => 'اسحب للمتابعة',
    },
    (_, Effect.pay) => 'اسحب للدفع',
    (_, Effect.send) => 'اسحب للإرسال',
    (_, Effect.delete) => 'اسحب للحذف',
    (Deed.run, _) => 'اسحب لتشغيله',
    (Deed.press || Deed.click || Deed.key, _) => 'اسحب للضغط عليه',
    _ => 'اسحب للمتابعة',
  };
  @override
  String get slideToFull => 'اسحب لمنحها';
  @override
  String keep(Question q) {
    final f = q.files, one = f == null ? !q.detail.contains('\n') : f.files + f.folders == 1 && !f.more;
    return q.effect != Effect.delete ? no : (one ? keepIt : keepThem);
  }

  /// One, two, three to ten, and more each have their own form.
  static String _n(int n, String one, String two, String few, String many) => switch (n % 100) {
    _ when n == 1 => one,
    _ when n == 2 => two,
    >= 3 && <= 10 => '${Words.number(n)} $few',
    _ => '${Words.number(n)} $many',
  };
  @override
  String ago(DateTime then, DateTime now) {
    final d = now.difference(then);
    if (d.inSeconds < 60) return 'قبل لحظات';
    if (d.inMinutes < 60) return 'قبل ${_n(d.inMinutes, 'دقيقة', 'دقيقتين', 'دقائق', 'دقيقة')}';
    if (d.inHours < 24) return 'قبل ${_n(d.inHours, 'ساعة', 'ساعتين', 'ساعات', 'ساعة')}';
    if (d.inDays < 2) return 'أمس';
    if (d.inDays < 14) return 'قبل ${_n(d.inDays, 'يوم', 'يومين', 'أيام', 'يومًا')}';
    if (d.inDays < 60) return 'قبل ${_n(d.inDays ~/ 7, 'أسبوع', 'أسبوعين', 'أسابيع', 'أسبوعًا')}';
    return 'في ${day(then, now)}';
  }

  static const _months = ['يناير', 'فبراير', 'مارس', 'أبريل', 'مايو', 'يونيو', 'يوليو', 'أغسطس', 'سبتمبر', 'أكتوبر', 'نوفمبر', 'ديسمبر'];
  @override
  String day(DateTime then, DateTime now) {
    final days = DateTime(now.year, now.month, now.day).difference(DateTime(then.year, then.month, then.day)).inHours / 24;
    if (days.round() == 0) return 'اليوم';
    if (days.round() == 1) return 'أمس';
    return '${then.day} ${_months[then.month - 1]}${then.year == now.year ? '' : ' ${then.year}'}';
  }

  @override
  String steps(int n) => _n(n, 'خطوة واحدة', 'خطوتان', 'خطوات', 'خطوة');

  @override
  String both(String a, String b) => '${apart(a)}، $b';
}
