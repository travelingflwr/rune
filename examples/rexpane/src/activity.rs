//! The Activity board, with made-up agents, drawn by Rune. Tabs filter; Allow and Deny answer
//! the first request.

use rune::{Color, Cx, El, ScrollSpec, TextStyle, col, el, row, text};

fn c(hex: &str) -> Color { rune::color::hex(hex).expect("a colour") }

const BG: &str = "#14151f";
const CARD: &str = "#1b1d2a";
const LINE: &str = "#2a2d3e";
const WELL: &str = "#11121a";
const TEXT: &str = "#f3f3f7";
const GRAY: &str = "#a0a3b4";
const AMBER: &str = "#e9b461";
const BLUE: &str = "#7fa6f8";
const GREEN: &str = "#7fd69b";
const ORANGE: &str = "#f0a070";
const TRACK: &str = "#2b2e42";

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Answer { #[default] Waiting, Allowed, Denied }

#[derive(Default)]
pub struct Board {
    pub tab: Option<u8>, // 0 needs you, 1 working, 2 done
    pub answer: Answer,
}

pub fn describe(b: &Board) -> String {
    format!("tab={:?} answer={}", b.tab, match b.answer { Answer::Waiting => "waiting", Answer::Allowed => "allowed", Answer::Denied => "denied" })
}

fn t(s: impl rune::IntoTextStr, size: f32, weight: f32, color: &str) -> El {
    text(s).font(TextStyle::new(size, weight)).color(c(color))
}

fn bar(frac: f32, color: &str) -> El {
    el().h(4.0).grow(1.0).radius(2.0).fill(c(TRACK))
        .child(el().h(4.0).w(0.0).radius(2.0).fill(c(color)).absolute(0.0, 0.0).w_frac(frac))
}

fn card() -> El { col().w_full().radius(16.0).fill(c(CARD)).border(1.0, c(LINE)) }

fn button(key: &'static str, label: &str, primary: bool, press: fn(&mut Board)) -> El {
    let (fill, ink) = if primary { (c(AMBER), c("#1a1408")) } else { (c(CARD), c(TEXT)) };
    row().key(key).role("button").label(label).focusable(true)
        .grow(if primary { 1.3 } else { 1.0 }).h(40.0).radius(11.0).fill(fill).border(1.0, if primary { fill } else { c(LINE) })
        .center().on_press(press)
        .child(text(label).font(TextStyle::new(14.0, if primary { 700.0 } else { 600.0 })).color(ink))
}

fn usage(label: &str, note: &str, frac: f32) -> El {
    col().w_full().gap(7.0)
        .child(row().w_full().child(t(label, 13.0, 500.0, TEXT)).child(el().grow(1.0)).child(t(note, 12.5, 400.0, GRAY)))
        .child(row().w_full().child(bar(frac, BLUE)))
}

fn section(dot: &str, label: &str) -> El {
    row().items_center().gap(8.0).pt(6.0)
        .child(el().size(7.0, 7.0).radius(3.5).fill(c(dot)))
        .child(t(label, 12.0, 700.0, dot))
}

fn avatar(letters: &str) -> El {
    row().size(32.0, 32.0).radius(9.0).fill(c("#3a2c14")).center().child(t(letters, 12.0, 700.0, AMBER))
}

fn working(title: &str, meta: &str, age: &str, frac: f32, note: &str, hot: bool) -> El {
    col().w_full().px(14.0).py(11.0).gap(5.0)
        .child(row().w_full().child(t(title, 14.0, 650.0, TEXT)).child(el().grow(1.0)).child(t(age, 12.0, 400.0, GRAY)))
        .child(row().w_full().items_center().gap(8.0)
            .child(t(meta, 12.0, 400.0, GRAY))
            .child(bar(frac, if hot { ORANGE } else { GREEN }))
            .child(t(note, 12.0, 400.0, if hot { ORANGE } else { GRAY })))
}

pub fn view(b: &Board, _: &mut Cx<Board>) -> El {
    let waiting = b.answer == Answer::Waiting;
    let needs = if waiting { 2 } else { 1 };
    let working_n = if b.answer == Answer::Allowed { 4 } else { 3 };
    let show = |i: u8| b.tab.is_none() || b.tab == Some(i);

    let tab = |i: u8, key: &'static str, label: String, press: fn(&mut Board)| {
        let on = b.tab == Some(i);
        row().key(key).role("tab").label(label.clone()).focusable(true).grow(1.0).h(36.0).radius(10.0).center()
            .fill(if on { c(AMBER) } else { c(CARD) })
            .motion(rune::tok::motion::SNAPPY)
            .on_press(press)
            .child(text(label).font(TextStyle::new(14.0, 650.0)).color(if on { c("#1a1408") } else { c(TEXT) }))
    };
    let tabs = row().w_full().padding(4.0).gap(4.0).radius(13.0).fill(c(CARD)).border(1.0, c(LINE))
        .child(tab(0, "tab-needs", format!("Needs you {needs}"), |b| b.tab = if b.tab == Some(0) { None } else { Some(0) }))
        .child(tab(1, "tab-working", format!("Working {working_n}"), |b| b.tab = if b.tab == Some(1) { None } else { Some(1) }))
        .child(tab(2, "tab-done", "Done 1".to_string(), |b| b.tab = if b.tab == Some(2) { None } else { Some(2) }));

    let plan = card().padding(14.0).gap(13.0)
        .child(row().w_full().child(t("Plan usage", 13.0, 650.0, TEXT)).child(el().grow(1.0)).child(t("shared by every agent on the account", 12.0, 400.0, GRAY)))
        .child(usage("Claude · 5-hour", "62% · resets 3:00 pm", 0.62))
        .child(usage("Claude · weekly", "41% · resets Thu", 0.41))
        .child(usage("Codex · 5-hour", "18% · resets 5:40 pm", 0.18));

    let mut page = col().w_full().padding(16.0).gap(14.0)
        .child(col().gap(2.0)
            .child(t("3 hosts · 6 agents", 12.5, 400.0, GRAY))
            .child(t("Activity", 26.0, 750.0, TEXT)))
        .child(tabs)
        .child(plan);

    if show(0) {
        page = page.child(section(AMBER, "NEEDS YOU"));
        if waiting {
            page = page.child(card().key("ask").border(1.0, c("#6b5630")).padding(14.0).gap(12.0)
                .child(row().w_full().gap(10.0).items_center()
                    .child(avatar("Cl"))
                    .child(col().gap(2.0).grow(1.0)
                        .child(t("Fix flaky auth test", 15.0, 650.0, TEXT))
                        .child(t("Claude Code · api-server · build-box", 12.0, 400.0, GRAY)))
                    .child(t("2m", 12.0, 400.0, GRAY)))
                .child(col().w_full().padding(12.0).gap(6.0).radius(10.0).fill(c(WELL)).border(1.0, c(LINE))
                    .child(t("Wants to run", 12.0, 400.0, GRAY))
                    .child(text("pnpm test --filter auth").font(TextStyle::new(13.0, 500.0).mono()).color(c(TEXT))))
                .child(row().w_full().gap(8.0)
                    .child(button("deny", "Deny", false, |b| b.answer = Answer::Denied))
                    .child(button("always", "Always", false, |b| b.answer = Answer::Allowed))
                    .child(button("allow", "Allow", true, |b| b.answer = Answer::Allowed)))
                .child(row().w_full().items_center().gap(10.0)
                    .child(t("Context", 12.0, 400.0, GRAY)).child(bar(0.54, GREEN)).child(t("108k / 200k", 12.0, 400.0, GRAY))));
        }
        page = page.child(card().border(1.0, c("#6b5630")).padding(14.0).gap(12.0)
            .child(row().w_full().gap(10.0).items_center()
                .child(avatar("Cx"))
                .child(col().gap(2.0).grow(1.0)
                    .child(t("Update the install guide", 15.0, 650.0, TEXT))
                    .child(t("Codex · docs-site · this Mac", 12.0, 400.0, GRAY)))
                .child(t("9m", 12.0, 400.0, GRAY)))
            .child(t("Which branch should the pull request go to, main or release-2.4?", 13.5, 400.0, TEXT).wrap())
            .child(row().w_full().gap(8.0)
                .child(button("open", "Open tab", false, |_| {}))
                .child(button("answer", "Answer", true, |_| {}))));
    }

    if show(1) {
        let mut list = card();
        if b.answer == Answer::Allowed {
            list = list.child(working("Fix flaky auth test", "Claude Code · build-box", "now", 0.54, "running pnpm test", false))
                .child(el().w_full().h(1.0).fill(c(LINE)));
        }
        list = list
            .child(working("Refactor the billing module", "Claude Code · this Mac", "14m", 0.91, "91% · compacts soon", true))
            .child(el().w_full().h(1.0).fill(c(LINE)))
            .child(working("Add dark mode to settings", "Claude Code · build-box", "6m", 0.37, "74k / 200k", false))
            .child(el().w_full().h(1.0).fill(c(LINE)))
            .child(working("Profile slow startup", "Codex · lab-server", "1m", 0.11, "31k / 272k", false));
        page = page.child(section(BLUE, "WORKING")).child(list);
    }

    if show(2) {
        page = page.child(card().padding(14.0).child(row().w_full().items_center().gap(12.0)
            .child(t("✓", 15.0, 700.0, GREEN))
            .child(col().gap(2.0).grow(1.0)
                .child(t("Write release notes", 14.0, 650.0, TEXT))
                .child(t("Claude Code · this Mac · done 4m ago", 12.0, 400.0, GRAY)))
            .child(t("Done", 12.5, 400.0, GRAY))));
        if b.answer == Answer::Denied {
            page = page.child(t("You denied “pnpm test --filter auth”.", 12.5, 400.0, GRAY));
        }
    }

    col().w_full().h_full().fill(c(BG)).items_center()
        .child(page.max_w(560.0).scroll(ScrollSpec { stick_bottom: false }).shrink().min_h(0.0))
}
