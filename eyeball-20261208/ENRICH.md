# ENRICH — qudit GUI visual enrichment (Owner ruling 2026-12-08 23:36 PT)

Commission: every catalogue item gains (1) an image, (2) an
explanation of what it is, and (3) its metrics with a per-metric
tier indication (top / mid / bottom) against its own class, in the
night theme, under the FIX.md borrow discipline. This record is the
census the design derived from, the tier rule as implemented, the
image route, and the gates. Frame class for all captures below:
**construction** (Xvfb captures of the running app, hatch seat).

## Phase 0 census (firsthand, from `catalog/*.toml` + `model.rs`)

58 catalogue items: **53 parts + 5 laptops**, across 20 part
categories + the laptop selector.

| Category | Items | Spec fields the records actually carry |
|---|---|---|
| cpu | 4 | cores, socket, tdp_w, ecc_support |
| motherboard | 4 | chipset, socket, form_factor, memory_slots, memory_gen, pcie_slots, m2_slots, lane_budget, lane_note, has_bmc, ecc_support |
| memory | 3 | capacity_gb, generation, sticks, ecc |
| gpu | 3 | vram_gb, tdp_w, length_mm |
| storage | 3 | capacity_gb, interface (nvme/sata) |
| cooler | 3 | tdp_rating_w, height_mm, sockets[] |
| power_supply | 3 | wattage |
| case | 3 | max_form_factor, max_gpu_length_mm, max_cooler_height_mm, rack_units |
| nic | 3 | ports, port_speed, lanes |
| transceiver | 2 | port_speed |
| network_switch | 2 | ports, port_speed, cage_uplinks, uplink_speed |
| ups | 2 | va_rating |
| laptop_module | 8 | module_kind, compatible_systems[] |
| operating_system, monitor, keyboard, mouse, accessory, rack, pdu | 2/2/1/1/2/1/1 | **none** — `Spec::Plain`: name, maker, price, source only |
| laptops | 5 | ram/storage/battery/wifi as cited serviceability facts |

**There is no description field anywhere in the data.** Every part
record carries `source` (a citation string) — the detail pane shows
it under the metrics as the listing of record. Explanations are
therefore authored from the spec fields above, in code, per spec
variant (`crates/qudit-core/src/enrich.rs`): a fact not in the
record does not appear. Plain categories get a category-role
sentence plus the explicit note that v1 records no engine-checked
specification for them, directing the buyer to the cited listing —
no specifications were invented for them. Laptop explanations are
built on the selector's own axis (serviceability kinds), with the
UNVERIFIED caveat stated in the text.

## Tier rule (as implemented in `qudit_core::enrich::tier_for`)

Within the part's own category, a metric's values are ranked by
**midpoint-rank tertile**: score = (2·less + (equal − 1)) /
(2·(n − 1)), where `less` counts peers strictly worse (direction
applied) and `equal` counts peers sharing the value, itself
included. Score ≥ 2/3 → **TOP**, ≥ 1/3 → **MID**, else **BOTTOM**,
computed in exact integer arithmetic (3·num vs 2·den / den). Ties
share a tier. **No chip is shown** when the category has fewer than
2 items or all peers share the value (no spread) — a fabricated
tier would be a false claim about the class. Worked consequences
in the real catalogue: all four motherboards carry 4 memory slots,
so Memory slots shows no chip anywhere; the two 65 W CPUs tie at
TOP for TDP; single-item categories (keyboard, mouse, rack, pdu)
show Price with no chip.

Directions per metric — **higher is better**: cores, VRAM,
capacity (memory, storage), wattage, cooler TDP rating, case GPU /
cooler clearances, motherboard lane budget / PCIe slots / M.2
slots / memory slots, NIC & switch ports, port speed (ranked by
Gbps: 1G = 1, 10G = 10, 25G = 25), UPS VA rating. **Lower is
better**: TDP (CPU, GPU) and **Price** (tiered in every category
and for laptops). **Shown untiered** (fit facts / consumption, not
class merit): GPU length, cooler height, memory sticks, NIC PCIe
lanes, switch cage uplinks (when present), case rack units (when
present). Laptops: Price is the only tiered metric; serviceability
is prose, not a metric.

Chips are painted from the Theme global only: TOP = charcoal text
on electric blue, MID = electric-blue text on selection blue,
BOTTOM = muted text on background with a face border — the same
≥ 4.5:1 pairings the FIX record verified.

## Image route

Per-part AI generation was rejected at census scale (58 items,
one night, consistency risk); scraped vendor photography is barred
(licence). **Route taken, for every item**: per-part **schematic
PNGs** drawn by an in-tree deterministic generator
(`crates/qudit-gui/src/bin/gen-part-images.rs`, a build-time bin,
not a shipped surface) in the night treatment — electric-blue line
work on charcoal with the blueprint grid — whose geometry is
driven by the part's real spec fields: a CPU's core grid has one
cell per core, a motherboard's slot lines count its PCIe/M.2/memory
slots, a GPU's card length scales with `length_mm` and its blocks
count VRAM, a switch's port squares count its ports, and so on.
Each schematic carries a data tag from the record (e.g. `24C 253W`,
`24GB 450W`, chipset, `1500VA`). **Plus** per-category plates
(21: the 20 categories + the laptop selector) from the same
drawing system, shown in the detail pane when nothing is selected.
Thumbnail variants (`<id>.thumb.png`) are the same drawing dilated
then downscaled, so row-size line work stays legible.

Assets are build artefacts in the tree:
`crates/qudit-gui/assets/parts/` (58 full + 58 thumbs) and
`crates/qudit-gui/assets/categories/` (21 plates), 1.3 MB total,
regenerated by `cargo run -p qudit-gui --bin gen-part-images --
--catalog catalog --out crates/qudit-gui/assets`. The GUI decodes
them at runtime via the `image` crate into Slint images (cached
per id); the asset directory resolves via `QUDIT_ASSET_DIR` or the
crate tree. Nothing is written to the user's home at runtime (no
cache exists to place; were one added it would follow the XDG
standard). A missing image degrades to an empty image, never a
failure.

## Layout / interaction changes

The window grows to 1580×840 and gains a **Details pane** between
the parts list and the build pane (the three-pane integration is
otherwise unchanged): parts rows gain thumbnails; **clicking a
part now selects it** (details) instead of adding it; the detail
pane shows the large schematic, maker + name, category · price,
the explanation, the metric table with tier chips, the record's
source citation, and an **Add to build** button (the ExportButton
idiom) that performs the add. With no selection the pane shows the
active category's plate. All new callbacks (`part-chosen` reworked,
`add-chosen` new, callback wiring extracted to `wire_callbacks`)
follow the FIX borrow discipline: no host borrow is live across a
window call; `refresh_with_ids` owns its one borrow. Text elides as
before. `--script` mode and the TUI are untouched.

Files changed: `crates/qudit-core/src/enrich.rs` (new),
`crates/qudit-core/src/lib.rs`, `crates/qudit-core/tests/
enrich_tiers.rs` (new), `crates/qudit-gui/Cargo.toml` (`image`
dependency + the generator bin target), `crates/qudit-gui/src/
main.rs`, `crates/qudit-gui/src/bin/gen_part_images.rs` (new),
`crates/qudit-gui/ui/app.slint`, `crates/qudit-gui/assets/` (new).
No pushes; git state as found (tree uncommitted, all untracked).

## Gates (hatch seat, pinned nightly-2026-10-30, `RUSTC_WRAPPER=`)

- `cargo build --workspace` — PASS.
- `cargo fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets` — **0 warnings**
  (pedantic set as configured in the tree; the generator's pixel
  casts and glyph table carry scoped, commented allows).
- `cargo test --workspace` — **56/56** (44 baseline + 12 new
  tier-rule tests in `enrich_tiers.rs`: n=3 and n=2 tertile edges,
  exact 1/3 and 2/3 boundary scores at n=4, lower-better flip, ties
  sharing a tier, no-spread → no tier, single-item → no tier, and
  real-catalogue assertions incl. the all-equal motherboard memory
  slots and the laptop price order).
- Scripted click-through (Xvfb + XTest driver, extended through
  the detail view, one clean run): category view with thumbnails →
  select CPU → detail with chips → **Add** (total $0.00 → $469.00)
  → GPU category → select GPU → detail → **remove build line**
  (total → $0.00) → Laptop Selector → laptop detail → **export**
  (quote.txt + quote.json written, consistent with the final
  build). App alive at every step; **0 panics** in the app log.

## Captures (construction class, this directory)

- `06a-category-with-images.png` — CPU category: thumbnail rows + CPU plate in the detail pane.
- `06b-detail-cpu.png` — Intel Core i9-14900K detail: schematic, explanation, Cores TOP / TDP BOTTOM / Price BOTTOM.
- `06c-after-add.png` — after Add: build total $469.00.
- `06d-gpu-category.png` — Graphics Cards category with the GPU plate.
- `06e-detail-gpu.png` — AMD Radeon RX 7900 XTX detail: VRAM TOP / TDP MID / Length untiered / Price MID.
- `06f-after-remove.png` — after removing the build line: total $0.00.
- `06g-detail-laptop.png` — Framework Desktop detail: serviceability explanation, Price TOP.
- `06h-after-export.png` — after export (quote files written).

## Remainders

- The schematics are spec-driven line art, not product renders —
  that is the commissioned fallback shape (per-category plates +
  per-part schematic treatment), applied uniformly to all 58 items
  rather than per-part illustration.
- Thumbnail legibility is handled by dilation; at row size the
  schematics read as glyphs, with the full drawing one click away
  in the detail pane.

## OWNER EYE VERDICT — 2026-12-09 05:47 PT

Matt, main chat: **the enrichment is a KEEPER.** The night-theme catalogue with spec-driven schematic images, authored explanations, and mechanical tiers stands as built (captures 06a-06h of record).
