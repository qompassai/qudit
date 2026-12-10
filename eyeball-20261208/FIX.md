# qudit GUI — click-panic fix + night theme (2026-12-08)

**Class: CONSTRUCTION.** Post-fix captures of the real running app,
taken for the Owner's eye verdict, same discipline as CAPTURE.md.

## 1. Confirmed cause (investigated and reproduced before any fix)

Reproduced firsthand on the capture lane's binary (sha256
`d5bfa2ca…`, built from the unmodified source): one synthetic click
on the Laptop Selector row → process exits 101 with

```
thread 'main' panicked at crates/qudit-gui/src/main.rs:349:22:
RefCell already mutably borrowed
```

Cause, confirmed against the source: every interaction callback in
`run_gui` took `host_cb.borrow_mut()` and **held the `RefMut` guard
across its call to `refresh_with_ids`**, and `refresh_with_ids`
borrows the same `RefCell<Host>` (line 349, `host.borrow()`). Any
borrow attempted while a `RefMut` is live panics with exactly this
message. The first click of any kind therefore killed the app —
the initial window rendered only because the one pre-`run()` call
to `refresh_with_ids` happens with no borrow held.

Census of the pattern (the `RefCell<Host>` exists only in
`crates/qudit-gui/src/main.rs`; the TUI holds no `RefCell`):

| Callback | Held borrow across | Panicked? |
|---|---|---|
| `on_category_chosen` | `refresh_with_ids` | yes |
| `on_part_chosen` | `refresh_with_ids` | yes |
| `on_build_line_chosen` | `refresh_with_ids` | yes |
| `on_export_quote` | `app.set_status_text` (no host re-entry) | no — same shape, cured for uniformity |

## 2. The cure (pattern, not patch)

Borrow discipline, now stated in a comment at the first callback
and followed by all four: **a host borrow is never live across a
call into the window.** Each callback mutates the host inside a
bare block, the guard drops at the block's end, and only then does
the callback touch the window / call `refresh_with_ids`.
`refresh_with_ids` itself was restructured from three sequential
borrows (borrow → borrow_mut → borrow) to **one** `borrow_mut`
that syncs `current_ids` and calls `refresh(app, &h)` under it, so
the function owns its borrow end-to-end and its contract is
"callers hold no borrow" — the class cannot recur at a sibling
callback without visibly breaking the stated discipline.

## 3. Clipped part-detail lines — separate verdict: CURED

The parts rows' detail strings (a part's `source` citation; the
laptop fact string) are wider than the 430px column and rendered
with the default clip overflow, so they ran off the pane's edge
mid-word. Cure, in the file's own idiom: `overflow: elide` on the
parts rows' name and detail `Text` (and on the build-line `Text`,
the same one-line row shape). Verified in the re-captures: detail
lines now end in a clean "…" at the pane edge (e.g. "253W maximum
turbo …", "AM5, DDR5 EC…") instead of clipping.

## 4. Night theme (Owner amendment, 2026-12-08 23:19 PT)

The app had no theme mechanism; the smallest surface carrying one
is a `Theme` global in `app.slint`, and night mode is the default
(and only) appearance. Every colour the app paints comes from it:

| Role | Value | On | Contrast |
|---|---|---|---|
| text (electric blue) | `#7DF9FF` | background `#2B2B2B` | **11.37 : 1** |
| muted (secondary text) | `#57C7D4` | background `#2B2B2B` | **7.10 : 1** |
| text | `#7DF9FF` | selection `#1F4E5F` | **7.29 : 1** |
| text | `#7DF9FF` | face `#36454F` | **7.95 : 1** |
| muted | `#57C7D4` | selection `#1F4E5F` | **4.55 : 1** |

(ratios computed from the WCAG relative-luminance formula; the
primary pairing clears the ≥ 4.5 : 1 bar by 2.5×, and every
pairing actually rendered clears it too.)

Applied across all three panes and states: window background,
headers, category rows + selected-row highlight, part names and
muted detail lines, build lines, total, verdict block, status
line, and the export button.

One platform limit, stated plainly: in Slint 1.19.1 the
std-widgets `Palette` cannot be recoloured by the app — its colour
properties are `out`-only bindings to the style palette, .slint
cannot assign a global's properties (attempting it is a compile
error, verified), and the generated Rust API exports only
`AppWindow` / `PartRow` / `Theme`. So the std `Button` — the one
widget that painted from `Palette` — was replaced by an
`ExportButton` in the file's own dominant idiom (Rectangle +
TouchArea, exactly how every list row here is already built),
painted from `Theme` (face at rest, selection colour while
pressed). The only `Palette`-painted pixels remaining in the app
are the list scrollbars; no scrollbar appears in any captured
state (no list overflows at the captured contents), and on the
Owner's desktop the fluent scrollbar follows the system scheme.

## 5. Gates (hatch seat, pinned nightly-2026-10-30, `RUSTC_WRAPPER=`)

- `cargo build --workspace` — PASS.
- `cargo fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets` — 0 warnings, 0 errors.
- `cargo test --workspace` — **44/44 PASS** (13 core controls +
  26 pricing contracts + 3 parity + 2 TUI), the recorded count.
- **Interaction probe** (the regression gate for this defect):
  the Xvfb + XTest driver from the capture route, extended to a
  full pass — all 21 category rows clicked in sequence, parts
  selected into the build (CPU row; a second CPU select replaces
  the first per core `Session` semantics), a laptop selected via
  the Laptop Selector, a build line removed (total fell
  $1,568.00 → $469.00, status "Removed one line."), and the export
  button clicked (quote.txt + quote.json written). The process was
  alive at every one of the 40 aliveness checks across both probe
  runs, and its stderr carries no panic — only the known xdg
  D-Bus session noise. Pre-fix, the same driver's first click
  reproduced the panic (§1).

## 6. Re-captures (post-fix, night theme, pointer not drawn)

In this directory:

- `02-initial-night.png` — sha256 `ba3f4e63…` — the initial
  window: CPU catalogue, empty build, $0.00, COMPATIBLE · 0 W.
- `03-motherboard-catalogue-night.png` — sha256 `8f56efe1…` —
  a non-CPU catalogue (Motherboard), its row highlighted.
- `04-populated-build-night.png` — sha256 `3451de77…` —
  populated build: i9-14900K + Framework Desktop laptop,
  total $1,568.00, verdict COMPATIBLE, 328 W.
- `05-after-remove-night.png` — sha256 `d8351f10…` — after
  removing the laptop line: total $469.00, "Removed one line."

## 7. State

Sources after the fix: `crates/qudit-gui/src/main.rs` sha256
`e4161458…`; `crates/qudit-gui/ui/app.slint` sha256 `89ffef68…`;
rebuilt `target/debug/qudit` sha256 `aef308f7…`. Changed files:
only those two sources, plus the captures and this record in
`eyeball-20261208/`. Git state left as found (initialised,
uncommitted); no pushes. The probe ran the app from a scratch
cwd, so no quote files or other artefacts landed in the tree.
The X libraries for the capture route were re-fetched as .debs
from deb.debian.org (archive.ubuntu.com is 403 through this
seat's egress proxy) and used via `LD_LIBRARY_PATH` from
`/tmp/qudit-xlibs` only — no system install.
