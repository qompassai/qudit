# qudit GUI — eyeball capture (2026-12-08)

**Class: CONSTRUCTION.** These are captures of the real running app,
taken for the Owner's eye verdict. They are not finished-class
presentation material.

## Route taken

Hatch, under a virtual display — the route that actually worked:

- The tree was rebuilt in place on hatch first, so the binary is
  provably the current source: `cargo build -p qudit-gui` PASS
  (pinned toolchain nightly-2026-10-30 per `rust-toolchain.toml`;
  `RUSTC_WRAPPER=` empty per the seat's sccache note in RECORD.md;
  the sandbox clang symlinks were restored with
  `~/workspace/bin/ensure-sandbox-clang` before the build).
  Binary: `target/debug/qudit`,
  sha256 `d5bfa2ca93d2fce57eda3e84dfb3ff93c2575bf5ec13f24c0bd5ca3fe4e210f2`.
- Display: Xvfb at exactly 1220×740 (the window size `app.slint`
  declares), screenshot via `ffmpeg` x11grab with the pointer not
  drawn. The hatch VM lacked three X runtime libraries
  (`libxkbcommon-x11`, `libxcb-xkb`, plus `libXtst` for synthetic
  clicks); the Ubuntu archive .debs were extracted into a scratch
  directory and used through `LD_LIBRARY_PATH` only — no system
  install, and nothing in qudit's code or tree was touched.
- A primo build was attempted first (source copied to a primo seat;
  broker CPU class). The CPU class lock stayed held through 11+
  admission attempts over ~4 minutes (rc=3 every time, never
  bypassed); the retry loop was stopped once the hatch route worked,
  and the primo seat copy was removed at task end.

## Build state

The source tree has **no commit**: it is a git-initialised tree with
every file untracked (verified — `git rev-parse HEAD` fails). GUI
sources of record for this capture:

- `crates/qudit-gui/src/main.rs` sha256
  `324f9ba51e6768e1bced945e53f1ea64e24e17b7f80f62b01000d2569ac09008`
- `crates/qudit-gui/ui/app.slint` sha256
  `a2adf87dbc6b565aecfc4745e861df2e58c97d2376af6f62a4a2fb2c468ead80`

## Screen census (from source, before capturing)

The GUI is **one window** (`AppWindow`, 1220×740) with three panes
in a single integrated screen — there are no separate screens or
pages in the app:

1. Categories — 20 part categories plus a Laptop Selector entry.
2. Parts catalogue for the active listing ("click to add").
3. Build summary — build lines, total, verdict, and the
   "Export quote (quote.txt + quote.json)" button.

Alternate catalogues (every non-CPU category, the Laptop Selector),
a populated build, and the post-export status are *states of this
one window*, reached only by clicking.

## Captured

- `01-home-builder-catalogue-summary-initial.png` — 1220×740,
  sha256 `645efbc0072779384f6707d3017323229fab4966ac24523489b4dae41546af68`.
  The initial state, all three panes in one frame: CPU category
  active, the 4-part CPU catalogue, empty build, total $0.00,
  verdict "COMPATIBLE / Estimated draw: 0 W · PCIe lanes 0 of 0",
  export button, and the initial status line "Select a category,
  click parts to add them."
  Visible in the capture itself: part detail lines are clipped at
  the parts pane's right edge (the source strings are wider than
  the 430px column).

## Not reachable — reported, not faked

Every state past the first click is currently unreachable, because
the app crashes on the first interaction. Reproduced twice on the
final binary above, from fresh launches:

- Click **Laptop Selector** (category list): panic
  `RefCell already mutably borrowed` at
  `crates/qudit-gui/src/main.rs:349` (inside `refresh_with_ids`),
  process exits 101.
- Click the **first CPU part row**: the same panic, same line.

So the Laptop Selector catalogue, all non-CPU catalogues, a
populated build/summary state, and build-line removal could not be
captured: the interactions that reach them kill the process before
the new state renders. Per the commission, no code was changed and
no state was synthesised; the defect is reported here as found
(investigate-and-reproduce: two distinct click targets, same panic,
same line).

One environmental note: the app's stderr carries a warning about
watching xdg desktop settings (no D-Bus session under Xvfb). That
is VM session noise, not app state, and does not appear in the
capture.
