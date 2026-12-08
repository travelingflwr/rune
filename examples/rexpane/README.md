# rune-pane: a Rune app living in a Rex pane

An experiment from 2026-11-12. Rune (github.com/anomalyco/rune) draws each
frame offscreen on the GPU. The frame goes to the terminal as a
kitty-graphics image sized to the pane, and mouse clicks and the wheel go
back to Rune as pointer events. Springs animate at the terminal's pace.

Views:

- the default: two switches on a card;
- `activity`: the Activity board with made-up agents. Tabs filter, and
  Allow or Deny answers the first request;
- `cases [FOLDER]`: a case workspace in three panes, with made-up cases.
  This pane is the case list. Until a case is picked, a dashboard fills the
  rest. Picking a case closes the dashboard and opens Claude Code in the
  case's folder (middle) and the case's `case.dok` (right). The document
  pane rereads the file when it changes, so an agent's edits show as
  they're saved. `dashboard` and `doc FILE` are the views it opens.

![The Activity board drawn by Rune](activity-board.png)

## Build and run

It builds inside a checkout of Rune (tested at rev `d671535`), as one more
example in its workspace:

```sh
git clone https://github.com/anomalyco/rune && cd rune
cp -r /path/to/rune-pane examples/rexpane
# add "examples/rexpane" to the members list in Cargo.toml
RUSTFLAGS="-C debuginfo=0" cargo build -p rexpane --release
target/release/rexpane            # or: target/release/rexpane activity
```

`RUSTFLAGS` is set because Rune's own settings ask for a linker that
Homebrew's Rust doesn't ship; setting it makes cargo ignore them. Press q
to quit.

## What it showed

- It works: clicks land on the right element, and the switch's spring plays.
- The release binary is 24 MB.
- It needs a GPU even with no window (Metal on a Mac). Untested on a Linux
  server.
- Timings on an M-series Mac, per frame once warm: about 2 ms to run the
  view, 3 ms on the GPU, 2 ms to encode the PNG, 5 ms to write it out. The
  first frame's view takes about 45 ms (text is laid out and glyphs drawn
  for the first time), on top of about 300 ms to start the GPU.
- A spring keeps "animating" for a long tail: one click produced about 130
  frames, each a whole picture. That's 30 MB through the terminal for one
  press, and is the first thing to fix.
- Each frame is sent as a whole PNG (about 50 KB for the switches, 250 KB
  for the board at 846x1785 pixels). Fine locally; over a slow link a real
  renderer would send only what changed.

## Not done

- Keyboard input and text fields.
- Reading the pane's real scale: it assumes 2x.
- Driving the view from a surface document. The views here are Rust.

Copyright (c) 2026 Amy D (Travelingflwr).
