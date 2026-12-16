//! agentpad's approval sheet drawn by Rune. It reads a request as agentpad serve sends it to
//! Nod (the same JSON), and answers with keys or clicks: y or the main button allows, n denies,
//! and a sheet that destroys things asks "are you sure?" first. The answer is printed on the
//! way out and is the exit code: 0 allow, 1 deny, 2 no answer.
//!
//! Nothing springs: each frame goes to the terminal as a whole picture, so a blink is two
//! pictures, not two dozen.

use rune::{Color, Cx, El, ScrollSpec, TextStyle, col, el, row, text};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Keys the host passes on (y, n, d, Enter), and the answer it reads once the sheet quits.
pub static KEYS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
pub static ANSWER: Mutex<Option<&'static str>> = Mutex::new(None);
pub static QUIT: AtomicBool = AtomicBool::new(false);

const ARM: Duration = Duration::from_millis(600);
const DANGER_ARM: Duration = Duration::from_secs(3);
const FLASH_FOR: Duration = Duration::from_secs(6);
const CONFIRM_ARM: Duration = Duration::from_millis(1200);

fn c(hex: &str) -> Color { rune::color::hex(hex).expect("a colour") }

const BG: &str = "#17181f";
const WELL: &str = "#22232c";
const LINE: &str = "#2c2e3a";
const TEXT: &str = "#f1f1f5";
const GRAY: &str = "#9a9cab";
const DIM: &str = "#6d6f7e";
const BLUE: &str = "#5b8def";
const RED: &str = "#f06a6a";
const RED_DEEP: &str = "#d9534f";
const RED_BAND: &str = "#3f2428";
const RED_FLASH: &str = "#6a2a30";
const GREEN: &str = "#7fd69b";
const DEL_BG: &str = "#3a2226";
const ADD_BG: &str = "#1f3326";

pub struct Line { op: char, text: String }

pub struct Sheet {
    project: String,
    title: String,
    detail: String,
    warning: String,
    confirm: String,
    lines: Vec<Line>,
    prose: String,
    act: String,
    always: String,
    danger: bool,
    opened: Instant,
    confirming: Option<Instant>,
    armed: bool,
    flash_on: bool,
}

impl Sheet {
    pub fn from_json(raw: &str) -> Result<Sheet, String> {
        let v: serde_json::Value = serde_json::from_str(raw).map_err(|e| format!("the request isn't JSON: {e}"))?;
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let lines = v.get("lines").and_then(|l| l.as_array()).map(|a| a.iter().map(|l| Line {
            op: l.get("op").and_then(|o| o.as_str()).and_then(|o| o.chars().next()).unwrap_or(' '),
            text: l.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string(),
        }).collect()).unwrap_or_default();
        let mut lines: Vec<Line> = lines;
        if lines.is_empty() && !s("text").is_empty() {
            lines.push(Line { op: ' ', text: s("text") });
        }
        Ok(Sheet {
            project: s("project"), title: s("title"), detail: s("detail"), warning: s("warning"),
            confirm: s("confirm"), lines, prose: s("prose"),
            act: if s("act").is_empty() { "Allow".into() } else { s("act") },
            always: s("always"),
            danger: v.get("danger").and_then(|d| d.as_bool()).unwrap_or(false),
            opened: Instant::now(), confirming: None, armed: false, flash_on: true,
        })
    }

    fn arm_after(&self) -> (Instant, Duration) {
        match self.confirming {
            Some(t) => (t, CONFIRM_ARM),
            None => (self.opened, if self.danger { DANGER_ARM } else { ARM }),
        }
    }
}

pub fn describe(s: &Sheet) -> String {
    format!("armed={} confirming={} flash={}", s.armed, s.confirming.is_some(), s.flash_on)
}

fn answer(a: &'static str) {
    *ANSWER.lock().unwrap() = Some(a);
    QUIT.store(true, Ordering::Relaxed);
}

fn allow(s: &mut Sheet) {
    if !s.armed { return; }
    if s.danger && s.confirming.is_none() {
        // A sheet that destroys things asks once more, and wakes up slowly again.
        s.confirming = Some(Instant::now());
        s.armed = false;
        return;
    }
    answer("allow");
}

fn deny(_: &mut Sheet) { answer("deny"); }

/// Between frames: the buttons wake up, the warning flashes for a while, and keys arrive.
pub fn tick(s: &mut Sheet) -> bool {
    let mut changed = false;
    let (from, wait) = s.arm_after();
    if !s.armed && from.elapsed() >= wait { s.armed = true; changed = true; }
    if s.danger {
        let t = s.opened.elapsed();
        let on = t >= FLASH_FOR || (t.as_millis() / 500) % 2 == 0;
        if on != s.flash_on { s.flash_on = on; changed = true; }
    }
    let keys: Vec<u8> = std::mem::take(&mut *KEYS.lock().unwrap());
    for k in keys {
        match k {
            b'y' | b'd' => {
                // y allows an ordinary sheet; d (for destroy) answers the "are you sure?".
                if (k == b'y') != (s.danger && s.confirming.is_some()) || (k == b'd' && s.danger) { allow(s); changed = true; }
            }
            b'\r' if !s.danger => { allow(s); changed = true; }
            b'n' | 0x1b => deny(s),
            _ => {}
        }
    }
    changed
}

fn t(s: impl rune::IntoTextStr, size: f32, weight: f32, color: &str) -> El {
    text(s).font(TextStyle::new(size, weight)).color(c(color))
}

fn keycap(k: &str, ink: &str, fill: Color) -> El {
    row().px(6.0).h(20.0).radius(5.0).fill(fill).center()
        .child(text(k).font(TextStyle::new(11.5, 700.0).mono()).color(c(ink)))
}

fn button(key: &'static str, label: &str, cap: &str, primary: bool, danger: bool, armed: bool, press: fn(&mut Sheet)) -> El {
    let (fill, ink, border) = match (primary, danger) {
        (true, true) => (c(RED_DEEP), TEXT, c(RED_DEEP)),
        (true, false) => (c(BLUE), TEXT, c(BLUE)),
        (false, _) => (c(WELL), if danger { RED } else { TEXT }, c(LINE)),
    };
    let live = armed || !primary;
    row().key(key).role("button").label(label).focusable(true).disabled(!live)
        .h(40.0).px(16.0).gap(10.0).radius(11.0).fill(fill).border(1.0, border).center()
        .opacity(if live { 1.0 } else { 0.45 })
        .on_press(press)
        .child(t(label, 14.5, 650.0, ink))
        .child(keycap(cap, ink, Color::WHITE.alpha(0.16)))
}

fn code(lines: &[Line]) -> El {
    let mut well = col().w_full().py(8.0).radius(10.0).fill(c(WELL)).border(1.0, c(LINE));
    for l in lines {
        let (mark, ink, bg) = match l.op {
            '-' => ("−", RED, Some(DEL_BG)),
            '+' => ("+", GREEN, Some(ADD_BG)),
            '…' => ("", DIM, None),
            _ => ("", GRAY, None),
        };
        let mut r = row().w_full().px(12.0).py(3.0).gap(10.0);
        if let Some(bg) = bg { r = r.fill(c(bg)); }
        well = well.child(r
            .child(el().w(10.0).child(text(mark).font(TextStyle::new(13.0, 700.0).mono()).color(c(ink))))
            .child(text(l.text.clone()).font(TextStyle::new(13.0, 450.0).mono()).color(c(if bg.is_some() { ink } else { GRAY })).wrap().grow(1.0)));
    }
    well
}

pub fn view(s: &Sheet, _: &mut Cx<Sheet>) -> El {
    let confirming = s.confirming.is_some();
    let warning = if confirming { s.confirm.as_str() } else { s.warning.as_str() };

    let mut page = col().w_full().padding(22.0).gap(14.0)
        .child(row().items_center().gap(8.0)
            .child(el().size(8.0, 8.0).radius(4.0).fill(c(if s.danger { RED } else { "#e9b461" })))
            .child(t(format!("Claude · {}", s.project), 13.0, 500.0, GRAY)))
        .child(t(s.title.clone(), 24.0, 700.0, TEXT).wrap());
    if !s.detail.is_empty() {
        page = page.child(t(s.detail.clone(), 14.0, 450.0, GRAY).wrap());
    }
    if !warning.is_empty() {
        let band = if s.flash_on || confirming { RED_FLASH } else { RED_BAND };
        page = page.child(row().key("warning").w_full().radius(10.0).fill(c(band))
            .child(el().w(4.0).h_full().fill(c(RED)).radius(2.0))
            .child(row().px(14.0).py(12.0).gap(10.0).grow(1.0).items_center()
                .child(t("⚠", 16.0, 700.0, RED))
                .child(t(warning.to_string(), 15.0, 650.0, TEXT).wrap().grow(1.0))));
    }
    if !s.lines.is_empty() { page = page.child(code(&s.lines)); }
    if !s.prose.is_empty() { page = page.child(t(s.prose.clone(), 14.0, 450.0, GRAY).wrap()); }

    let buttons = if confirming {
        row().gap(10.0)
            .child(button("yes", &format!("Yes, {}", s.act.to_lowercase()), "d", true, true, s.armed, allow))
            .child(button("deny", "Deny", "n", false, true, true, deny))
    } else {
        let mut r = row().gap(10.0)
            .child(button("allow", &s.act, "y", true, s.danger, s.armed, allow))
            .child(button("deny", "Deny", "n", false, s.danger, true, deny));
        if !s.danger && !s.always.is_empty() {
            r = r.child(t(format!("Always allow {}", s.always), 12.5, 450.0, DIM));
        }
        r
    };
    let hint = match (s.danger, confirming, s.armed) {
        (true, false, false) => "Take a moment: this one wakes up in a few seconds.".to_string(),
        (true, false, true) => format!("Enter won't approve this one: press y or click {}.", s.act),
        (true, true, _) => "Last step: d to go ahead, n to deny.".to_string(),
        _ => "y allows, n denies".to_string(),
    };

    col().w_full().h_full().fill(c(BG)).motion(rune::Spring::NONE)
        .child(page.max_w(760.0).scroll(ScrollSpec { stick_bottom: false }).grow(1.0).min_h(0.0))
        .child(col().w_full().px(22.0).pb(18.0).pt(6.0).gap(10.0).max_w(760.0)
            .child(buttons)
            .child(t(hint, 12.5, 450.0, DIM).wrap()))
}
