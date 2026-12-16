//! A live surface drawn by Rune: any document in the live-surfaces/1 catalog (an A2UI view
//! plus our actions), not one view written for one job. Properties are literals or `@path`
//! bindings into the document's data; inside a List's template, a path without a leading `/`
//! reads the item. Tones become colours here, in one place.
//!
//! Actions are rules, not looks: a button stays asleep for its action's `armAfter`, and an
//! action with `confirm` asks once more before it counts. During that question the button
//! becomes the confirming one and the question shows above its row. An action with an
//! `answer` ends the surface: the answer is printed on the way out, and the exit code is 0 for
//! allow, 1 for deny, 2 for none. An action without one is an event for whoever made the
//! surface, written as an A2UI action to the document's `.events` file, and the surface stays.
//!
//! Live (`surface --live FILE`): the document is read again whenever it changes, and only its
//! data is taken, so scroll, the draft being typed and any "are you sure?" stay as they were.
//! When the file goes away, the surface closes.
//!
//! Nothing springs: each frame goes to the terminal as a whole picture.

use crate::sheet::{KEYS, QUIT};
use rune::{Color, Cx, El, ScrollSpec, Spring, TextEdit, TextStyle, auto_grow, col, el, row, text, text_input};
use rune_kit::Kit;
use rune_kit::markdown::{Markdown, MarkdownStyle};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub static ANSWER: Mutex<Option<String>> = Mutex::new(None);
/// Text a Copy button asked to put on the clipboard; the host sends it to the terminal.
pub static COPY: Mutex<Option<String>> = Mutex::new(None);
/// Shortcut keys that aren't typing, by name ("escape", "ctrl+o"), for buttons' `key`.
pub static NAMED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The surface has a text field: the host sends every key to Rune, and q doesn't quit.
pub static TYPING: AtomicBool = AtomicBool::new(false);

const FLASH_FOR: Duration = Duration::from_secs(6);
const KINDS: &[&str] = &["Column", "Row", "Text", "Button", "Notice", "Diff", "Divider", "List", "Dot", "TextField", "Meter"];

fn c(hex: &str) -> Color { rune::color::hex(hex).expect("a colour") }

/// Body text's colour and weight: REXPANE_INK (a hex colour) and REXPANE_WEIGHT override them,
/// for trying looks without a rebuild.
fn body_ink() -> &'static str {
    static INK: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    INK.get_or_init(|| std::env::var("REXPANE_INK").ok().filter(|h| rune::color::hex(h).is_some())
        .map_or("#dcdde3", |h| Box::leak(h.into_boxed_str())))
}
fn body_weight() -> f32 {
    std::env::var("REXPANE_WEIGHT").ok().and_then(|w| w.parse().ok()).unwrap_or(380.0)
}

const BG: &str = "#17181f";
const WELL: &str = "#22232c";
const LINE: &str = "#2c2e3a";
const WELL_WARM: &str = "#312729";
const LINE_WARM: &str = "#4a3833";
const DEL_BG: &str = "#3a2226";
const ADD_BG: &str = "#1f3326";

/// The theme: what each tone looks like here. The only place colours are chosen.
fn tone(t: &str) -> &'static str {
    match t {
        "muted" => "#9a9cab",
        "accent" => "#5b8def",
        "success" => "#7fd69b",
        "warning" | "attention" => "#e9b461",
        "error" => "#f06a6a",
        _ => body_ink(),
    }
}
fn tone_fill(t: &str) -> &'static str {
    match t {
        "error" => "#d9534f",
        "success" => "#3f9a5f",
        "warning" | "attention" => "#c48a2c",
        _ => "#5b8def",
    }
}
fn band(t: &str, bright: bool) -> &'static str {
    match (t, bright) {
        ("error", true) => "#6a2a30",
        ("error", false) => "#3f2428",
        ("warning" | "attention", true) => "#5e4620",
        ("warning" | "attention", false) => "#3a2e1a",
        (_, true) => "#2a3552",
        (_, false) => "#222a3c",
    }
}

#[derive(Clone)]
struct Confirm { ask: String, label: String, key: String, arm: Duration }

#[derive(Clone)]
struct Action { answer: Option<String>, arm: Duration, confirm: Option<Confirm>, enter: bool }

pub struct Surface {
    id: String,
    data: Value,
    comps: HashMap<String, Value>,
    actions: HashMap<String, Action>,
    opened: Instant,
    /// The action being confirmed, and since when.
    confirming: Option<(String, Instant)>,
    flash_on: bool,
    /// What the last frame drew as awake, to redraw when that changes.
    awake: Vec<String>,
    /// The text field's draft (one field a surface, for now), and the field's id.
    draft: TextEdit,
    field: Option<String>,
    md: MarkdownStyle,
    /// Live: the document's file and when it last changed.
    live: Option<(PathBuf, SystemTime)>,
    /// The list item showing its Copy button (a tap on the item toggles it), and when it copied.
    copy_open: Option<usize>,
    copied_at: Option<Instant>,
}

fn duration(v: Option<&Value>) -> Duration {
    let s = v.and_then(Value::as_str).unwrap_or("");
    let n = |t: &str| t.parse::<f64>().ok();
    let secs = if let Some(ms) = s.strip_suffix("ms") { n(ms).map(|x| x / 1000.0) }
        else if let Some(x) = s.strip_suffix('s') { n(x) }
        else { None };
    Duration::from_secs_f64(secs.unwrap_or(0.0).clamp(0.0, 60.0))
}

/// Now as RFC 3339 in UTC, for an action's timestamp.
fn now_rfc3339() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

/// A key name as a keycap shows it.
fn keycap_label(k: &str) -> String {
    match k {
        "escape" => "Esc".into(),
        "shift+tab" => "⇧⇥".into(),
        "enter" => "↵".into(),
        _ => match k.strip_prefix("ctrl+") {
            Some(l) => format!("⌃{}", l.to_uppercase()),
            None => k.to_string(),
        },
    }
}

impl Surface {
    pub fn from_json(raw: &str) -> Result<Surface, String> {
        let v: Value = serde_json::from_str(raw).map_err(|e| format!("the surface isn't JSON: {e}"))?;
        let view = v.get("view").ok_or("the surface has no view")?;
        let catalog = view.get("catalogId").and_then(Value::as_str).unwrap_or("");
        if catalog != "live-surfaces/1" { return Err(format!("this renderer draws catalog live-surfaces/1, not {catalog:?}")); }
        let mut comps = HashMap::new();
        let mut field = None;
        for comp in view.get("compact").and_then(Value::as_array).ok_or("the view has no compact layout")? {
            let id = comp.get("id").and_then(Value::as_str).ok_or("a component has no id")?;
            let kind = comp.get("component").and_then(Value::as_str).unwrap_or("");
            if !KINDS.contains(&kind) {
                return Err(format!("{id}: {kind:?} isn't in the catalog")); // checked now, not a blank later
            }
            if kind == "TextField" {
                if field.is_some() { return Err(format!("{id}: this renderer draws one TextField a surface")); }
                field = Some(id.to_string());
            }
            comps.insert(id.to_string(), comp.clone());
        }
        if !comps.contains_key("root") { return Err("the view has no root".into()); }
        let mut actions = HashMap::new();
        if let Some(a) = v.get("actions").and_then(Value::as_object) {
            for (name, a) in a {
                let confirm = a.get("confirm").map(|cf| Confirm {
                    ask: cf.get("ask").and_then(Value::as_str).unwrap_or("Are you sure?").into(),
                    label: cf.get("label").and_then(Value::as_str).unwrap_or("Yes").into(),
                    key: cf.get("key").and_then(Value::as_str).unwrap_or("").into(),
                    arm: duration(cf.get("armAfter")),
                });
                actions.insert(name.clone(), Action {
                    answer: a.get("answer").and_then(Value::as_str).map(String::from),
                    arm: duration(a.get("armAfter")), confirm,
                    enter: a.get("enter").and_then(Value::as_bool).unwrap_or(false),
                });
            }
        }
        let mut draft = TextEdit::new("");
        if let Some(f) = field.as_ref().and_then(|f| comps.get(f)) {
            draft.focused = f.get("focus").and_then(Value::as_bool).unwrap_or(false);
            TYPING.store(true, Ordering::Relaxed);
        }
        let kit = Kit::neutral(true);
        let md = MarkdownStyle::from_kit(&kit).text(c(body_ink()))
            .body_font(TextStyle { weight: body_weight(), line_height: 22.4, ..kit.ty.body });
        Ok(Surface { id: v.get("id").and_then(Value::as_str).unwrap_or("surface").to_string(),
            data: v.get("data").cloned().unwrap_or(Value::Null), comps, actions,
            opened: Instant::now(), confirming: None, flash_on: true, awake: Vec::new(),
            draft, field, md, live: None, copy_open: None, copied_at: None })
    }

    /// Follow the document at `path`: its data is read again whenever the file changes.
    pub fn live(mut self, path: PathBuf) -> Surface {
        let t = std::fs::metadata(&path).and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
        self.live = Some((path, t));
        self
    }

    /// A property's value: a literal, or `{"@path": ...}` into the data. A path without a
    /// leading `/` reads the List item being drawn.
    fn get(&self, comp: &Value, key: &str, item: Option<&Value>) -> Value {
        match comp.get(key) {
            Some(Value::Object(o)) if o.contains_key("@path") => {
                let p = o["@path"].as_str().unwrap_or("");
                let found = if p.starts_with('/') { self.data.pointer(p) }
                    else if p.is_empty() { item }
                    else { item.and_then(|i| i.pointer(&format!("/{p}"))) };
                found.cloned().unwrap_or(Value::Null)
            }
            Some(v) => v.clone(),
            None => Value::Null,
        }
    }
    fn str(&self, comp: &Value, key: &str, item: Option<&Value>) -> String {
        match self.get(comp, key, item) { Value::String(s) => s, Value::Null => String::new(), v => v.to_string() }
    }
    fn visible(&self, comp: &Value, item: Option<&Value>) -> bool {
        match self.get(comp, "visible", item) {
            Value::Null => comp.get("visible").is_none(), // a path to nothing hides
            Value::Bool(b) => b,
            _ => true,
        }
    }

    fn action_of(&self, button: &Value) -> Option<String> {
        button.pointer("/action/event/name").and_then(Value::as_str).map(String::from)
    }

    /// Whether an action's button is awake: its wait, counted from when its stage began.
    fn awake(&self, name: &str) -> bool {
        let Some(a) = self.actions.get(name) else { return true };
        match &self.confirming {
            Some((n, at)) if n == name => at.elapsed() >= a.confirm.as_ref().map_or(Duration::ZERO, |c| c.arm),
            _ => self.opened.elapsed() >= a.arm,
        }
    }

    /// The A2UI action a press sends: its name, and its context resolved against the data
    /// (and the item it was drawn for).
    fn emit(&self, name: &str, event: Option<&Value>, item: Option<&Value>) {
        let mut ctx = serde_json::Map::new();
        if let Some(Value::Object(cx)) = event.and_then(|e| e.get("context")) {
            for (k, _) in cx {
                ctx.insert(k.clone(), self.get(&Value::Object(cx.clone()), k, item));
            }
        }
        let msg = json!({"version": "1.0", "action": {"name": name, "surfaceId": self.id,
            "timestamp": now_rfc3339(), "context": Value::Object(ctx)}});
        let target = self.live.as_ref().map(|(p, _)| p.with_extension("events"))
            .or_else(|| std::env::var_os("REXPANE_EVENTS").map(PathBuf::from));
        if let Some(p) = target
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p)
        {
            let _ = writeln!(f, "{msg}");
        }
    }

    fn press(&mut self, name: &str, event: Option<&Value>, item: Option<&Value>) {
        if !self.awake(name) { return; }
        let a = self.actions.get(name).cloned()
            .unwrap_or(Action { answer: None, arm: Duration::ZERO, confirm: None, enter: false });
        let confirmed = matches!(&self.confirming, Some((n, _)) if n == name);
        if a.confirm.is_some() && !confirmed {
            self.confirming = Some((name.to_string(), Instant::now()));
            return;
        }
        self.confirming = None;
        match a.answer {
            Some(answer) => {
                *ANSWER.lock().unwrap() = Some(answer);
                QUIT.store(true, Ordering::Relaxed);
            }
            None => self.emit(name, event, item),
        }
    }

    /// Enter in the text field: the draft goes into the data at the field's value path, the
    /// field's submit action is sent with its context, and the field empties.
    fn submit(&mut self) {
        let Some(comp) = self.field.as_ref().and_then(|f| self.comps.get(f)).cloned() else { return };
        let words = self.draft.text.trim().to_string();
        if words.is_empty() { return; }
        if let Some(p) = comp.pointer("/value/@path").and_then(Value::as_str).filter(|p| p.starts_with('/')) {
            if self.data.is_null() { self.data = json!({}); }
            if let Some(Value::Object(m)) = self.data.pointer_mut(p.rsplit_once('/').map_or("", |(parent, _)| parent)) {
                m.insert(p.rsplit('/').next().unwrap_or("").to_string(), Value::String(words));
            }
        }
        if let Some(event) = comp.pointer("/submit/event")
            && let Some(name) = event.get("name").and_then(Value::as_str)
        {
            self.press(name, Some(event), None);
        }
        self.draft.clear();
    }

    fn buttons(&self) -> Vec<(String, Value)> {
        let mut v: Vec<_> = self.comps.iter().filter(|(_, c)| c["component"] == "Button")
            .map(|(id, c)| (id.clone(), c.clone())).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// A button outside any List whose key is `k` and that shows now.
    fn button_for_key(&self, k: &str) -> Option<(String, Value)> {
        self.buttons().into_iter().find(|(_, b)| {
            b.get("key").and_then(Value::as_str) == Some(k) && self.visible(b, None)
        })
    }
}

pub fn describe(s: &Surface) -> String {
    format!("awake={:?} confirming={:?} flash={} draft={}B", s.awake, s.confirming.as_ref().map(|c| &c.0), s.flash_on, s.draft.text.len())
}

/// Between frames: the document may have changed, buttons wake, notices flash for a while,
/// and keys arrive.
pub fn tick(s: &mut Surface) -> bool {
    let mut changed = false;
    // "Copied" shows for a moment, then the button closes.
    if s.copied_at.is_some_and(|t| t.elapsed() > Duration::from_millis(1400)) {
        s.copied_at = None;
        s.copy_open = None;
        changed = true;
    }
    if let Some((p, seen)) = s.live.clone() {
        match std::fs::metadata(&p).and_then(|m| m.modified()) {
            Ok(t) if t != seen => {
                if let Ok(raw) = std::fs::read_to_string(&p)
                    && let Ok(v) = serde_json::from_str::<Value>(&raw)
                {
                    // The draft is ours while it's typed; everything else is the document's.
                    let draft = s.data.pointer("/draft").cloned();
                    s.data = v.get("data").cloned().unwrap_or(Value::Null);
                    if let (Some(d), Some(Value::Object(m))) = (draft, Some(&mut s.data)) { m.insert("draft".into(), d); }
                    s.live = Some((p, t));
                    changed = true;
                }
            }
            Ok(_) => {}
            Err(_) => QUIT.store(true, Ordering::Relaxed), // closed by whoever made it
        }
    }
    let mut awake: Vec<String> = s.actions.keys().filter(|n| s.awake(n)).cloned().collect();
    awake.sort();
    if awake != s.awake { s.awake = awake; changed = true; }
    let on = s.opened.elapsed() >= FLASH_FOR || (s.opened.elapsed().as_millis() / 500) % 2 == 0;
    if on != s.flash_on && s.comps.values().any(|c| c["component"] == "Notice" && c["flash"] == true) {
        s.flash_on = on;
        changed = true;
    }
    // Named shortcuts (Esc, Ctrl+O) press the button that shows that key.
    let named: Vec<String> = std::mem::take(&mut *NAMED.lock().unwrap());
    for k in named {
        if let Some((_, b)) = s.button_for_key(&k)
            && let Some(name) = s.action_of(&b)
        {
            let ev = b.pointer("/action/event").cloned();
            s.press(&name, ev.as_ref(), None);
            changed = true;
        }
    }
    // Single keys (y, n, Enter) press buttons only on a surface nobody types in.
    let keys: Vec<u8> = std::mem::take(&mut *KEYS.lock().unwrap());
    for k in keys {
        let k = k as char;
        let mut target = None;
        if let Some((name, _)) = &s.confirming {
            // While confirming, the pressed button answers to the confirm key instead of its own.
            if s.actions.get(name).and_then(|a| a.confirm.as_ref()).is_some_and(|c| c.key.starts_with(k)) {
                target = Some(name.clone());
            }
        }
        for (_, b) in s.buttons() {
            let Some(name) = s.action_of(&b) else { continue };
            let mine = b.get("key").and_then(Value::as_str).is_some_and(|key| key.chars().count() == 1 && key.starts_with(k));
            let confirming_this = matches!(&s.confirming, Some((n, _)) if *n == name);
            if target.is_none() && mine && !confirming_this { target = Some(name.clone()); }
            if target.is_none() && k == '\r' && b["variant"] == "primary" && s.actions.get(&name).is_some_and(|a| a.enter) {
                target = Some(name);
            }
        }
        if let Some(name) = target { s.press(&name, None, None); changed = true; }
    }
    changed
}

fn keycap(k: &str, ink: &str) -> El {
    row().px(6.0).h(20.0).radius(5.0).fill(Color::WHITE.alpha(0.16)).center()
        .child(text(keycap_label(k)).font(TextStyle::new(11.5, 700.0).mono()).color(c(ink)))
}

fn notice(words: String, t: &str, bright: bool) -> El {
    row().w_full().radius(10.0).fill(c(band(t, bright)))
        .child(el().w(4.0).h_full().fill(c(tone(t))).radius(2.0))
        .child(row().px(14.0).py(12.0).gap(10.0).grow(1.0).items_center()
            .child(text("⚠").font(TextStyle::new(16.0, 700.0)).color(c(tone(t))))
            .child(text(words).font(TextStyle::new(15.0, 650.0)).color(c(tone("neutral"))).wrap().grow(1.0)))
}

fn diff(lines: &Value) -> El {
    let mut well = col().w_full().py(8.0).radius(10.0).fill(c(WELL)).border(1.0, c(LINE));
    for l in lines.as_array().into_iter().flatten() {
        let op = l.get("op").and_then(Value::as_str).unwrap_or(" ");
        let words = l.get("text").and_then(Value::as_str).unwrap_or("").to_string();
        let (mark, ink, bg) = match op {
            "-" => ("−", tone("error"), Some(DEL_BG)),
            "+" => ("+", tone("success"), Some(ADD_BG)),
            "~" => ("~", tone("warning"), None),
            "…" => ("", "#6d6f7e", None),
            _ => ("", tone("muted"), None),
        };
        let mut r = row().w_full().px(12.0).py(3.0).gap(10.0);
        if let Some(bg) = bg { r = r.fill(c(bg)); }
        well = well.child(r
            .child(el().w(10.0).child(text(mark).font(TextStyle::new(13.0, 700.0).mono()).color(c(ink))))
            .child(text(words).font(TextStyle::new(13.0, 450.0).mono()).color(c(ink)).wrap().grow(1.0)));
    }
    well
}

fn kids(comp: &Value) -> Vec<String> {
    comp.get("children").and_then(Value::as_array).into_iter().flatten()
        .filter_map(|v| v.as_str().map(String::from)).collect()
}

/// Whether a component is a List that follows its end: it takes the room that's left.
fn follows(s: &Surface, id: &str) -> bool {
    s.comps.get(id).is_some_and(|c| c["component"] == "List" && c["follow"] == "end")
}

fn draw(s: &Surface, id: &str, item: Option<&Value>, key: &str, depth: u32) -> El {
    let Some(comp) = s.comps.get(id) else { return el() };
    if depth > 32 || !s.visible(comp, item) { return el(); }
    let t = match s.get(comp, "tone", item) { Value::String(t) => t, _ => "neutral".into() };
    let t = t.as_str();
    match comp["component"].as_str().unwrap_or("") {
        "Column" => {
            let spread = comp["justify"] == "spaceBetween";
            let gap = comp.get("gap").and_then(Value::as_f64).unwrap_or(14.0) as f32;
            let ks = kids(comp);
            let mut cl = col().w_full().gap(gap);
            if spread || ks.iter().any(|k| follows(s, k)) { cl = cl.h_full().min_h(0.0); }
            // `card` sets the Column on a soft panel of its own, in the tone's line when one is given.
            if comp["card"] == true {
                let edge = if t == "neutral" { c(LINE) } else { c(tone_fill(t)) };
                cl = cl.px(16.0).py(14.0).radius(14.0).fill(c(WELL)).border(1.0, edge);
            }
            for (i, k) in ks.iter().enumerate() {
                if spread && i > 0 { cl = cl.child(el().grow(1.0)); }
                // A Row of buttons being confirmed carries the question above it.
                if let Some((name, _)) = &s.confirming
                    && s.comps.get(k).is_some_and(|r| kids(r).iter().any(|b| s.comps.get(b).and_then(|b| s.action_of(b)).as_deref() == Some(name)))
                    && let Some(cf) = s.actions.get(name).and_then(|a| a.confirm.as_ref())
                {
                    cl = cl.child(notice(cf.ask.clone(), "error", true));
                }
                cl = cl.child(draw(s, k, item, &format!("{key}/{k}"), depth + 1));
            }
            cl
        }
        "Row" => {
            // `gap` (points, default 10); `fit` keeps a Row to its content, for one inside another.
            let gap = comp.get("gap").and_then(Value::as_f64).unwrap_or(10.0) as f32;
            let mut r = row().gap(gap).items_center();
            for k in kids(comp) {
                let child = draw(s, &k, item, &format!("{key}/{k}"), depth + 1);
                // A Text that aligns to the end takes the room before it.
                let end = s.comps.get(&k).is_some_and(|c| c["align"] == "end");
                if end { r = r.child(el().grow(1.0)); }
                r = r.child(child);
            }
            if comp["fit"] == true { r } else { r.w_full() }
        }
        "List" => {
            let items = s.get(comp, "items", item);
            let template = comp.get("template").and_then(Value::as_str).unwrap_or("");
            let list = items.as_array().cloned().unwrap_or_default();
            // A list is one selection: a drag runs from one item into the next.
            let mut cl = col().w_full().gap(18.0).selection_group(true);
            if list.is_empty() {
                cl = cl.child(text(s.str(comp, "empty", item)).font(TextStyle::new(14.0, 450.0)).color(c(tone("muted"))).wrap());
            }
            // `copy` names an item field: tapping such an item shows a Copy button for it, the
            // way a phone offers to copy a message (a touch screen can't drag-select here).
            let copy_field = comp.get("copy").and_then(Value::as_str);
            for (i, it) in list.iter().enumerate() {
                let drawn = draw(s, template, Some(it), &format!("{key}/{i}"), depth + 1);
                let words = copy_field.and_then(|f| it.get(f)).and_then(Value::as_str).filter(|w| !w.trim().is_empty());
                let Some(words) = words else {
                    cl = cl.child(drawn.key(format!("{key}/{i}")));
                    continue;
                };
                // The tap goes on the message alone: the Copy button below it is pressed on its own.
                let mut item_col = col().w_full().gap(8.0).child(col().w_full().child(drawn)
                    .on_press(move |s: &mut Surface| {
                        s.copy_open = if s.copy_open == Some(i) { None } else { Some(i) };
                        s.copied_at = None;
                    }));
                if s.copy_open == Some(i) {
                    let done = s.copied_at.is_some();
                    let words = words.to_string();
                    item_col = item_col.child(row().child(
                        row().key(format!("{key}/{i}/copy")).px(12.0).py(5.0).radius(8.0).fill(c(WELL)).border(1.0, c(LINE))
                            .child(text(if done { "Copied" } else { "Copy" }).font(TextStyle::new(12.5, 600.0))
                                .color(c(if done { tone("success") } else { tone("muted") })))
                            .on_press(move |s: &mut Surface| {
                                *COPY.lock().unwrap() = Some(words.clone());
                                s.copied_at = Some(Instant::now());
                            })));
                }
                cl = cl.child(item_col.key(format!("{key}/{i}")));
            }
            if comp["follow"] == "end" {
                // Takes the room that's left, scrolls, and stays at the newest unless you scroll up.
                col().key(key.to_string()).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: true })
                    .child(cl.pb(8.0))
            } else {
                cl
            }
        }
        "Dot" => el().size(8.0, 8.0).radius(4.0).fill(c(tone(t))),
        "Meter" => {
            // A short bar, filled to value (0 to 1) in the tone.
            let v = s.get(comp, "value", item).as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            const W: f32 = 84.0;
            row().w(W).h(5.0).radius(3.0).fill(c(LINE))
                .child(el().w((W * v).max(if v > 0.0 { 3.0 } else { 0.0 })).h_full().radius(3.0).fill(c(tone(t))))
        }
        "Text" => {
            let words = s.str(comp, "text", item);
            if comp["markdown"] == true {
                return col().w_full().child(Markdown::new(words).selectable(true).render(&s.md));
            }
            let (size, weight, mono) = match comp["variant"].as_str().unwrap_or("body") {
                "title" => (24.0, 700.0, false),
                "heading" => (15.0, 650.0, false),
                "caption" => (13.0, 500.0, false),
                "label" => (13.0, 700.0, false),
                "code" => (13.0, 450.0, true),
                _ => (14.0, body_weight(), false),
            };
            let mut style = TextStyle::new(size, weight);
            if mono { style = style.mono(); }
            // A `ghost` Text takes its room but draws nothing: it lines things up under it.
            let ink = if comp["ghost"] == true { Color::TRANSPARENT } else { c(tone(t)) };
            // Text in a list item (a message, a tool's output) can be selected and copied.
            let e = text(words).font(style).color(ink).selectable(item.is_some());
            if comp["align"] == "end" { e } else { e.wrap().shrink() }
        }
        "Notice" => {
            let flashing = comp["flash"] == true && !s.flash_on;
            notice(s.str(comp, "text", item), t, !flashing)
        }
        "Diff" => diff(&s.get(comp, "lines", item)),
        "Divider" => el().w_full().h(1.0).fill(c(LINE)),
        "TextField" => {
            let placeholder = s.str(comp, "placeholder", item);
            let field = text_input(&s.draft, TextStyle::new(15.0, body_weight())).key("field").w_full()
                .color(c(tone("neutral")))
                .placeholder(placeholder, c(tone("muted")))
                .on_edit(|s: &mut Surface| &mut s.draft)
                .on_submit(|s: &mut Surface, _| s.submit());
            // A faint warmth (Claude's orange, about a tenth) at the left, fading to the well's
            // own colour; the border warms at the top the same way.
            col().w_full().px(14.0).py(10.0).radius(12.0).fill(c(WELL))
                .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, c(WELL_WARM)), (1.0, c(WELL))])
                .border_gradient(1.0, c(LINE_WARM), c(LINE))
                .child(auto_grow(field, 1, 8))
        }
        "Button" => {
            let name = s.action_of(comp).unwrap_or_default();
            let event = comp.pointer("/action/event").cloned();
            let item_v = item.cloned();
            let label_comp = comp.get("child").and_then(Value::as_str).and_then(|id| s.comps.get(id));
            // A plain button is a whole row (or card) that presses: draw its child as it is.
            if comp["variant"] == "plain" {
                let child = comp.get("child").and_then(Value::as_str).unwrap_or("");
                let press_name = name.clone();
                return col().key(format!("{key}/press")).w_full().role("button").focusable(true)
                    .on_press(move |s: &mut Surface| s.press(&press_name, event.as_ref(), item_v.as_ref()))
                    .child(draw(s, child, item, &format!("{key}/{child}"), depth + 1));
            }
            let confirming = matches!(&s.confirming, Some((n, _)) if *n == name);
            let cf = s.actions.get(&name).and_then(|a| a.confirm.clone());
            let mut label = label_comp.map(|l| s.str(l, "text", item)).unwrap_or_default();
            let mut keyname = comp.get("key").and_then(Value::as_str).unwrap_or("").to_string();
            if confirming && let Some(cf) = &cf { label = cf.label.clone(); keyname = cf.key.clone(); }
            let primary = comp["variant"] == "primary";
            let (fill, ink, border) = if primary { (c(tone_fill(t)), tone("neutral"), c(tone_fill(t))) }
                else { (c(WELL), tone(t), c(LINE)) };
            let awake = s.awake(&name);
            let press_name = name.clone();
            let mut b = row().key(format!("button-{name}")).role("button").label(label.clone()).focusable(true).disabled(!awake)
                .h(36.0).px(14.0).gap(10.0).radius(10.0).fill(fill).border(1.0, border).center()
                .opacity(if awake { 1.0 } else { 0.45 })
                .on_press(move |s: &mut Surface| s.press(&press_name, event.as_ref(), item_v.as_ref()))
                .child(text(label).font(TextStyle::new(14.0, 650.0)).color(c(ink)));
            if !keyname.is_empty() { b = b.child(keycap(&keyname, ink)); }
            b
        }
        _ => el(),
    }
}

pub fn view(s: &Surface, _: &mut Cx<Surface>) -> El {
    let body = draw(s, "root", None, "root", 0);
    // The root's `maxWidth` (points) caps the page, centred; 0 lets it fill the pane.
    let cap = s.comps.get("root").and_then(|r| r.get("maxWidth")).and_then(Value::as_f64).unwrap_or(820.0) as f32;
    let page = col().w_full().h_full().padding(22.0).min_h(0.0);
    let page = if cap > 0.0 { page.max_w(cap) } else { page };
    // A surface with a list that follows its end lays out to the pane: the list scrolls.
    // Anything else scrolls whole.
    let followed = s.comps.values().any(|c| c["component"] == "List" && c["follow"] == "end");
    let page = if followed { page.child(body) } else { page.scroll(ScrollSpec { stick_bottom: false }).child(body) };
    // No backdrop of its own: the pane's background (the terminal theme's, translucent where
    // Rex is) shows through. REXPANE_OPAQUE=1 paints the surface's own.
    let backdrop = if std::env::var("REXPANE_OPAQUE").is_ok_and(|v| v == "1") { c(BG) } else { Color::TRANSPARENT };
    col().w_full().h_full().items_center().fill(backdrop).motion(Spring::NONE).time_scale(1000.0).child(page)
}
