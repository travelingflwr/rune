//! An experiment: a Rune app living in a terminal pane. Rune draws each frame offscreen on the
//! GPU, the frame goes to the terminal as a kitty-graphics image sized to the pane, and mouse
//! clicks in the pane go back to Rune as pointer events. Press q to quit.

mod activity;
mod cases;
mod keys;
mod sheet;
mod surface;

use rune::render::{Gpu, Offscreen, Renderer};
use rune::tok::{self, motion, type_};
use rune::{Cx, El, Env, KeyEvent, Runtime, col, el, row, text};
use std::io::{Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct State {
    lights: bool,
    fan: bool,
    presses: u32,
}

fn switch(key: &'static str, label: &'static str, on: bool, flip: fn(&mut State)) -> El {
    let t = tok::theme(true);
    let knob = el().key(format!("{key}-knob")).size(26.0, 26.0).radius(13.0).fill(t.knob)
        .absolute(if on { 28.0 } else { 3.0 }, 3.0);
    let sw = el().key(key).role("switch").label(label).checked(on).focusable(true)
        .size(57.0, 32.0).radius(16.0)
        .fill(if on { tok::accent(0, true) } else { t.control_off })
        .motion(motion::SNAPPY)
        .on_press(flip)
        .child(knob);
    row().w_full().items_center().gap(16.0)
        .child(text(label).font(type_::TITLE).color(t.text))
        .child(el().grow(1.0))
        .child(sw)
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let status = match (s.lights, s.fan) {
        (true, true) => "Lights and fan are on",
        (true, false) => "Lights are on",
        (false, true) => "Fan is on",
        (false, false) => "Everything is off",
    };
    let card = col().w(340.0).padding(24.0).gap(20.0).radius(18.0).fill(t.control_off)
        .child(text("Rune in a Rex pane").font(type_::TITLE).color(t.text))
        .child(switch("lights", "Lights", s.lights, |s| { s.lights = !s.lights; s.presses += 1; }))
        .child(switch("fan", "Fan", s.fan, |s| { s.fan = !s.fan; s.presses += 1; }))
        .child(text(format!("{status} · {} clicks", s.presses)).color(t.text));
    col().w_full().h_full().center().fill(t.bg).child(card)
}

// --- the terminal ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
struct Pane { cols: u32, rows: u32, wpx: u32, hpx: u32 }

fn pane() -> Pane {
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) };
    let (cols, rows) = (ws.ws_col.max(1) as u32, ws.ws_row.max(1) as u32);
    let (mut wpx, mut hpx) = (ws.ws_xpixel as u32, ws.ws_ypixel as u32);
    if wpx == 0 || hpx == 0 { wpx = cols * 16; hpx = rows * 34; } // a guess when the terminal won't say
    Pane { cols, rows, wpx, hpx }
}

enum Ev { Down(f32, f32), Move(f32, f32), Up(f32, f32), Wheel(f32, f32, f32), Key, K(KeyEvent), Paste(String), Quit }

/// Reads keys and SGR mouse reports (`ESC [ < b ; x ; y M|m`) from stdin.
fn read_input(tx: mpsc::Sender<Ev>) {
    let mut stdin = std::io::stdin();
    let mut buf = [0u8; 256];
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let n = match stdin.read(&mut buf) { Ok(0) | Err(_) => { let _ = tx.send(Ev::Quit); return; } Ok(n) => n };
        pending.extend_from_slice(&buf[..n]);
        loop {
            if pending.is_empty() { break; }
            let typing = surface::TYPING.load(std::sync::atomic::Ordering::Relaxed);
            if !typing && (pending[0] == b'q' || pending[0] == 3) { let _ = tx.send(Ev::Quit); return; }
            if typing && !pending.starts_with(b"\x1b[<") {
                match keys::parse(&pending) {
                    keys::Parsed::Wait => break,
                    keys::Parsed::Got(n, k) => {
                        pending.drain(..n);
                        match k {
                            keys::In::Quit => { let _ = tx.send(Ev::Quit); return; }
                            keys::In::Named(name) => { surface::NAMED.lock().unwrap().push(name); let _ = tx.send(Ev::Key); }
                            keys::In::Key(key, mods) => { let _ = tx.send(Ev::K(KeyEvent { key, mods })); }
                            keys::In::Paste(s) => { let _ = tx.send(Ev::Paste(s)); }
                            keys::In::Skip => {}
                        }
                        continue;
                    }
                }
            }
            if pending.starts_with(b"\x1b[<") {
                let Some(end) = pending.iter().position(|&c| c == b'M' || c == b'm') else { break };
                let body = String::from_utf8_lossy(&pending[3..end]).to_string();
                let press = pending[end] == b'M';
                pending.drain(..=end);
                let v: Vec<f32> = body.split(';').filter_map(|p| p.parse().ok()).collect();
                if v.len() == 3 && (v[0] as u32) & 0b1100_0011 == 0b0100_0000 && press { // the wheel: 64 up, 65 down
                    let _ = tx.send(Ev::Wheel(v[1], v[2], -40.0));
                } else if v.len() == 3 && (v[0] as u32) & 0b1100_0011 == 0b0100_0001 && press {
                    let _ = tx.send(Ev::Wheel(v[1], v[2], 40.0));
                } else if v.len() == 3 && (v[0] as u32) & 0b1110_0011 == 0b0010_0000 && press { // left button dragged (1002)
                    let _ = tx.send(Ev::Move(v[1], v[2]));
                } else if v.len() == 3 && (v[0] as u32) & 0b1110_0011 == 0 { // left button, no drag
                    let _ = tx.send(if press { Ev::Down(v[1], v[2]) } else { Ev::Up(v[1], v[2]) });
                }
                continue;
            }
            if matches!(pending[0], b'y' | b'n' | b'd' | b'\r') {
                sheet::KEYS.lock().unwrap().push(pending.remove(0));
                let _ = tx.send(Ev::Key);
                continue;
            }
            if pending[0] == 0x1b && pending.len() < 3 { break; } // maybe the start of a report
            pending.remove(0);
        }
    }
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[((b[0] & 3) << 4 | b[1] >> 4) as usize] as char);
        out.push(if c.len() > 1 { T[((b[1] & 15) << 2 | b[2] >> 6) as usize] as char } else { '=' });
        out.push(if c.len() > 2 { T[(b[2] & 63) as usize] as char } else { '=' });
    }
    out
}

/// Rune composes with premultiplied alpha; a PNG holds straight alpha. Undo the
/// multiplication where a pixel is partly see-through, or its edges come out dark.
fn straight_alpha(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 0 || a == 255 { continue; }
        for ch in &mut px[..3] { *ch = ((*ch as u32 * 255 + a / 2) / a).min(255) as u8; }
    }
}

fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut wr = enc.write_header().expect("png header");
        wr.write_image_data(rgba).expect("png data");
    }
    out
}

/// Shows a PNG over the whole pane as image `id`, then drops image `old`.
fn show(out: &mut impl Write, png: &[u8], id: u32, old: u32, p: Pane) {
    let b64 = base64(png);
    let mut rest = b64.as_str();
    let mut first = true;
    let _ = write!(out, "\x1b[H");
    while !rest.is_empty() {
        let (chunk, tail) = rest.split_at(rest.len().min(4096));
        rest = tail;
        let more = if rest.is_empty() { 0 } else { 1 };
        if first {
            let _ = write!(out, "\x1b_Ga=T,f=100,i={id},p=1,q=2,C=1,c={},r={},m={more};{chunk}\x1b\\", p.cols, p.rows);
            first = false;
        } else {
            let _ = write!(out, "\x1b_Gm={more};{chunk}\x1b\\");
        }
    }
    if old != 0 { let _ = write!(out, "\x1b_Ga=d,d=I,i={old},q=2\x1b\\"); }
    let _ = out.flush();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("sheet") => {
            let path = args.get(1).cloned().unwrap_or_else(|| "-".into());
            let raw = if path == "-" { let mut s = String::new(); let _ = std::io::stdin().read_to_string(&mut s); s }
                else { std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("rexpane: {path}: {e}"); std::process::exit(2) }) };
            let s = sheet::Sheet::from_json(&raw).unwrap_or_else(|e| { eprintln!("rexpane: {e}"); std::process::exit(2) });
            host(s, sheet::view, sheet::describe, |rt| { let mut ch = false; rt.update(|s, _| ch = sheet::tick(s)); ch }, || {});
            let a = *sheet::ANSWER.lock().unwrap();
            println!("{}", a.unwrap_or("none"));
            std::process::exit(match a { Some("allow") => 0, Some("deny") => 1, _ => 2 });
        }
        Some("surface") => {
            let live = args.get(1).map(String::as_str) == Some("--live");
            let path = args.get(if live { 2 } else { 1 }).cloned().unwrap_or_else(|| "-".into());
            let raw = if path == "-" { let mut s = String::new(); let _ = std::io::stdin().read_to_string(&mut s); s }
                else { std::fs::read_to_string(&path).unwrap_or_else(|e| { eprintln!("rexpane: {path}: {e}"); std::process::exit(2) }) };
            let mut s = surface::Surface::from_json(&raw).unwrap_or_else(|e| { eprintln!("rexpane: {e}"); std::process::exit(2) });
            if live { s = s.live(path.clone().into()); }
            host(s, surface::view, surface::describe, |rt| { let mut ch = false; rt.update(|s, _| ch = surface::tick(s)); ch }, || {});
            let a = surface::ANSWER.lock().unwrap().clone();
            println!("{}", a.as_deref().unwrap_or("none"));
            std::process::exit(match a.as_deref() { Some("allow") => 0, Some("deny") => 1, _ => 2 });
        }
        Some("activity") => host(activity::Board::default(), activity::view, activity::describe, |_| false, || {}),
        Some("dashboard") => host(cases::Dash, cases::dash_view, |_| String::new(), |_| false, || {}),
        Some("doc") => {
            let doc = if args.get(1).map(String::as_str) == Some("--follow") {
                cases::Doc::follow(args.get(2).cloned().unwrap_or_default().into())
            } else {
                cases::Doc::open(args.get(1).cloned().unwrap_or_else(|| "case.dok".into()).into())
            };
            host(doc, cases::doc_view, |d| format!("doc {} bytes", d.body.len()), cases::doc_tick, || {});
        }
        Some("cases") => {
            let root = args.get(1).cloned().unwrap_or_else(|| std::env::temp_dir().join("rexpane-cases").display().to_string());
            let layout = std::rc::Rc::new(std::cell::RefCell::new(cases::Layout::new(root.into())));
            let (sync, close) = (layout.clone(), layout);
            host(cases::List::default(), cases::list_view, |l| format!("sel={:?}", l.sel), move |rt| sync.borrow_mut().sync(rt), move || close.borrow_mut().close());
        }
        _ => host(State::default(), view, |s| format!("lights={} fan={} presses={}", s.lights, s.fan, s.presses), |_| false, || {}),
    }
}

/// Runs a Rune view in this terminal pane until q is pressed.
/// `tick` runs between frames and says whether it changed the state; `done` runs on the way out.
fn host<S: 'static>(state: S, view: fn(&S, &mut Cx<S>) -> El, describe: fn(&S) -> String, mut tick: impl FnMut(&mut Runtime<S>) -> bool, mut done: impl FnMut()) {
    // Raw mode, the alternate screen, no cursor, and mouse reports in pixels where supported.
    let mut saved: libc::termios = unsafe { std::mem::zeroed() };
    unsafe { libc::tcgetattr(0, &mut saved) };
    let mut raw = saved;
    unsafe { libc::cfmakeraw(&mut raw); libc::tcsetattr(0, libc::TCSANOW, &raw) };
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b[?1049h\x1b[?25l\x1b[2J\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?1016h");
    let typing = surface::TYPING.load(std::sync::atomic::Ordering::Relaxed);
    if typing { let _ = write!(out, "\x1b[>1u\x1b[?2004h"); }
    let _ = out.flush();

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || read_input(tx));

    // Terminals report a pane's size in different units: Rex on the Mac in points, Rex on
    // iPad and iPhone and kitty on a Retina screen in pixels. A terminal cell is 14 to 25
    // points tall, so its reported height tells the unit (1, 2 or 3 reported units a point);
    // REXPANE_UNIT fixes it instead. The picture is drawn at REXPANE_SCALE pixels a point
    // (at least the screen's own), so it stays sharp.
    let env_f = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).filter(|v: &f32| *v > 0.0).unwrap_or(d);
    // REXPANE_ZOOM below 1 draws everything smaller (more fits), above 1 larger; the
    // picture keeps the pane's size and sharpness.
    let zoom = env_f("REXPANE_ZOOM", 1.0).clamp(0.5, 2.0);
    let fixed_unit = std::env::var("REXPANE_UNIT").ok().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0);
    let device = move |p: Pane| fixed_unit.unwrap_or_else(|| {
        let cell = p.hpx as f32 / p.rows as f32;
        if cell < 30.0 { 1.0 } else if cell < 50.0 { 2.0 } else { 3.0 }
    });
    // iPad and iPhone (panes reported in screen pixels) are touched and read at arm's length:
    // they draw REXPANE_TOUCH_ZOOM (1.15) larger. Kitty on a Retina Mac reports pixels too;
    // set REXPANE_UNIT there.
    let touch_zoom = env_f("REXPANE_TOUCH_ZOOM", 1.15).clamp(0.5, 2.0);
    let zoom = move |p: Pane| if device(p) >= 2.0 { zoom * touch_zoom } else { zoom };
    let unit = move |p: Pane| device(p) * zoom(p);
    let scale = move |p: Pane| env_f("REXPANE_SCALE", 2.0).max(device(p)) * zoom(p);
    let img = move |p: Pane| (((p.wpx as f32 / unit(p)) * scale(p)) as u32, ((p.hpx as f32 / unit(p)) * scale(p)) as u32);
    let mut p = pane();
    let size = move |p: Pane| (p.wpx as f32 / unit(p), p.hpx as f32 / unit(p));
    let mut rt = Runtime::new(state, view, size(p), Env { system_dark: true, scale: scale(p) });
    // Text draws without macOS font smoothing's dilation (lighter strokes, as browsers draw
    // `-webkit-font-smoothing: antialiased`); REXPANE_SMOOTH=on brings it back.
    if !std::env::var("REXPANE_SMOOTH").is_ok_and(|v| v == "on") { rt.set_font_smoothing(rune::FontSmoothing::Off); }
    // Copies (Cmd+C, or a finished selection) land in a clipboard of our own and go to the
    // terminal as OSC 52, which puts them on the clipboard of the device you're on.
    let board = rune::clipboard::memory();
    rt.use_clipboard(&board);
    // What `board` last held, so a Cmd+C goes out once.
    let mut board_seen: Option<String> = None;
    let copy = |out: &mut std::io::Stdout, t: String| {
        let _ = write!(out, "\x1b]52;c;{}\x07", base64(t.as_bytes()));
        let _ = out.flush();
    };
    // Clear to nothing, so what a view leaves unpainted shows the pane behind the picture.
    rt.set_transparent(true);
    let gpu = Gpu::headless();
    let format = rune::render::OFFSCREEN_FORMAT;
    let mut renderer = Renderer::new(&gpu.device, format);
    let mut target = { let (w, h) = img(p); Offscreen::new(&gpu.device, w, h) };

    // A click arrives in pixels (mode 1016) or, where that isn't supported, in cells.
    let to_points = |p: Pane, x: f32, y: f32| {
        let cells = x <= p.cols as f32 && y <= p.rows as f32;
        let (px, py) = if cells {
            ((x - 0.5) * p.wpx as f32 / p.cols as f32, (y - 0.5) * p.hpx as f32 / p.rows as f32)
        } else { (x, y) };
        (px / unit(p), py / unit(p))
    };

    let (mut id, mut frames, mut draw_ms) = (0u32, 0u32, 0.0f64);
    let mut last_png: Vec<u8> = Vec::new();
    let mut sent = 0u32;
    let mut last = Instant::now();
    let mut dirty = true;
    let mut animating = true;
    'run: loop {
        // Wait for input when nothing moves; otherwise keep to about 60 frames a second.
        let wait = if animating || dirty { Duration::from_millis(0) } else { Duration::from_millis(150) };
        let mut got = rx.recv_timeout(wait).ok();
        while let Some(ev) = got {
            match ev {
                Ev::Quit => break 'run,
                Ev::Down(x, y) => { let (x, y) = to_points(p, x, y); rt.pointer_move(x, y); rt.pointer_down(x, y); }
                Ev::Move(x, y) => { let (x, y) = to_points(p, x, y); rt.pointer_move(x, y); }
                Ev::Up(x, y) => {
                    let (x, y) = to_points(p, x, y);
                    rt.pointer_up(x, y);
                    // Finishing a selection copies it, as in a terminal: Rex may keep Cmd+C.
                    if let Some(t) = rt.selected_text().filter(|t| !t.trim().is_empty()) { copy(&mut out, t); }
                }
                Ev::Wheel(x, y, dy) => { let (x, y) = to_points(p, x, y); rt.wheel(x, y, dy); }
                Ev::Key => {}
                Ev::K(k) => rt.key(k),
                Ev::Paste(s) => rt.paste(s),
            }
            dirty = true;
            got = rx.try_recv().ok();
        }
        if tick(&mut rt) { dirty = true; }
        // A Copy button's text goes every time.
        if let Some(t) = surface::COPY.lock().unwrap().take() { copy(&mut out, t); }
        // Cmd+C lands in `board` when the runtime flushes its clipboard writes.
        if let Some(t) = board.text().map(|t| t.to_string()) && board_seen.as_deref() != Some(t.as_str()) {
            board_seen = Some(t.clone());
            copy(&mut out, t);
        }
        if sheet::QUIT.load(std::sync::atomic::Ordering::Relaxed) { break 'run; }
        let now_pane = pane();
        if now_pane != p {
            p = now_pane;
            rt.set_viewport(size(p), scale(p));
            target = { let (w, h) = img(p); Offscreen::new(&gpu.device, w, h) };
            let _ = write!(out, "\x1b[2J");
            dirty = true;
        }
        if !(animating || dirty) { last = Instant::now(); continue; }

        let dt = last.elapsed().as_secs_f64().min(0.1);
        last = Instant::now();
        let t0 = Instant::now();
        animating = rt.frame(dt);
        let t_view = t0.elapsed().as_secs_f64() * 1000.0;
        renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
        renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, &rt.instances, img(p));
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        renderer.draw(&mut enc, &target.view, rt.clear_color());
        target.copy(&mut enc);
        gpu.queue.submit([enc.finish()]);
        let mut rgba = target.read(&gpu.device);
        straight_alpha(&mut rgba);
        let t_gpu = t0.elapsed().as_secs_f64() * 1000.0;
        let (iw, ih) = img(p);
        let png = png_bytes(iw, ih, &rgba);
        let t_png = t0.elapsed().as_secs_f64() * 1000.0;
        if let Some(path) = std::env::var_os("REXPANE_SNAP") { let _ = std::fs::write(path, &png); }
        if png != last_png {
            let old = id;
            id = if id == 1 { 2 } else { 1 };
            show(&mut out, &png, id, old, p);
            sent += 1;
        }
        draw_ms += t0.elapsed().as_secs_f64() * 1000.0;
        let png_kb = png.len() / 1024;
        last_png = png;
        if let Some(path) = std::env::var_os("REXPANE_LOG")
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
        {
            let t_all = t0.elapsed().as_secs_f64() * 1000.0;
            let _ = writeln!(f, "frame {frames} {} pane={}x{}px png={}KB sent={sent} ms: view {:.1} gpu {:.1} png {:.1} send {:.1} animating={animating}",
                describe(&rt.state), p.wpx, p.hpx, png_kb, t_view, t_gpu - t_view, t_png - t_gpu, t_all - t_png);
        }
        frames += 1;
        dirty = false;
        if let Some(left) = Duration::from_millis(16).checked_sub(last.elapsed()) { std::thread::sleep(left); }
    }

    done();
    if typing { let _ = write!(out, "\x1b[<u\x1b[?2004l"); }
    let _ = write!(out, "\x1b_Ga=d,d=A,q=2\x1b\\\x1b[?1016l\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?25h\x1b[?1049l");
    let _ = out.flush();
    unsafe { libc::tcsetattr(0, libc::TCSANOW, &saved) };
    if frames > 0 {
        println!("rexpane: {frames} frames, {:.1} ms each to draw, encode and send ({}x{} px)", draw_ms / frames as f64, p.wpx, p.hpx);
    }
}
