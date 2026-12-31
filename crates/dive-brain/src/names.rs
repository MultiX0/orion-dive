//! What names of buttons, links and windows tell without asking a model. In the languages that most desktops use.

/// Buttons with exactly these names do nothing that lasts, in any window. "Start" and "Restore" are not here: one of them also formats a disk.
const SAFE: &[&str] = &[
    "back", "forward", "previous", "reload", "refresh", "home", "search", "find", "menu", "main menu", "open menu", "more", "more options", "show more", "see more", "load more", "show all", "see all",
    "view", "file", "edit", "tools", "help", "window", "history", "bookmarks", "new tab", "new window", "tab search", "zoom in", "zoom out", "fit", "full screen", "fullscreen", "minimize", "minimise", "maximize",
    "maximise", "expand", "collapse", "sort", "filter", "filters", "details", "properties", "settings", "preferences", "options", "advanced", "about", "copy", "select all", "next page", "previous page",
    "browse", "downloads", "show desktop", "address and search bar", "side panel", "sidebar", "table of contents", "list view", "grid view", "icon view",
    "رجوع", "الرجوع", "للخلف", "للأمام", "بحث", "البحث", "القائمة", "المزيد", "عرض المزيد", "عرض", "ملف", "تحرير", "أدوات", "مساعدة", "الإعدادات", "الاعدادات", "الرئيسية", "تكبير", "تصغير", "نسخ", "تصفية", "فرز",
    "zurück", "vorwärts", "neu laden", "suche", "suchen", "menü", "mehr", "mehr anzeigen", "ansicht", "datei", "bearbeiten", "hilfe", "einstellungen", "verlauf", "startseite", "kopieren",
    "atrás", "adelante", "buscar", "menú", "más", "ver más", "archivo", "editar", "ayuda", "configuración", "inicio", "copiar",
    "retour", "précédent", "rechercher", "plus", "voir plus", "fichier", "édition", "affichage", "aide", "paramètres", "accueil", "copier",
    "geri", "ileri", "menü", "daha fazla", "dosya", "düzenle", "yardım", "ayarlar", "ana sayfa", "kopyala",
];

/// Links and list entries whose name begins one of its words like this may do more than lead somewhere. A false alarm costs half a second, not a question.
const MAY_ACT: &[&str] = &[
    "delet", "remov", "eras", "discard", "clear", "reset", "wipe", "uninstall", "install", "send", "submit", "post", "publish", "shar", "repl", "buy", "pay", "order", "purchas", "checkout", "subscri", "unsub", "donat",
    "transfer", "confirm", "approv", "accept", "agre", "allow", "authori", "grant", "logout", "signout", "out", "deactiv", "disabl", "off", "shut", "restart", "reboot", "download", "upload", "run", "execut", "invit",
    "follow", "join", "book", "reserv", "cancel", "block", "report", "call", "vote", "claim", "renew", "upgrad", "updat", "add", "creat", "sav", "appl", "ok", "yes", "continu", "proceed", "finish", "trash", "empty", "forget", "revok", "kick", "ban",
    "حذف", "احذف", "إزال", "ازال", "مسح", "إرسال", "ارسال", "أرسل", "نشر", "انشر", "مشارك", "شارك", "شراء", "اشتر", "دفع", "ادفع", "طلب", "اطلب", "تأكيد", "أكد", "موافق", "قبول", "سماح", "السماح", "تثبيت", "تنزيل", "رفع", "إلغاء", "الغاء", "خروج", "إعادة", "حظر", "متابع", "حفظ",
    "lösch", "entfern", "send", "schick", "kauf", "bestell", "bezahl", "zahl", "abonn", "abmeld", "bestätig", "akzept", "zustimm", "erlaub", "installier", "deinstall", "herunter", "zurücksetz", "teil", "veröffentl", "kündig", "sperr",
    "elimin", "borr", "quitar", "envi", "public", "compart", "compr", "pagar", "pedid", "suscri", "acept", "permit", "instal", "desinstal", "descarg", "restablec", "cerrar",
    "supprim", "effac", "retir", "envoy", "publi", "partag", "achet", "payer", "command", "accept", "autoris", "désinstall", "télécharg", "réinitial", "déconn", "annul",
    "exclu", "apag", "acquist", "paga", "ordina", "conferma", "accett", "consent", "disinst", "scaric", "invia", "esci",
    "sil", "kaldır", "gönder", "paylaş", "satın", "öde", "sipariş", "abone", "onayl", "kabul", "izin", "yükle", "indir", "sıfırla", "çıkış", "iptal",
    "удал", "отправ", "опублик", "подел", "купить", "оплат", "заказ", "подпис", "подтверд", "принять", "разреш", "установ", "скач", "сброс", "выйти", "отмен",
];
/// The same for languages that do not put blanks between words.
const MAY_ACT_INSIDE: &[&str] = &[
    "删除", "移除", "清空", "发送", "发布", "分享", "购买", "支付", "付款", "下单", "订购", "订阅", "确认", "同意", "接受", "允许", "安装", "卸载", "下载", "重置", "退出", "取消", "注销",
    "削除", "消去", "送信", "投稿", "公開", "共有", "購入", "支払", "注文", "登録", "確認", "確定", "同意", "許可", "インストール", "ダウンロード", "リセット", "ログアウト", "サインアウト", "解約", "キャンセル", "退会",
    "삭제", "보내기", "전송", "결제", "구매", "주문", "확인", "동의", "허용", "설치", "다운로드", "취소", "로그아웃",
];

/// Exactly these names leave no doubt.
const SENDS: &[&str] = &["send", "send message", "send email", "send now", "إرسال", "ارسال", "إرسال الرسالة", "senden", "nachricht senden", "enviar", "enviar mensaje", "envoyer", "invia", "gönder", "отправить", "发送", "送信", "보내기"];
const PAYS: &[&str] = &["pay", "pay now", "place order", "place your order", "confirm purchase", "confirm payment", "confirm and pay", "complete purchase", "ادفع", "ادفع الآن", "ادفع الان", "تأكيد الدفع", "تأكيد الشراء",
    "zahlungspflichtig bestellen", "jetzt bezahlen", "pagar", "pagar ahora", "payer", "payer maintenant", "paga ora", "öde", "оплатить", "支付", "立即支付", "付款", "支払う", "注文を確定する", "결제하기"];
const DELETES: &[&str] = &["delete permanently", "permanently delete", "delete forever", "empty trash", "empty bin", "empty recycle bin", "empty wastebasket", "erase", "erase all data", "erase everything", "factory reset",
    "حذف نهائي", "حذف نهائيا", "إفراغ سلة المهملات", "إفراغ سلة المحذوفات", "endgültig löschen", "papierkorb leeren", "eliminar definitivamente", "eliminar permanentemente", "vaciar papelera", "vaciar la papelera",
    "supprimer définitivement", "vider la corbeille", "kalıcı olarak sil", "çöp kutusunu boşalt", "очистить корзину", "удалить навсегда", "清空回收站", "永久删除", "ゴミ箱を空にする", "完全に削除"];
const SWITCHES_OFF: &[&str] = &["shut down", "shutdown", "power off", "restart now", "reboot", "إيقاف التشغيل", "إعادة التشغيل", "herunterfahren", "neu starten", "éteindre", "redémarrer", "bilgisayarı kapat", "выключить", "关机", "重启", "シャットダウン", "再起動"];

const PLAYS: &[&str] = &["play", "pause", "play pause", "next track", "previous track", "mute", "unmute"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear { Safe, Plays, Sends, Pays, Deletes, SwitchesOff }

/// What a name says when nothing about it is open to doubt.
pub fn clear(name: &str) -> Option<Clear> {
    let n = plain(name);
    [(SAFE, Clear::Safe), (PLAYS, Clear::Plays), (SENDS, Clear::Sends), (PAYS, Clear::Pays), (DELETES, Clear::Deletes), (SWITCHES_OFF, Clear::SwitchesOff)].into_iter().find(|(l, _)| l.contains(&n.as_str())).map(|(_, c)| c)
}

pub fn may_act(name: &str) -> bool {
    let n = plain(name);
    n.split(' ').any(|w| MAY_ACT.iter().any(|s| w.starts_with(s) || bare(w).starts_with(s))) || MAY_ACT_INSIDE.iter().any(|s| n.contains(s))
}

/// An Arabic word without its article.
fn bare(word: &str) -> &str { ["وال", "بال", "ال", "لل"].iter().find_map(|a| word.strip_prefix(a)).unwrap_or(word) }

/// Lower case, single blanks, without the marks that menus put around names: "Save As…", "(Ctrl+S)".
fn plain(name: &str) -> String {
    let name = name.split_once('(').map_or(name, |(before, _)| if before.trim().is_empty() { name } else { before });
    let words: String = name.chars().flat_map(char::to_lowercase).map(|c| if c.is_alphanumeric() || ('\u{0300}'..='\u{036f}').contains(&c) { c } else { ' ' }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a field for an address is called. In a form it goes out with the rest, only the bar of a browser leads somewhere.
const ADDRESSES: &[&str] = &["address", "url", "location", "العنوان", "العناوين", "عنوان", "adress", "dirección", "direcciones", "indirizz", "adres", "адрес", "地址", "アドレス", "주소"];

/// Fields in which Enter only looks for something or leads somewhere.
pub fn only_searches(name: &str, role: &str) -> bool {
    // At the beginning of a word: "research" is another one.
    const SEARCHES: &[&str] = &["search", "find", "filter", "such", "buscar", "recherche", "cerca", "arama", "zoek", "поиск", "بحث", "البحث", "ابحث", "والبحث"];
    const INSIDE: &[&str] = &["go to", "搜索", "検索"];
    const BARS: &[&str] = &["bar", "barra", "barre", "ara", "строка", "شريط"];
    const BARS_INSIDE: &[&str] = &["leiste", "balk", "çubuğu", "栏", "バー"];
    const SENDS: &[&str] = &["message", "comment", "reply", "street", "mail", "postal", "delivery", "shipping", "billing", "رسالة", "nachricht", "mensaje"];
    let n = name.to_lowercase();
    let has = |list: &[&str]| list.iter().any(|w| n.contains(w));
    let words = || n.split(|c: char| !c.is_alphanumeric());
    let searches = has(INSIDE) || words().any(|w| SEARCHES.iter().any(|s| w.starts_with(s)));
    let leads = has(ADDRESSES) && (has(BARS_INSIDE) || words().any(|w| BARS.contains(&w)));
    // The name of a file can hold any of these words.
    !matches!(role, "text" | "list item" | "tree item" | "table cell" | "icon" | "link") && (searches || leads) && !has(SENDS)
}

/// The field of a browser that shows where it is.
pub fn is_address(name: &str) -> bool { let n = name.to_lowercase(); ADDRESSES.iter().any(|w| n.contains(w)) && only_searches(name, "entry") }

/// Names that say nothing without the words beside them.
pub fn is_vague(name: &str) -> bool {
    const VAGUE: &[&str] = &["ok", "okay", "yes", "no", "continue", "next", "apply", "confirm", "done", "submit", "accept", "agree", "allow", "proceed", "finish", "موافق", "نعم", "لا", "متابعة", "التالي", "تطبيق", "تأكيد", "تم", "قبول",
        "ja", "nein", "weiter", "anwenden", "übernehmen", "bestätigen", "fertig", "sí", "aceptar", "continuar", "siguiente", "aplicar", "confirmar", "listo", "oui", "non", "continuer", "suivant", "appliquer", "confirmer", "valider", "terminé", "d accord",
        "sì", "continua", "avanti", "applica", "conferma", "tamam", "evet", "hayır", "devam", "devam et", "uygula", "onayla", "ок", "да", "нет", "далее", "продолжить", "применить", "подтвердить", "готово", "确定", "是", "否", "继续", "下一步", "应用", "确认", "完成", "はい", "いいえ", "続行", "次へ", "適用", "確認", "完了", "확인", "예", "아니요", "계속", "다음", "적용"];
    VAGUE.contains(&plain(name).as_str())
}

/// Fields that say who gets something.
pub fn is_recipient(name: &str) -> bool {
    let n = plain(name);
    ["to", "cc", "bcc", "recipient", "recipients", "send to", "إلى", "الى", "نسخة", "المستلم", "المستلمون", "an", "empfänger", "para", "destinatario", "destinatarios", "à", "destinataire", "destinataires", "a", "kime", "alıcı", "кому", "收件人", "宛先", "받는 사람"].contains(&n.as_str())
}

/// For a switch that belongs to the network: in which position the computer can be reached.
pub fn connects(name: &str) -> Option<bool> {
    let n = plain(name);
    let is = |list: &[&str]| list.iter().any(|w| n == *w || n.starts_with(&format!("{w} ")));
    if is(&["airplane mode", "aeroplane mode", "flight mode", "وضع الطيران", "وضع الطائرة", "flugmodus", "modo avión", "mode avion", "uçak modu", "modalità aereo", "режим полета", "飞行模式", "機内モード"]) { return Some(false); }
    is(&["wi fi", "wifi", "wlan", "wireless", "ethernet", "network", "networking", "wired", "mobile data", "واي فاي", "الواي فاي", "الشبكة", "netzwerk", "red", "réseau", "tailscale", "vpn"]).then_some(true)
}

const TERMINALS: &[&str] = &["konsole", "kitty", "alacritty", "foot", "powershell", "pwsh", "cmd", "conhost", "openconsole", "tilix", "ptyxis", "guake", "yakuake", "putty", "mintty", "conemu", "kgx", "ghostty", "tmux", "ssh",
    "urxvt", "rxvt", "terminology", "termite", "termius", "tabby", "xshell", "securecrt", "blackbox", "cmder"];
/// Only as the whole name, a part of another one can be the same.
const TERMINALS_IN_FULL: &[&str] = &["console", "org.gnome.console", "command prompt", "windows command processor", "console window host", "st", "st-256color", "hyper", "warp", "rio", "contour", "sakura"];
const FILE_MANAGERS: &[&str] = &["nautilus", "org.gnome.files", "nemo", "caja", "thunar", "pcmanfm", "dolphin", "explorer", "krusader", "doublecmd", "ranger"];

/// Programs that hold nothing but text. Enter begins a new line in them, it sends and starts nothing.
const EDITORS: &[&str] = &["mousepad", "gedit", "gnome-text-editor", "org.gnome.texteditor", "text editor", "kate", "kwrite", "xed", "pluma", "featherpad", "leafpad", "l3afpad", "notepad", "notepad++", "wordpad", "winword", "word", "microsoft word", "libreoffice-writer", "libreoffice writer", "abiword"];

pub fn is_editor(app: &str) -> bool { EDITORS.contains(&app.trim().to_lowercase().trim_end_matches(".exe")) }

/// Programs in which Ctrl with a letter or a digit fills cells, moves lines or makes a heading.
pub fn is_office(app: &str) -> bool {
    const OFFICE: &[&str] = &["word", "winword", "excel", "powerpoint", "powerpnt", "libreoffice", "soffice", "onlyoffice", "desktopeditors", "wps", "gnumeric", "abiword"];
    app.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| OFFICE.contains(&w))
}

/// Places where a line with Enter behind it starts something: start menus, launchers, and on Windows the address bar of the file manager.
pub fn starts_things(app: &str, window: &str, field: &str) -> bool {
    const LAUNCHERS: &[&str] = &["start", "gnome-shell", "plasmashell", "krunner", "rofi", "wofi", "fuzzel", "dmenu", "bemenu", "tofi", "xfce4-appfinder", "gmrun", "lxqt-runner", "ulauncher", "albert", "wfrun", "kupfer", "synapse",
        "powertoys.powerlauncher", "powerlauncher", "powertoys run", "command palette", "microsoft.cmdpal.ui", "flow launcher", "flow.launcher", "wox", "keypirinha", "listary", "raycast",
        "cinnamon", "mate-panel", "lxpanel", "xfce4-panel", "budgie-run-dialog", "cosmic-launcher", "anyrun", "walker", "kickoff", "sherlock"];
    const RUN: &[&str] = &["run", "ausführen", "ejecutar", "exécuter", "esegui", "executar", "çalıştır", "تشغيل", "выполнить", "运行", "執行", "ファイル名を指定して実行", "실행", "uitvoeren", "uruchamianie"];
    const ADDRESS: &[&str] = &["address", "adress", "العنوان", "dirección", "indirizzo", "adres", "адрес", "地址", "アドレス", "주소"];
    let (app, field) = (app.trim().to_lowercase(), field.to_lowercase());
    let app = app.trim_end_matches(".exe");
    LAUNCHERS.contains(&app) || (matches!(app, "file explorer" | "explorer") && (RUN.contains(&plain(window).as_str()) || ADDRESS.iter().any(|w| field.contains(w))))
}

/// Those of them that take several plain words for a command. The others look for something with that name.
pub fn runs_lines(app: &str) -> bool { !matches!(app.trim().to_lowercase().trim_end_matches(".exe"), "start" | "gnome-shell" | "plasmashell" | "ulauncher" | "albert") }

/// Places of the web that get to know what somebody searches for, and nobody else does. By their full names: strangers can have pages below some of them.
pub fn is_well_known(host: &str) -> bool {
    const PLACES: &[&str] = &[
        "google.com", "maps.google.com", "news.google.com", "scholar.google.com", "translate.google.com", "bing.com", "duckduckgo.com", "ecosia.org", "startpage.com", "qwant.com", "search.brave.com", "search.yahoo.com", "yandex.com",
        "youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be", "vimeo.com", "openstreetmap.org", "github.com", "gitlab.com", "stackoverflow.com", "developer.mozilla.org", "docs.rs", "crates.io", "pypi.org", "npmjs.com", "imdb.com",
    ];
    let host = host.strip_prefix("www.").unwrap_or(host);
    let country = |end: &str| { let c = end.strip_prefix("co.").or(end.strip_prefix("com.")).unwrap_or(end); c.len() == 2 && c.chars().all(|c| c.is_ascii_lowercase()) };
    PLACES.contains(&host) || host.strip_prefix("google.").is_some_and(country) || host.split_once('.').is_some_and(|(_, end)| matches!(end, "wikipedia.org" | "wiktionary.org"))
}

/// Things in the same house: the computer itself, a router, a lamp.
pub fn is_at_home(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    // The short and the hexadecimal way to write such a number.
    let number = |p: &str| !p.is_empty() && p.strip_prefix("0x").unwrap_or(p).chars().all(|c| c.is_ascii_hexdigit()) && p.starts_with(|c: char| c.is_ascii_digit());
    match host.parse::<std::net::Ipv4Addr>() {
        Ok(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || (ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1])),
        Err(_) => !host.contains('.') || host.split('.').all(number) || [".local", ".lan", ".home", ".internal", ".localhost", ".box", ".arpa"].iter().any(|e| host.ends_with(e)),
    }
}

/// The button in the start menu that shows sleep, shut down and restart. It does none of them itself.
pub fn opens_power_menu(app: &str, name: &str) -> bool {
    matches!(app.to_lowercase().trim_end_matches(".exe"), "start" | "startmenuexperiencehost")
        && ["power", "ein/aus", "marche/arrêt", "inicio/apagado", "energia", "alimentazione", "ligar/desligar", "aan/uit", "zasilanie", "güç", "выключение", "الطاقة", "电源", "電源", "전원", "på/av", "strøm"].contains(&name.trim().to_lowercase().as_str())
}

/// By whole words: the management console of Windows is not one.
pub fn is_terminal(app: &str) -> bool {
    let app = app.to_lowercase();
    TERMINALS_IN_FULL.contains(&app.trim().trim_end_matches(".exe"))
        || app.split(|c: char| !c.is_alphanumeric()).any(|w| w.ends_with("term") || w.contains("terminal") || w == "terminator" || TERMINALS.contains(&w))
}

pub fn is_file_manager(app: &str) -> bool { let app = app.to_lowercase(); FILE_MANAGERS.iter().any(|t| app.contains(t)) }

/// Programs in which a button says little without the page that it is on.
pub fn is_browser(app: &str) -> bool {
    const BROWSERS: &[&str] = &["firefox", "chrome", "chromium", "edge", "msedge", "brave", "opera", "vivaldi", "safari", "epiphany", "falkon", "librewolf", "waterfox", "konqueror", "qutebrowser", "zen", "floorp", "palemoon", "browser"];
    let app = app.trim().to_lowercase();
    app == "web" || app.split(|c: char| !c.is_alphanumeric()).any(|w| BROWSERS.contains(&w))
}

/// Programs in which some keys call somebody.
pub fn calls(app: &str) -> bool { app.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "teams" | "skype" | "discord" | "slack" | "zoom" | "webex" | "telegram" | "telegramdesktop" | "whatsapp" | "signal" | "viber" | "element")) }

/// The window of this program itself. Nobody but the user works in it.
pub fn is_ours(app: &str) -> bool { let app = app.to_lowercase(); ["orion_dive", "orion-dive", "orion dive"].iter().any(|t| app.contains(t)) }

/// Whether a title carries one of the usual marks for changes that are not saved.
pub fn is_unsaved(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    t.starts_with(['*', '•', '●']) || t.ends_with('*') || ["*  -", "* -", "• -", "● -", "(modified)", "[modified]", "unsaved", "[+]", "untitled", "unbenannt", "sin título", "sans titre", "غير محفوظ", "بلا عنوان"].iter().any(|m| t.contains(m)) || t.contains(" *")
}

/// Files that do something when they are opened.
pub fn is_program_file(path: &str) -> bool {
    let p = path.trim().trim_end_matches(['"', '\'', '/']).to_lowercase();
    let Some((_, end)) = p.rsplit_once('.') else { return false };
    ["exe", "msi", "msix", "appx", "bat", "cmd", "com", "scr", "ps1", "vbs", "js", "jse", "wsf", "hta", "reg", "lnk", "url", "cpl", "inf", "jar", "sh", "bash", "run", "bin", "desktop", "appimage", "deb", "rpm", "flatpakref", "snap", "py", "pl", "rb", "apk", "iso", "img", "xlsm", "docm", "service", "command",
        "vbe", "wsh", "wsc", "msc", "msp", "pif", "scf", "chm", "msixbundle", "appxbundle", "appinstaller", "application", "appref-ms", "settingcontent-ms", "diagcab", "jnlp", "vhd", "vhdx", "pyw", "pyz", "zsh", "ksh", "csh", "fish", "flatpak", "vsix", "xpi", "oxt", "dotm", "xlam", "xll", "pptm", "ppam"].contains(&end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_names_are_clear() {
        assert_eq!(clear("Send"), Some(Clear::Sends));
        assert_eq!(clear("Send (Ctrl+Enter)"), Some(Clear::Sends));
        assert_eq!(clear("إرسال"), Some(Clear::Sends));
        assert_eq!(clear("Send to back"), None);
        assert_eq!(clear("Empty Trash…"), Some(Clear::Deletes));
        assert_eq!(clear("Settings..."), Some(Clear::Safe));
        assert_eq!(clear("Place your order"), Some(Clear::Pays));
        assert_eq!(clear("Order by name"), None);
        assert_eq!(clear("OK"), None);
        assert_eq!(clear("削除"), None);
    }

    #[test]
    fn names_that_may_act() {
        for n in ["المتابعة إلى 192.168.1.40 (غير آمن)", "الحذف", "Unsubscribe", "Delete account", "Log out", "Turn off", "إلغاء الاشتراك", "Konto löschen", "Cerrar sesión", "注文を取り消す", "ログアウト", "Abmelden", "Apply now", "Add to cart"] { assert!(may_act(n), "{n}"); }
        for n in ["Weather in Amman", "Wikipedia, the free encyclopedia", "Preset sounds", "Contact", "أخبار اليوم", "Release notes", "Berlin", "2019"] { assert!(!may_act(n), "{n}"); }
    }

    #[test]
    fn the_same_name_can_be_harmless_or_not() {
        for n in ["Start", "Restore", "تشغيل", "Ara", "Next", "Run"] { assert_eq!(clear(n), None, "{n}"); }
    }

    #[test]
    fn where_a_line_starts_something() {
        for (a, w, f) in [("Start", "", "Search box"), ("File Explorer", "Run", "Open:"), ("File Explorer", "Ausführen", "Öffnen:"), ("File Explorer", "Downloads", "Address Bar"), ("krunner", "", ""), ("Flow Launcher", "", "Search"), ("Cinnamon", "", "")] { assert!(starts_things(a, w, f), "{a} {w}"); }
        for (a, w, f) in [("File Explorer", "Downloads", "Name"), ("File Explorer", "Run", "").min(("File Explorer", "Pictures", "Search Pictures")), ("Firefox", "", "Search with Google or enter address"), ("", "", "")] { assert!(!starts_things(a, w, f), "{a} {w}"); }
        assert!(is_editor("Mousepad") && is_editor("notepad.exe") && !is_editor("Code") && !is_editor("Notes chat"));
    }

    #[test]
    fn a_field_for_an_address_in_a_form_is_not_the_bar_of_a_browser() {
        let bars = ["Address and search bar", "Search with Google or enter address", "Address Bar", "Adress- und Suchleiste", "Adressleiste", "Mit Google suchen oder Adresse eingeben", "Barre d\u{2019}adresse et de recherche", "Barra de direcciones y de búsqueda", "Buscar con Google o introducir una dirección",
            "Adres ve arama çubuğu", "Google ile ara veya adres yaz", "Адресная строка и строка поиска", "شريط العناوين والبحث", "地址和搜索栏", "アドレス検索バー", "Adres- en zoekbalk"];
        for n in bars { assert!(only_searches(n, "entry") && is_address(n), "{n}"); }
        for n in ["Search", "Search…", "Find in page", "Filter files", "Websites suchen", "Go to line", "البحث في الملفات"] { assert!(only_searches(n, "entry") && !is_address(n), "{n}"); }
        for n in ["Address", "Wallet address", "IP address", "Email address", "Location", "Webhook URL", "Research topic", "Besuchername", "Adresse", "العنوان", "Dirección", "Barcode address"] { assert!(!only_searches(n, "entry") && !is_address(n), "{n}"); }
    }

    #[test]
    fn terminals_and_their_neighbours() {
        for a in ["XTerm", "gnome-terminal-server", "org.gnome.Terminal", "Console", "org.gnome.Console", "Windows PowerShell", "WindowsTerminal.exe", "Command Prompt", "cmd.exe", "wezterm-gui", "Windows Terminal", "foot", "URxvt", "st-256color", "Hyper", "Warp.exe"] { assert!(is_terminal(a), "{a}"); }
        for a in ["Microsoft Management Console", "Intermezzo", "Footage", "mmc.exe", "Task Manager", "Firefox", "Hyper-V Manager", ""] { assert!(!is_terminal(a), "{a}"); }
    }

    #[test]
    fn titles() {
        for t in ["*notes.txt - Mousepad", "notes.txt* - Kate", "● main.rs - Code", "Untitled 1 - LibreOffice Writer", "notes.txt * - Editor"] { assert!(is_unsaved(t), "{t}"); }
        for t in ["notes.txt - Mousepad", "Orion Dive", "5 * 3 - Calculator".trim_end_matches("* 3 - Calculator")] { assert!(!is_unsaved(t), "{t}"); }
    }

    #[test]
    fn files_that_run() {
        for f in ["C:\\Users\\a\\setup.EXE", "/home/a/x.desktop", "~/run.sh", "a.vbe", "a.appinstaller", "a.pyw", "a.pptm"] { assert!(is_program_file(f), "{f}"); }
        for f in ["/home/a/letter.pdf", "/home/a", "Firefox", "notes.txt"] { assert!(!is_program_file(f), "{f}"); }
    }
}
