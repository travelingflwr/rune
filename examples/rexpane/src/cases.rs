//! A case workspace in three panes, with made-up cases: the case list (this pane, on the left),
//! Claude Code in the case's folder (middle) and the case's document (right). Until a case is
//! picked, a dashboard fills the middle and right. Every company and case number is invented.

use rune::{Color, Cx, El, Runtime, ScrollSpec, TextStyle, col, el, row, text};
use std::path::{Path, PathBuf};
use std::process::Command;

fn c(hex: &str) -> Color { rune::color::hex(hex).expect("a colour") }
fn t(s: impl rune::IntoTextStr, size: f32, weight: f32, color: &str) -> El {
    text(s).font(TextStyle::new(size, weight)).color(c(color))
}

const BG: &str = "#14151f";
const CARD: &str = "#1b1d2a";
const LINE: &str = "#2a2d3e";
const TEXT: &str = "#f3f3f7";
const GRAY: &str = "#a0a3b4";
const AMBER: &str = "#e9b461";
const BLUE: &str = "#7fa6f8";
const GREEN: &str = "#7fd69b";
const RED: &str = "#f08a8a";
const TRACK: &str = "#2b2e42";

pub struct Case {
    pub num: &'static str,
    pub customer: &'static str,
    pub title: &'static str,
    pub product: &'static str,
    pub sev: u8,
    pub waiting: &'static str,
    pub age: &'static str,
    pub next: &'static str,
}

pub const CASES: &[Case] = &[
    Case { num: "40815532", customer: "Harborline Freight", title: "Gateway pair split-brain after upgrade", product: "Edge Gateway 9.2", sev: 2, waiting: "Engineering", age: "2h", next: "Send the heartbeat capture to engineering and confirm the maintenance window." },
    Case { num: "40812207", customer: "Juniper Ridge Health", title: "SSO login loops on the portal", product: "Access Portal 4.1", sev: 2, waiting: "Customer", age: "5h", next: "Confirm the clock skew fix on the second identity node." },
    Case { num: "40809914", customer: "Copperleaf Bank", title: "Health checks mark every backend down", product: "Load Balancer 12", sev: 2, waiting: "Customer", age: "7h", next: "Walk through the monitor's response code list with their network team." },
    Case { num: "40806130", customer: "Bluestem Logistics", title: "Capacity warnings after license renewal", product: "Load Balancer 12", sev: 2, waiting: "You", age: "22h", next: "Check the new license file's throughput limit." },
    Case { num: "40803371", customer: "Pinecrest Games", title: "Virtual server down after failover", product: "Edge Gateway 9.1", sev: 2, waiting: "You", age: "21h", next: "Compare the running configs on both nodes." },
    Case { num: "40798842", customer: "Saltmarsh Wireless", title: "Desktop launches fail; apps work", product: "Remote Desktop 7", sev: 3, waiting: "Customer", age: "16h", next: "Check the desktop delivery group's power settings." },
    Case { num: "40795519", customer: "Northgate Medical", title: "Packet loss on one interface", product: "Load Balancer 11.8", sev: 3, waiting: "Engineering", age: "20h", next: "Engineering is reviewing the NIC firmware notes." },
    Case { num: "40792208", customer: "Kestrel Analytics", title: "Directory sync stops at 5,000 users", product: "Directory Sync 3", sev: 3, waiting: "Customer", age: "1d", next: "Raise the page size and rerun the sync." },
    Case { num: "40787134", customer: "Tallgrass Energy", title: "Connections dropped under load", product: "Load Balancer 12", sev: 3, waiting: "You", age: "2d", next: "Review the surge queue counters." },
    Case { num: "40775590", customer: "Quarry Hill Schools", title: "Admin console times out", product: "Fleet Manager", sev: 4, waiting: "Engineering", age: "3d", next: "Waiting on the console fix in next week's release." },
];

fn who(w: &str) -> &'static str { match w { "You" => AMBER, "Engineering" => BLUE, _ => GRAY } }

// --- the case list ----------------------------------------------------------------------------

#[derive(Default)]
pub struct List { pub sel: Option<usize> }

pub fn list_view(s: &List, _: &mut Cx<List>) -> El {
    let home = row().key("home").role("button").label("Home").focusable(true).w_full().px(12.0).h(38.0).radius(10.0).items_center().gap(10.0)
        .fill(if s.sel.is_none() { c("#2a2f4a") } else { c(CARD) })
        .on_press(|s: &mut List| s.sel = None)
        .child(t("⌂", 15.0, 600.0, if s.sel.is_none() { BLUE } else { GRAY }))
        .child(t("Dashboard", 14.0, 650.0, TEXT));
    let mut page = col().w_full().padding(14.0).gap(8.0)
        .child(col().gap(2.0).pb(6.0)
            .child(t(format!("{} open cases", CASES.len()), 12.5, 400.0, GRAY))
            .child(t("Caseload", 24.0, 750.0, TEXT)))
        .child(home)
        .child(t("CASES", 11.5, 700.0, GRAY).pt(8.0));
    for (i, k) in CASES.iter().enumerate() {
        let on = s.sel == Some(i);
        let sev = row().size(30.0, 20.0).radius(6.0).center()
            .fill(c(if k.sev <= 2 { "#3d1f24" } else { "#262a3c" }))
            .child(t(format!("S{}", k.sev), 11.0, 700.0, if k.sev <= 2 { RED } else { GRAY }));
        page = page.child(col().key(format!("case-{}", k.num)).role("button").label(k.title).focusable(true)
            .w_full().padding(12.0).gap(5.0).radius(12.0)
            .fill(if on { c("#2a2f4a") } else { c(CARD) })
            .border(1.0, if on { c(BLUE) } else { c(LINE) })
            .motion(rune::tok::motion::SNAPPY)
            .on_press(move |s: &mut List| s.sel = Some(i))
            .child(row().w_full().items_center().gap(8.0)
                .child(sev)
                .child(t(k.num, 12.0, 500.0, GRAY))
                .child(el().grow(1.0))
                .child(t(k.age, 12.0, 400.0, GRAY)))
            .child(t(k.title, 14.0, 650.0, TEXT).wrap())
            .child(row().w_full().items_center().gap(6.0)
                .child(t(k.customer, 12.0, 400.0, GRAY).truncate())
                .child(el().grow(1.0))
                .child(el().size(6.0, 6.0).radius(3.0).fill(c(who(k.waiting))))
                .child(t(k.waiting, 12.0, 500.0, who(k.waiting)))));
    }
    col().w_full().h_full().fill(c(BG)).child(page.scroll(ScrollSpec { stick_bottom: false }).shrink().min_h(0.0))
}

/// Keeps the panes to the right of the list in step with what's selected: the dashboard for
/// Home; a terminal in the case's folder and the case document for a case. The document pane
/// stays open from one case to the next and is told which file to show through a pointer file,
/// so switching cases starts one shell and nothing else.
pub struct Layout {
    shown: Option<Option<usize>>,
    dash: Option<String>,
    shell: Option<String>,
    doc: Option<String>,
    me: String,
    session: String,
    exe: String,
    root: PathBuf,
}

impl Layout {
    pub fn new(root: PathBuf) -> Layout {
        Layout {
            shown: None,
            dash: None,
            shell: None,
            doc: None,
            me: std::env::var("REX_BLOCK").unwrap_or_default(),
            session: std::env::var("REX_SESSION").unwrap_or_default(),
            exe: std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default(),
            root,
        }
    }

    fn pointer(&self) -> PathBuf { self.root.join(".showing") }

    /// Splits a pane beside `anchor`. With no `cmd`, it's your login shell.
    fn split(&self, anchor: &str, side: &str, ratio: u32, label: &str, cwd: Option<&Path>, focus: bool, cmd: &[&str]) -> Option<String> {
        let mut a = Command::new("rex");
        a.args(["split", "--ratio", &ratio.to_string(), "--label", label, "-s", &self.session, "-b", anchor]);
        a.arg(format!("--split={side}")).arg(format!("--focus={focus}"));
        if let Some(d) = cwd { a.arg("-c").arg(d); }
        if !cmd.is_empty() {
            // The new pane gets this program's environment, not the Rex server's.
            a.args(["--shell=none", "--", "/usr/bin/env"]);
            for k in ["PATH", "HOME", "LANG", "TERM", "REX_SERVER"] {
                if let Ok(v) = std::env::var(k) { a.arg(format!("{k}={v}")); }
            }
            a.args(cmd);
        }
        let out = a.output().ok()?;
        String::from_utf8_lossy(&out.stdout).split_whitespace().rev().find(|w| w.starts_with("block:")).map(str::to_string)
    }

    fn close_panes(panes: &[Option<String>]) {
        let ids: Vec<&String> = panes.iter().flatten().collect();
        if !ids.is_empty() { let _ = Command::new("rex").arg("block").arg("close").args(ids).output(); }
    }

    pub fn sync(&mut self, rt: &mut Runtime<List>) -> bool {
        let want = rt.state.sel;
        if self.shown == Some(want) || self.me.is_empty() { return false; }
        match want {
            None => {
                Self::close_panes(&[self.shell.take(), self.doc.take()]);
                self.dash = self.split(&self.me, "right", 76, "Dashboard", None, false, &[&self.exe, "dashboard"]);
            }
            Some(i) => {
                let k = &CASES[i];
                let dir = self.root.join(k.num);
                let doc = dir.join("case.dok");
                let _ = std::fs::create_dir_all(&dir);
                if !doc.exists() { let _ = std::fs::write(&doc, case_dok(k)); }
                let _ = std::fs::write(self.pointer(), doc.display().to_string());
                let label = format!("{} · {}", k.num, k.customer);
                if let Some(d) = self.doc.clone() {
                    // Another case: the document pane follows the pointer; only the shell is new.
                    Self::close_panes(&[self.shell.take()]);
                    self.shell = self.split(&d, "left", 58, &label, Some(&dir), true, &[]);
                } else {
                    Self::close_panes(&[self.dash.take()]);
                    self.shell = self.split(&self.me, "right", 76, &label, Some(&dir), true, &[]);
                    if let Some(sh) = self.shell.clone() {
                        self.doc = self.split(&sh, "right", 42, "case.dok", None, false, &[&self.exe, "doc", "--follow", &self.pointer().display().to_string()]);
                    }
                }
            }
        }
        self.shown = Some(want);
        false
    }

    pub fn close(&mut self) {
        Self::close_panes(&[self.dash.take(), self.shell.take(), self.doc.take()]);
    }
}

fn case_dok(k: &Case) -> String {
    format!("CASE {num}\n\n  {customer} · {product} · Severity {sev}\n\n  {title}\n\n\nSITUATION\n\n  {title}. Reported by {customer} on {product}.\n  This is a made-up case for trying the three-pane workspace.\n\n\nIMPACT\n\n  Production is affected for part of the customer's users.\n  They've asked for an update every business day.\n\n\nKNOWN\n\n  — The problem started after a recent change on their side.\n  — It reproduces on one node and not the other.\n\n\nUNKNOWN\n\n  — Whether the change or the upgrade is the cause.\n  — Whether other customers on {product} see it.\n\n\nNEXT\n\n  {next}\n\n\nWAITING ON\n\n  {waiting}\n",
        num = k.num, customer = k.customer, product = k.product, sev = k.sev, title = k.title, next = k.next, waiting = k.waiting)
}

// --- the dashboard ----------------------------------------------------------------------------

#[derive(Default)]
pub struct Dash;

fn tile(n: usize, label: &str, color: &str) -> El {
    col().grow(1.0).padding(16.0).gap(4.0).radius(14.0).fill(c(CARD)).border(1.0, c(LINE))
        .child(t(n.to_string(), 30.0, 750.0, color))
        .child(t(label, 12.5, 500.0, GRAY))
}

pub fn dash_view(_: &Dash, _: &mut Cx<Dash>) -> El {
    let count = |f: &dyn Fn(&Case) -> bool| CASES.iter().filter(|k| f(k)).count();
    let tiles = row().w_full().gap(12.0)
        .child(tile(CASES.len(), "Open cases", TEXT))
        .child(tile(count(&|k| k.sev <= 2), "Severity 2", RED))
        .child(tile(count(&|k| k.waiting == "You"), "Waiting on you", AMBER))
        .child(tile(count(&|k| k.waiting == "Engineering"), "With engineering", BLUE))
        .child(tile(count(&|k| k.waiting == "Customer"), "With the customer", GREEN));

    let mut products: Vec<(&str, usize)> = Vec::new();
    for k in CASES {
        let name = k.product.rsplit_once(' ').map_or(k.product, |p| p.0);
        match products.iter_mut().find(|p| p.0 == name) { Some(p) => p.1 += 1, None => products.push((name, 1)) }
    }
    products.sort_by(|a, b| b.1.cmp(&a.1));
    let most = products.first().map_or(1, |p| p.1) as f32;
    let mut by_product = col().grow(1.0).padding(16.0).gap(12.0).radius(14.0).fill(c(CARD)).border(1.0, c(LINE))
        .child(t("By product", 13.0, 650.0, TEXT));
    for (name, n) in &products {
        by_product = by_product.child(row().w_full().items_center().gap(10.0)
            .child(t(*name, 12.5, 400.0, GRAY).w(130.0))
            .child(el().h(6.0).grow(1.0).radius(3.0).fill(c(TRACK))
                .child(el().h(6.0).radius(3.0).fill(c(BLUE)).absolute(0.0, 0.0).w_frac(*n as f32 / most)))
            .child(t(n.to_string(), 12.5, 600.0, TEXT)));
    }

    let mut yours = col().grow(1.0).padding(16.0).gap(12.0).radius(14.0).fill(c(CARD)).border(1.0, c(LINE))
        .child(t("Your move", 13.0, 650.0, TEXT));
    for k in CASES.iter().filter(|k| k.waiting == "You") {
        yours = yours.child(col().w_full().gap(3.0)
            .child(row().w_full().child(t(k.title, 13.5, 650.0, TEXT)).child(el().grow(1.0)).child(t(k.age, 12.0, 400.0, GRAY)))
            .child(t(k.next, 12.5, 400.0, GRAY).wrap()));
    }

    let page = col().w_full().padding(24.0).gap(16.0)
        .child(col().gap(2.0)
            .child(t("Made-up cases · pick one on the left to open it", 12.5, 400.0, GRAY))
            .child(t("Dashboard", 26.0, 750.0, TEXT)))
        .child(tiles)
        .child(row().w_full().gap(12.0).items_start().child(by_product).child(yours));
    col().w_full().h_full().fill(c(BG)).child(page.scroll(ScrollSpec { stick_bottom: false }).shrink().min_h(0.0))
}

// --- the document -----------------------------------------------------------------------------

pub struct Doc {
    /// A file holding the path of the document to show, when the pane follows one.
    pub pointer: Option<PathBuf>,
    pub path: PathBuf,
    pub body: String,
    pub stamp: Option<std::time::SystemTime>,
}

impl Doc {
    pub fn open(path: PathBuf) -> Doc {
        let mut d = Doc { pointer: None, path, body: String::new(), stamp: None };
        d.reload();
        d
    }
    pub fn follow(pointer: PathBuf) -> Doc {
        let path = Self::pointed(&pointer).unwrap_or_default();
        let mut d = Doc { pointer: Some(pointer), path, body: String::new(), stamp: None };
        d.reload();
        d
    }
    fn pointed(pointer: &Path) -> Option<PathBuf> {
        std::fs::read_to_string(pointer).ok().map(|s| PathBuf::from(s.trim())).filter(|p| !p.as_os_str().is_empty())
    }
    fn changed(&self) -> Option<std::time::SystemTime> { std::fs::metadata(&self.path).and_then(|m| m.modified()).ok() }
    fn reload(&mut self) {
        self.stamp = self.changed();
        self.body = std::fs::read_to_string(&self.path).unwrap_or_else(|e| format!("Can't read {}: {e}", self.path.display()));
    }
}

/// Rereads the file when it changes on disk, so an agent's edits show as they're saved.
pub fn doc_tick(rt: &mut Runtime<Doc>) -> bool {
    if let Some(to) = rt.state.pointer.as_deref().and_then(Doc::pointed)
        && to != rt.state.path
    {
        rt.update(|d, _| { d.path = to; d.reload(); });
        return true;
    }
    if rt.state.changed() == rt.state.stamp { return false; }
    rt.update(|d, _| d.reload());
    true
}

pub fn doc_view(d: &Doc, _: &mut Cx<Doc>) -> El {
    let name = d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let folder = d.path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut page = col().w_full().padding(22.0).gap(6.0)
        .child(row().w_full().items_center().gap(8.0).pb(10.0)
            .child(t(name, 13.0, 650.0, TEXT))
            .child(t(folder, 12.5, 400.0, GRAY))
            .child(el().grow(1.0))
            .child(t("live", 11.5, 600.0, GREEN)));
    let mut para = String::new();
    let flush = |page: El, para: &mut String| {
        if para.is_empty() { return page; }
        let p = t(std::mem::take(para), 14.0, 400.0, TEXT).wrap();
        page.child(p)
    };
    for line in d.body.lines() {
        let trimmed = line.trim();
        let heading = !line.starts_with(' ') && !trimmed.is_empty()
            && trimmed.chars().all(|ch| ch.is_uppercase() || ch.is_ascii_digit() || ch == ' ');
        if heading {
            page = flush(page, &mut para);
            page = page.child(t(trimmed, 12.0, 700.0, AMBER).pt(14.0));
        } else if trimmed.is_empty() {
            page = flush(page, &mut para);
        } else if let Some(item) = trimmed.strip_prefix("— ").or_else(|| trimmed.strip_prefix("- ")) {
            page = flush(page, &mut para);
            page = page.child(row().w_full().gap(8.0).items_start()
                .child(t("—", 14.0, 400.0, GRAY))
                .child(t(item, 14.0, 400.0, TEXT).wrap().grow(1.0)));
        } else {
            if !para.is_empty() { para.push(' '); }
            para.push_str(trimmed);
        }
    }
    page = flush(page, &mut para);
    col().w_full().h_full().fill(c(BG)).child(page.max_w(720.0).scroll(ScrollSpec { stick_bottom: false }).shrink().min_h(0.0))
}
