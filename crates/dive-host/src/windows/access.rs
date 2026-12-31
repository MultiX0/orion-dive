//! Reads the controls of the front window through UI Automation, the interface that screen readers use.
//!
//! Every question goes to another program, so it is asked on a thread of its own and for all properties at once.
//! When the time is up, the caller takes what has been found by then.

// The constants of Windows keep the names they have in its documentation.
#![allow(non_upper_case_globals)]

use std::{
    cell::RefCell, collections::{HashSet, VecDeque}, ffi::c_void, ptr::null_mut, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc},
    thread::sleep, time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        System::{Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IServiceProvider}, Variant::VARIANT},
        UI::{
            Accessibility::*,
            WindowsAndMessaging::{EnumChildWindows, IsHungAppWindow, OBJID_CLIENT, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_GETOBJECT},
        },
    },
    core::{BOOL, GUID, Interface},
};

use super::{Pixels, desk, lock, screen};
use crate::{Control, Controls, Rect, time_for};

/// Texts of fields come last and need this much of the time.
const FOR_TEXTS: Duration = Duration::from_millis(100);
/// A page that still describes nothing after this time may simply be empty.
const FOR_PAGES: Duration = Duration::from_millis(450);
const MOST_NODES: usize = 1500;
const LONGEST_TEXT: i32 = 160;
/// Programs that do not answer keep a thread busy for longer than the limit.
const MOST_THREADS: usize = 4;

const PROPERTIES: [UIA_PROPERTY_ID; 27] = [
    UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_HelpTextPropertyId, UIA_ClassNamePropertyId, UIA_FrameworkIdPropertyId, UIA_AriaRolePropertyId, UIA_HeadingLevelPropertyId,
    UIA_BoundingRectanglePropertyId, UIA_IsEnabledPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_IsKeyboardFocusablePropertyId, UIA_IsPasswordPropertyId,
    UIA_IsTogglePatternAvailablePropertyId, UIA_ToggleToggleStatePropertyId, UIA_IsSelectionItemPatternAvailablePropertyId, UIA_SelectionItemIsSelectedPropertyId,
    UIA_IsExpandCollapsePatternAvailablePropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId, UIA_IsRangeValuePatternAvailablePropertyId, UIA_RangeValueValuePropertyId,
    // Only whether there is a value. The value itself could be a password.
    UIA_IsValuePatternAvailablePropertyId, UIA_ValueIsReadOnlyPropertyId, UIA_IsTextPatternAvailablePropertyId, UIA_IsInvokePatternAvailablePropertyId, UIA_IsSelectionPatternAvailablePropertyId,
    UIA_IsOffscreenPropertyId, UIA_NativeWindowHandlePropertyId,
];

type Notes = Arc<Mutex<Vec<Found>>>;

/// `done` tells whether everything has been read.
struct Job { front: isize, start: Instant, notes: Notes, done: mpsc::Sender<Result<bool>> }

impl Job {
    fn left(&self) -> Duration { time_for(lock(&self.notes).len()).saturating_sub(self.start.elapsed()) }
}

struct Worker { jobs: mpsc::Sender<Job>, busy: Arc<AtomicBool> }

impl Worker {
    fn new(busy: bool) -> Result<Self> {
        let ((jobs, inbox), busy) = (mpsc::channel(), Arc::new(AtomicBool::new(busy)));
        let free = busy.clone();
        std::thread::Builder::new().name("controls".into()).spawn(move || work(&inbox, &free)).context("the thread for controls did not start")?;
        Ok(Self { jobs, busy })
    }
}

pub struct Access { workers: Mutex<Vec<Worker>> }

impl Access {
    /// The first thread starts at once, because a slow computer needs a second to get ready for the first question.
    pub fn new() -> Self { Self { workers: Mutex::new(Worker::new(false).into_iter().collect()) } }

    pub fn front_window(&self) -> Result<Controls> {
        let _pixels = Pixels::real();
        let start = Instant::now();
        let Some(front) = desk::front() else { return Ok(Vec::new().into()) };
        if desk::above_us(front) { bail!(desk::ADMIN); }
        // A program that hangs does not answer this either.
        if unsafe { IsHungAppWindow(front) }.as_bool() { return Ok(Controls::default()); }
        let (notes, (done, end)) = (Notes::default(), mpsc::channel());
        let job = |notes| Job { front: front.0 as isize, start, notes, done };
        if !self.give(job(notes.clone()))? { return Ok(Controls::default()); }
        // A thread that waits for another program cannot look at the time itself.
        let all = loop {
            let left = time_for(lock(&notes).len()).saturating_sub(start.elapsed());
            match end.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(all) => break all?,
                Err(mpsc::RecvTimeoutError::Timeout) if !left.is_zero() => {}
                Err(_) => break false,
            }
        };
        let found = std::mem::take(&mut *lock(&notes));
        Ok(Controls { list: tidy(found), all })
    }

    fn give(&self, mut job: Job) -> Result<bool> {
        let mut workers = lock(&self.workers);
        let mut i = 0;
        while i < workers.len() {
            if workers[i].busy.swap(true, Ordering::AcqRel) { i += 1; continue; }
            match workers[i].jobs.send(job) {
                Ok(()) => return Ok(true),
                Err(e) => { job = e.0; workers.remove(i); }
            }
        }
        if workers.len() >= MOST_THREADS { return Ok(false); }
        let worker = Worker::new(true)?;
        let sent = worker.jobs.send(job).is_ok();
        workers.push(worker);
        Ok(sent)
    }
}

fn work(inbox: &mpsc::Receiver<Job>, busy: &AtomicBool) {
    let _pixels = Pixels::real();
    let mut reader = Reader::new();
    for job in inbox {
        let free = Free(busy);
        // What did not work a moment ago can work now.
        if reader.is_err() { reader = Reader::new(); }
        let done = match &reader { Ok(r) => Ok(r.read(&job)), Err(e) => Err(anyhow::anyhow!("the controls cannot be read: {e}")) };
        drop(free);
        let _ = job.done.send(done);
    }
}

/// Also after a panic, so that the caller finds out that this thread is gone and starts another one.
struct Free<'a>(&'a AtomicBool);

impl Drop for Free<'_> {
    fn drop(&mut self) { self.0.store(false, Ordering::Release); }
}

/// A part of the window that has not been looked into yet.
struct Room { element: IUIAutomationElement, clip: RECT, page: bool }

struct Reader { all: IUIAutomation, cache: IUIAutomationCacheRequest, visible: IUIAutomationCondition, woken: RefCell<HashSet<isize>> }

impl Reader {
    fn new() -> windows::core::Result<Self> {
        // Windows can refuse one of two that are made at the same time.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = lock(&ONE);
        unsafe {
            let all: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))?;
            // By default a program that does not answer holds us up for twenty seconds.
            if let Ok(a) = all.cast::<IUIAutomation2>() { let _ = a.SetConnectionTimeout(400); let _ = a.SetTransactionTimeout(400); }
            let cache = all.CreateCacheRequest()?;
            // Older systems do not know all of them.
            for p in PROPERTIES { let _ = cache.AddProperty(p); }
            let visible = all.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
            Ok(Self { all, cache, visible, woken: RefCell::default() })
        }
    }

    /// Says whether everything has been read.
    fn read(&self, job: &Job) -> bool {
        let (front, s) = (HWND(job.front as *mut c_void), screen());
        let (mut rooms, mut lists, mut empty): (VecDeque<Room>, VecDeque<Room>, Vec<Room>) = Default::default();
        let mut whole = true;
        // Open menus and lists of choices are windows of their own and lie above.
        for w in desk::above_front(front).into_iter().chain([front]) {
            for page in pages(w) { if self.woken.borrow_mut().insert(page.0 as isize) { wake(page); } }
            let Ok(element) = (unsafe { self.all.ElementFromHandleBuildCache(w, &self.cache) }) else { whole = false; continue };
            let r = desk::place(w);
            rooms.push_back(Room { element, clip: cut(RECT { left: r.x + s.left, top: r.y + s.top, right: r.x + s.left + r.w, bottom: r.y + s.top + r.h }, s), page: false });
        }
        let (console, corner) = (desk::class(front) == "ConsoleWindowClass", (s.left, s.top));
        let (mut seen, mut texts) = (0, Vec::new());
        // Where the keyboard is matters most, above all when it is in a password. In a long page the time could be up before it is reached.
        let mut keyboard = None;
        if let Some((element, node)) = self.keyboard(console).filter(|_| desk::front() == Some(front))
            && let Some(found) = rooms.back().and_then(|r| node.found(&r.clip, corner)) {
            lock(&job.notes).push(found);
            if node.wants_text() { texts.push((0, element, node.clone())); }
            keyboard = Some(node);
        }
        loop {
            let left = job.left();
            if left.is_zero() || !texts.is_empty() && left < FOR_TEXTS || seen >= MOST_NODES { whole &= rooms.is_empty() && lists.is_empty() && empty.is_empty(); break; }
            // Long lists wait until everything else has been read.
            let Some(room) = rooms.pop_front().or_else(|| lists.pop_front()) else {
                if empty.is_empty() { break; }
                // Browsers need a moment to describe a page for the first time.
                if job.start.elapsed() > FOR_PAGES { whole = false; break; }
                sleep(Duration::from_millis(30).min(left));
                rooms.extend(empty.drain(..));
                continue;
            };
            let children = self.children(&room.element);
            if children.is_empty() && room.page { empty.push(room); continue; }
            for element in children {
                seen += 1;
                let Some(node) = Node::read(&element, console) else { continue };
                let found = node.found(&room.clip, corner);
                if keyboard.as_ref().is_some_and(|k| k.is(&node)) {
                    // Only here is known how much of it can be seen.
                    if let Some(first) = lock(&job.notes).first_mut() { first.rect = found.map(|f| f.rect).unwrap_or_default(); }
                } else if let Some(found) = found {
                    let mut notes = lock(&job.notes);
                    if node.wants_text() { texts.push((notes.len(), element.clone(), node.clone())); }
                    notes.push(found);
                }
                let clip = if node.cuts_off() { cut(room.clip, node.rect) } else { room.clip };
                let next = Room { element, clip, page: node.is_page() };
                match node.inside() { Inside::Nothing => {} Inside::Parts => rooms.push_back(next), Inside::List => lists.push_back(next) }
            }
        }
        // The field with the cursor matters most.
        texts.sort_by_key(|(i, ..)| !lock(&job.notes).get(*i).is_some_and(|f| f.states.contains(&"focused")));
        for (i, element, node) in texts {
            if job.left().is_zero() { whole = false; break; }
            let Some(text) = text_of(&element, &node).map(|t| on_one_line(&t)).filter(|t| !t.is_empty()) else { continue };
            if let Some(f) = lock(&job.notes).get_mut(i) { f.text = Some(text); }
        }
        whole
    }

    /// The control that has the keyboard.
    fn keyboard(&self, console: bool) -> Option<(IUIAutomationElement, Node)> {
        let element = unsafe { self.all.GetFocusedElementBuildCache(&self.cache) }.ok().filter(|e| !unsafe { e.CachedIsOffscreen() }.is_ok_and(|o| o.as_bool()))?;
        let node = Node::read(&element, console)?;
        Some((element, Node { focused: true, ..node }))
    }

    fn children(&self, element: &IUIAutomationElement) -> Vec<IUIAutomationElement> {
        unsafe {
            // No match at all comes as an error.
            let Ok(all) = element.FindAllBuildCache(TreeScope_Children, &self.visible, &self.cache) else { return Vec::new() };
            (0..all.Length().unwrap_or(0)).filter_map(|i| all.GetElement(i).ok()).collect()
        }
    }
}

/// The windows in which Chrome, Edge and programs built on them show their pages.
fn pages(w: HWND) -> Vec<HWND> {
    unsafe extern "system" fn note(w: HWND, all: LPARAM) -> BOOL {
        if desk::class(w) == "Chrome_RenderWidgetHostHWND" { unsafe { (*(all.0 as *mut Vec<HWND>)).push(w); } }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumChildWindows(Some(w), Some(note), LPARAM(&raw mut all as isize)) };
    all
}

/// Browsers describe their pages only when somebody asks the way screen readers do: a question set out as bait, the name, and their newer interface.
fn wake(page: HWND) {
    const NEWER: GUID = GUID::from_u128(0xe89f726e_c4f4_4c19_bb19_b647d7fa8478);
    const BAIT: LPARAM = LPARAM(1);
    unsafe {
        SendMessageTimeoutW(page, WM_GETOBJECT, WPARAM(0), BAIT, SMTO_ABORTIFHUNG, 100, None);
        let mut object = null_mut();
        if AccessibleObjectFromWindow(page, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut object).is_err() || object.is_null() { return; }
        let object = IAccessible::from_raw(object);
        let _ = object.get_accName(&VARIANT::from(0));
        if let Ok(services) = object.cast::<IServiceProvider>() {
            let mut newer = null_mut();
            let _ = (services.vtable().QueryService)(services.as_raw(), &NEWER, &NEWER, &mut newer);
            if !newer.is_null() { drop(windows::core::IUnknown::from_raw(newer)); }
        }
    }
}

/// Never called for passwords.
fn text_of(element: &IUIAutomationElement, node: &Node) -> Option<String> {
    let page = || unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }.ok();
    if node.terminal {
        // The line with the cursor says more than the beginning of everything that was ever printed.
        let line = unsafe { page()?.GetSelection().ok()?.GetElement(0).ok()? };
        return unsafe { line.ExpandToEnclosingUnit(TextUnit_Line).and_then(|_| line.GetText(LONGEST_TEXT)) }.ok().map(|t| t.to_string().trim_end().into());
    }
    let text = || unsafe { page()?.DocumentRange().ok()?.GetText(LONGEST_TEXT).ok() }.map(|t| t.to_string());
    let value = || unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok()?.CurrentValue().ok() }.map(|t| t.to_string());
    let choice = || unsafe {
        let all = element.GetCurrentPatternAs::<IUIAutomationSelectionPattern>(UIA_SelectionPatternId).ok()?.GetCurrentSelection().ok()?;
        all.GetElement(0).ok()?.CurrentName().ok().map(|t| t.to_string())
    };
    // The value of a long document is all of it. In browsers the other way makes them measure every line.
    if node.browser() { value().or_else(text) } else { text().or_else(value) }.filter(|t| !t.is_empty()).or_else(choice)
}

fn on_one_line(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{b}', '\u{2029}'], "\n").replace(['\u{fffc}', '\0'], "");
    text.trim_end_matches('\n').chars().take(LONGEST_TEXT as usize).collect::<String>().replace('\n', " / ")
}

/// Other programs may claim any place. No number that comes from here can overflow later.
fn sane(r: RECT) -> RECT {
    let near = |v: i32| v.clamp(-1_000_000, 1_000_000);
    RECT { left: near(r.left), top: near(r.top), right: near(r.right), bottom: near(r.bottom) }
}

fn cut(a: RECT, b: RECT) -> RECT { RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) } }

/// What another program says about one part of its window.
#[derive(Clone, Debug, Default)]
struct Node {
    kind: UIA_CONTROLTYPE_ID, name: String, class: String, framework: String, aria: String, heading: bool, rect: RECT, enabled: bool, focused: bool, focusable: bool, password: bool,
    toggled: Option<i32>, selected: Option<bool>, expanded: Option<i32>, number: Option<f64>, value: bool, read_only: bool, text: bool, invokes: bool, chooses: bool, terminal: bool,
}

enum Inside { Nothing, Parts, List }

impl Node {
    /// The page of the old console does not say what it is, but its window does.
    fn read(e: &IUIAutomationElement, console: bool) -> Option<Self> {
        let property = |id| unsafe { e.GetCachedPropertyValue(id) }.ok();
        let flag = |id| property(id).and_then(|v| bool::try_from(&v).ok()).unwrap_or(false);
        let number = |id| property(id).and_then(|v| i32::try_from(&v).ok());
        let words = |id| property(id).and_then(|v| windows::core::BSTR::try_from(&v).ok()).map(|t| t.to_string()).unwrap_or_default();
        let (name, help, class) = (one_line(&words(UIA_NamePropertyId)), one_line(&words(UIA_HelpTextPropertyId)), words(UIA_ClassNamePropertyId));
        unsafe {
            let kind = e.CachedControlType().ok()?;
            Some(Self {
                kind, name: if name.is_empty() { help } else { name }, terminal: class == "TermControl" || (console && kind == UIA_DocumentControlTypeId), class, framework: words(UIA_FrameworkIdPropertyId),
                aria: words(UIA_AriaRolePropertyId), heading: number(UIA_HeadingLevelPropertyId).is_some_and(|l| l > HeadingLevel_None.0), rect: sane(e.CachedBoundingRectangle().ok()?),
                enabled: e.CachedIsEnabled().is_ok_and(|v| v.as_bool()), focused: e.CachedHasKeyboardFocus().is_ok_and(|v| v.as_bool()), focusable: flag(UIA_IsKeyboardFocusablePropertyId),
                // A field that does not say whether it holds a password is taken for one.
                password: e.CachedIsPassword().map_or(true, |v| v.as_bool()),
                toggled: if flag(UIA_IsTogglePatternAvailablePropertyId) { number(UIA_ToggleToggleStatePropertyId) } else { None },
                selected: flag(UIA_IsSelectionItemPatternAvailablePropertyId).then(|| flag(UIA_SelectionItemIsSelectedPropertyId)),
                expanded: if flag(UIA_IsExpandCollapsePatternAvailablePropertyId) { number(UIA_ExpandCollapseExpandCollapseStatePropertyId) } else { None },
                number: if flag(UIA_IsRangeValuePatternAvailablePropertyId) { property(UIA_RangeValueValuePropertyId).and_then(|v| f64::try_from(&v).ok()) } else { None },
                value: flag(UIA_IsValuePatternAvailablePropertyId), read_only: flag(UIA_ValueIsReadOnlyPropertyId), text: flag(UIA_IsTextPatternAvailablePropertyId),
                invokes: flag(UIA_IsInvokePatternAvailablePropertyId), chooses: flag(UIA_IsSelectionPatternAvailablePropertyId),
            })
        }
    }

    fn is(&self, other: &Node) -> bool { self.kind == other.kind && self.rect == other.rect && self.name == other.name }
    fn browser(&self) -> bool { self.framework == "Chrome" }
    fn is_page(&self) -> bool { self.kind == UIA_DocumentControlTypeId && (self.browser() || self.class == "Chrome_RenderWidgetHostHWND") }

    /// A place for text of any length, such as the page of a text editor. Web pages are documents too, but nobody can write into them.
    fn is_sheet(&self) -> bool { self.kind == UIA_DocumentControlTypeId && !self.browser() && self.focusable && (self.text || self.value) && !self.read_only }

    fn writable(&self) -> bool { (self.kind == UIA_EditControlTypeId && !self.read_only) || self.is_sheet() }

    /// The words are the same as on Linux, and whether the thing can be used.
    fn role(&self) -> Option<(&'static str, bool)> {
        if self.terminal { return Some(("terminal", true)); }
        let named = !self.name.is_empty();
        let switch = self.class == "ToggleSwitch" || self.aria == "switch";
        Some(match self.kind {
            UIA_ButtonControlTypeId if self.toggled.is_some() => (if switch { "switch" } else { "toggle button" }, true),
            UIA_ButtonControlTypeId => ("button", true),
            UIA_SplitButtonControlTypeId => ("push button menu", true),
            UIA_CheckBoxControlTypeId => (if switch { "switch" } else { "check box" }, true),
            UIA_RadioButtonControlTypeId => ("radio button", true),
            UIA_ComboBoxControlTypeId => ("combo box", true),
            UIA_EditControlTypeId if self.password => ("password text", true),
            // The columns of the file manager and other fixed texts call themselves fields too.
            UIA_EditControlTypeId if self.class == "UIProperty" || (self.read_only && !self.focusable) => return None,
            UIA_EditControlTypeId => ("entry", true),
            UIA_DocumentControlTypeId if self.is_sheet() => ("text", true),
            UIA_HyperlinkControlTypeId => ("link", true),
            UIA_ListItemControlTypeId => ("list item", true),
            UIA_DataItemControlTypeId => (if self.selected.is_some() { "list item" } else { "table cell" }, true),
            UIA_TreeItemControlTypeId => ("tree item", true),
            UIA_TabItemControlTypeId => ("page tab", true),
            UIA_MenuItemControlTypeId if self.toggled.is_some() => ("check menu item", true),
            UIA_MenuItemControlTypeId if self.expanded.is_some_and(|e| e != ExpandCollapseState_LeafNode.0) => ("menu", true),
            UIA_MenuItemControlTypeId => ("menu item", true),
            UIA_SliderControlTypeId => ("slider", true),
            UIA_SpinnerControlTypeId => ("spin button", true),
            UIA_HeaderItemControlTypeId if named => ("button", true),
            UIA_ImageControlTypeId if self.invokes && named => ("icon", true),
            UIA_CustomControlTypeId | UIA_GroupControlTypeId | UIA_PaneControlTypeId | UIA_TextControlTypeId if self.invokes && named => ("button", true),
            UIA_TextControlTypeId if named => (if self.heading || self.aria == "heading" { "heading" } else { "label" }, false),
            UIA_GroupControlTypeId if named && (self.heading || self.aria == "heading") => ("heading", false),
            UIA_StatusBarControlTypeId if named => ("status bar", false),
            _ => return None,
        })
    }

    fn states(&self, role: &str) -> Vec<&'static str> {
        let mut s = Vec::new();
        match self.toggled { Some(t) if t == ToggleState_On.0 => s.push("on"), Some(t) if t == ToggleState_Off.0 => s.push("off"), _ => {} }
        match self.selected { Some(on) if role == "radio button" => s.push(if on { "on" } else { "off" }), Some(true) => s.push("selected"), _ => {} }
        if self.expanded == Some(ExpandCollapseState_Expanded.0) { s.push("open"); }
        if self.focused { s.push("focused"); }
        if !self.enabled { s.push("disabled"); }
        s
    }

    /// What to tell about it, unless it is out of sight or says nothing. Places count from `corner`.
    fn found(&self, clip: &RECT, corner: (i32, i32)) -> Option<Found> {
        let (role, usable) = self.role()?;
        // A long text reaches far out of its window, and the middle of all of it may be out of sight.
        let r = if self.writable() || self.terminal { cut(self.rect, *clip) } else { self.rect };
        let (x, y) = (r.left + (r.right - r.left) / 2, r.top + (r.bottom - r.top) / 2);
        if r.right - r.left < 2 || r.bottom - r.top < 2 || x < clip.left || y < clip.top || x >= clip.right || y >= clip.bottom { return None; }
        let states = if usable { self.states(role) } else { Vec::new() };
        // Its parts say more than an entry without a name.
        if usable && self.name.is_empty() && states.is_empty() && !self.writable() && !matches!(self.inside(), Inside::Nothing) { return None; }
        let text = self.number.filter(|_| matches!(role, "slider" | "spin button")).map(plain_number);
        let rect = Rect { x: r.left - corner.0, y: r.top - corner.1, w: r.right - r.left, h: r.bottom - r.top };
        Some(Found { role, usable, name: self.name.clone(), text, states, rect, password: role == "password text" })
    }

    fn wants_text(&self) -> bool {
        let field = matches!(self.kind, UIA_EditControlTypeId | UIA_ComboBoxControlTypeId) || self.is_sheet() || self.terminal;
        field && !self.password && (self.value || self.text || self.chooses)
    }

    /// Whether children outside its edges are out of sight. Open menus hang out of the thing they belong to.
    fn cuts_off(&self) -> bool {
        matches!(self.kind, UIA_ListControlTypeId | UIA_TreeControlTypeId | UIA_DataGridControlTypeId | UIA_TableControlTypeId | UIA_DocumentControlTypeId) && self.rect.right > self.rect.left
    }

    fn inside(&self) -> Inside {
        match self.kind {
            _ if self.terminal => Inside::Nothing,
            // Headings and alerts of web pages count as text, but often hold links. Plain text calls itself a description.
            UIA_TextControlTypeId if !self.aria.is_empty() && self.aria != "description" => Inside::Parts,
            UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId | UIA_HyperlinkControlTypeId | UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId | UIA_ScrollBarControlTypeId
            | UIA_ThumbControlTypeId | UIA_SliderControlTypeId | UIA_SeparatorControlTypeId | UIA_ImageControlTypeId | UIA_TextControlTypeId | UIA_ToolTipControlTypeId
            | UIA_ProgressBarControlTypeId | UIA_EditControlTypeId | UIA_HeaderItemControlTypeId => Inside::Nothing,
            UIA_DocumentControlTypeId if self.is_sheet() => Inside::Nothing,
            // A file in the file manager holds nothing but its columns.
            UIA_ListItemControlTypeId if self.framework == "DirectUI" => Inside::Nothing,
            UIA_ComboBoxControlTypeId | UIA_MenuItemControlTypeId if self.expanded != Some(ExpandCollapseState_Expanded.0) => Inside::Nothing,
            UIA_ListControlTypeId | UIA_TreeControlTypeId | UIA_DataGridControlTypeId | UIA_TableControlTypeId | UIA_TreeItemControlTypeId => Inside::List,
            _ => Inside::Parts,
        }
    }
}

fn plain_number(n: f64) -> String { if n.abs() < 0.005 { "0".into() } else if n.fract().abs() < 0.005 { format!("{n:.0}") } else { format!("{n:.2}") } }

/// White space becomes single blanks, and signs of icon fonts, which nobody can read, go.
fn one_line(text: &str) -> String {
    let readable: String = text.chars().filter(|c| !matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{fffc}' | '\u{200b}' | '\0')).take(400).collect();
    readable.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, Default)]
struct Found { role: &'static str, name: String, text: Option<String>, states: Vec<&'static str>, rect: Rect, usable: bool, password: bool }

/// Puts everything in reading order and leaves out labels that only repeat the thing they lie on.
fn tidy(mut found: Vec<Found>) -> Vec<Control> {
    found.retain(|f| f.rect.w > 1);
    // The keyboard is in the field inside a combo box and not in the box itself, but for people both are one thing.
    if let Some(field) = found.first().filter(|f| f.role == "entry" && f.states.contains(&"focused")).cloned()
        && let Some(whole) = found.iter_mut().find(|f| f.role == "combo box" && { let (x, y) = field.rect.center(); f.rect.contains(x, y) }) {
        if !whole.states.contains(&"focused") { whole.states.push("focused"); }
        whole.text = field.text.or(whole.text.take());
        found.remove(0);
    }
    let around: Vec<(Rect, String, bool)> = found.iter().filter(|f| (f.usable || f.role == "heading") && !f.name.is_empty()).map(|f| (f.rect, f.name.to_lowercase(), f.usable)).collect();
    let mut all: Vec<Control> = found.into_iter().filter(|f| {
        let ((x, y), name) = (f.rect.center(), f.name.to_lowercase());
        f.usable || !around.iter().any(|(r, n, usable)| (*usable || f.role != "heading") && r.contains(x, y) && n.contains(&name))
    }).map(|f| {
        let text = f.text.filter(|_| !f.password).map(|t| format!("\"{t}\""));
        let value = text.into_iter().chain(f.states.into_iter().map(String::from)).collect::<Vec<_>>().join(", ");
        Control { role: f.role.into(), name: f.name, value, rect: f.rect, usable: f.usable, password: f.password }
    }).collect();
    all.sort_by_key(|c| (c.rect.y / 14, c.rect.x));
    all.dedup_by(|a, b| a.name == b.name && a.rect == b.rect);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: RECT = RECT { left: 0, top: 0, right: 1000, bottom: 800 };

    fn node(kind: UIA_CONTROLTYPE_ID, name: &str) -> Node {
        Node { kind, name: name.into(), rect: RECT { left: 10, top: 10, right: 110, bottom: 40 }, enabled: true, ..Default::default() }
    }

    fn role(n: &Node) -> &'static str { n.role().map_or("", |r| r.0) }

    fn entry(role: &'static str, name: &str, usable: bool, x: i32, y: i32) -> Found { Found { role, name: name.into(), usable, rect: Rect { x, y, w: 80, h: 20 }, ..Default::default() } }

    #[test]
    fn roles_have_the_same_words_as_on_linux() {
        let plain = [(UIA_ButtonControlTypeId, "button"), (UIA_CheckBoxControlTypeId, "check box"), (UIA_RadioButtonControlTypeId, "radio button"), (UIA_ComboBoxControlTypeId, "combo box"),
            (UIA_EditControlTypeId, "entry"), (UIA_HyperlinkControlTypeId, "link"), (UIA_ListItemControlTypeId, "list item"), (UIA_TreeItemControlTypeId, "tree item"),
            (UIA_TabItemControlTypeId, "page tab"), (UIA_MenuItemControlTypeId, "menu item"), (UIA_SliderControlTypeId, "slider"), (UIA_SpinnerControlTypeId, "spin button"),
            (UIA_DataItemControlTypeId, "table cell"), (UIA_TextControlTypeId, "label"), (UIA_StatusBarControlTypeId, "status bar"), (UIA_PaneControlTypeId, ""), (UIA_ImageControlTypeId, "")];
        for (kind, word) in plain { assert_eq!(role(&node(kind, "x")), word); }
        assert_eq!(role(&Node { toggled: Some(1), ..node(UIA_ButtonControlTypeId, "Bold") }), "toggle button");
        assert_eq!(role(&Node { toggled: Some(1), class: "ToggleSwitch".into(), ..node(UIA_ButtonControlTypeId, "Wi-Fi") }), "switch");
        assert_eq!(role(&Node { expanded: Some(0), ..node(UIA_MenuItemControlTypeId, "File") }), "menu");
        assert_eq!(role(&Node { expanded: Some(3), ..node(UIA_MenuItemControlTypeId, "Save") }), "menu item");
        assert_eq!(role(&Node { password: true, ..node(UIA_EditControlTypeId, "") }), "password text");
        assert_eq!(role(&Node { heading: true, ..node(UIA_TextControlTypeId, "Title") }), "heading");
        assert_eq!(role(&Node { invokes: true, ..node(UIA_GroupControlTypeId, "Card") }), "button");
        assert_eq!(role(&Node { selected: Some(false), ..node(UIA_DataItemControlTypeId, "file.txt") }), "list item");
    }

    #[test]
    fn editors_are_text_and_web_pages_are_not() {
        let sheet = Node { focusable: true, text: true, ..node(UIA_DocumentControlTypeId, "Text editor") };
        assert_eq!(role(&sheet), "text");
        assert!(sheet.wants_text() && matches!(sheet.inside(), Inside::Nothing) && !sheet.is_page());
        let page = Node { framework: "Chrome".into(), read_only: true, value: true, ..sheet };
        assert!(page.role().is_none() && page.is_page() && matches!(page.inside(), Inside::Parts));
    }

    #[test]
    fn places_for_commands_have_a_role_of_their_own() {
        let page = Node { terminal: true, text: true, focused: true, ..node(UIA_TextControlTypeId, "Command Prompt") };
        assert!(role(&page) == "terminal" && page.wants_text() && matches!(page.inside(), Inside::Nothing));
        assert_eq!(tidy(vec![Found { text: Some(r"C:\>dir".into()), ..page.found(&ALL, (0, 0)).unwrap() }])[0].value, "\"C:\\>dir\", focused");
    }

    #[test]
    fn fixed_texts_are_not_fields() {
        let field = Node { value: true, read_only: true, ..node(UIA_EditControlTypeId, "Date modified") };
        assert!(field.role().is_none());
        assert!(Node { focusable: true, class: "UIProperty".into(), ..field.clone() }.role().is_none());
        assert_eq!(role(&Node { focusable: true, ..field }), "entry");
        let file = Node { selected: Some(false), framework: "DirectUI".into(), ..node(UIA_ListItemControlTypeId, "a.txt") };
        assert!(role(&file) == "list item" && matches!(file.inside(), Inside::Nothing));
    }

    #[test]
    fn passwords_are_marked_and_never_read() {
        let field = Node { password: true, value: true, text: true, ..node(UIA_EditControlTypeId, "Password") };
        assert!(!field.wants_text());
        let mut found = field.found(&ALL, (0, 0)).unwrap();
        assert!(found.password);
        found.text = Some("secret".into());
        assert_eq!(tidy(vec![found])[0].value, "");
    }

    #[test]
    fn states_come_in_a_fixed_order() {
        let n = Node { toggled: Some(1), focused: true, enabled: false, ..node(UIA_CheckBoxControlTypeId, "x") };
        assert_eq!(n.states("check box"), ["on", "focused", "disabled"]);
        assert_eq!(Node { toggled: Some(0), ..node(UIA_CheckBoxControlTypeId, "x") }.states("check box"), ["off"]);
        assert!(Node { toggled: Some(2), ..node(UIA_CheckBoxControlTypeId, "x") }.states("check box").is_empty());
        assert_eq!(Node { selected: Some(true), ..node(UIA_RadioButtonControlTypeId, "x") }.states("radio button"), ["on"]);
        assert_eq!(Node { selected: Some(true), expanded: Some(1), ..node(UIA_TreeItemControlTypeId, "x") }.states("tree item"), ["selected", "open"]);
        assert!(Node { selected: Some(false), ..node(UIA_ListItemControlTypeId, "x") }.states("list item").is_empty());
    }

    #[test]
    fn values_read_like_on_linux() {
        let f = Found { text: Some("hello / you".into()), states: vec!["focused"], ..entry("entry", "Name", true, 0, 0) };
        assert_eq!(tidy(vec![f])[0].value, "\"hello / you\", focused");
        assert_eq!(on_one_line("a\r\nb\rc\u{fffc}\r"), "a / b / c");
        assert_eq!(on_one_line(&"x".repeat(500)).len(), 160);
        assert_eq!((plain_number(37.0), plain_number(2.5), plain_number(-0.001)), ("37".into(), "2.50".into(), "0".into()));
    }

    #[test]
    fn a_combo_box_and_its_field_are_one_thing() {
        let field = Found { text: Some("cal".into()), states: vec!["focused"], ..entry("entry", "Open:", true, 20, 10) };
        let whole = Found { text: Some("old".into()), states: vec!["open"], rect: Rect { x: 10, y: 5, w: 200, h: 30 }, ..entry("combo box", "Open:", true, 0, 0) };
        let all = tidy(vec![field.clone(), entry("button", "OK", true, 10, 60), whole]);
        assert_eq!(all.iter().map(|c| (c.role.as_str(), c.value.as_str())).collect::<Vec<_>>(), [("combo box", "\"cal\", open, focused"), ("button", "")]);
        assert_eq!(tidy(vec![field.clone(), entry("combo box", "Far", true, 500, 10)]).len(), 2);
        // The one with the keyboard turned out to be scrolled away.
        assert!(tidy(vec![Found { rect: Rect::default(), ..field }]).is_empty());
    }

    #[test]
    fn things_out_of_sight_are_left_out() {
        let n = node(UIA_ButtonControlTypeId, "OK");
        assert!(n.found(&ALL, (0, 0)).is_some());
        assert!(n.found(&RECT { left: 0, top: 0, right: 50, bottom: 800 }, (0, 0)).is_none());
        assert_eq!(n.found(&ALL, (4, -6)).unwrap().rect, Rect { x: 6, y: 16, w: 100, h: 30 });
        assert!(Node { rect: RECT::default(), ..n.clone() }.found(&ALL, (0, 0)).is_none());
        assert!(node(UIA_ListItemControlTypeId, "").found(&ALL, (0, 0)).is_none());
        assert!(Node { selected: Some(true), ..node(UIA_ListItemControlTypeId, "") }.found(&ALL, (0, 0)).is_some());
        assert!(node(UIA_ButtonControlTypeId, "").found(&ALL, (0, 0)).is_some());
        let far = sane(RECT { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX });
        assert!(Node { rect: far, ..n }.found(&ALL, (0, 0)).is_some_and(|f| f.rect.w == 2_000_000));
    }

    #[test]
    fn of_long_texts_the_visible_part_counts() {
        let long = RECT { left: 100, top: -3000, right: 900, bottom: 4000 };
        let text = Node { rect: long, ..node(UIA_EditControlTypeId, "Message") };
        assert_eq!(text.found(&ALL, (0, 0)).unwrap().rect, Rect { x: 100, y: 0, w: 800, h: 800 });
        assert!(text.found(&RECT { left: 0, top: 4000, right: 1000, bottom: 5000 }, (0, 0)).is_none());
        assert!(text.is(&text.clone()) && !text.is(&Node { rect: ALL, ..text.clone() }));
    }

    #[test]
    fn labels_that_repeat_a_control_go_and_the_rest_is_in_reading_order() {
        let found = vec![entry("button", "Second", true, 300, 10), entry("label", "lower", false, 0, 100), entry("list item", "First and more", true, 0, 12), entry("label", "first", false, 5, 14),
            entry("label", "Alone", false, 100, 11)];
        let names: Vec<String> = tidy(found).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["First and more", "Alone", "Second", "lower"]);
    }

    #[test]
    fn headings_of_web_pages_may_hold_links() {
        let heading = Node { aria: "heading".into(), ..node(UIA_TextControlTypeId, "News") };
        assert!(role(&heading) == "heading" && matches!(heading.inside(), Inside::Parts));
        assert!(matches!(Node { aria: "description".into(), ..node(UIA_TextControlTypeId, "Words") }.inside(), Inside::Nothing));
        assert!(matches!(node(UIA_TextControlTypeId, "Words").inside(), Inside::Nothing));
        // The words of the heading come again as a label inside it.
        let found = vec![entry("heading", "News of today", false, 0, 10), entry("label", "News of today", false, 0, 11), entry("link", "today", true, 40, 12)];
        let names: Vec<(String, String)> = tidy(found).into_iter().map(|c| (c.role, c.name)).collect();
        assert_eq!(names, [("heading".to_string(), "News of today".to_string()), ("link".to_string(), "today".to_string())]);
    }

    #[test]
    fn names_fit_on_one_line_without_signs_of_icon_fonts() {
        assert_eq!(one_line(" Save \r\n  as \u{e74e}"), "Save as");
        assert_eq!(one_line("\u{e700}"), "");
        assert_eq!(one_line("حفظ  باسم"), "حفظ باسم");
    }
}
