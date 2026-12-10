# qudit — build record, tranche 1 (2026-12-07)

## Name

**qudit** (pronounced KYOO-dit; a quantum unit of d levels) — ruled
by the Owner 2026-12-07 ~17:19 PT, superseding the "pc-builder"
provisional name. Verified free on crates.io by Pax before
adoption. Workspace crates: `qudit-core`, `qudit-gui` (binary
`qudit`), `qudit-tui` (binary `qudit-tui`), `qudit-parity` (gate
crate). The directory keeps its commissioning name
(`~/workspace/pc-builder-20261207/`) for this tranche; the product
name in every artefact is qudit. No pushes; repo placement is a
later Owner act.

## What was commissioned

A Rust configurator for custom PCs — category-grid flow (CPU,
motherboard, memory, GPU, case, PSU, storage, cooler, OS, monitors,
UPS, keyboard, mouse, accessories) — extended for SMB on-prem work:
networking (switches, NICs incl. SFP+/SFP28 fiber, transceivers),
server furniture (rack, PDU, BMC/IPMI boards), an AI-workstation
rule family, and a laptop selector carrying per-field
repairability data with the Framework line as first-class entries.
Surfaces: Slint GUI + Ratatui TUI over one shared core, Windows +
Linux targets. Plus: vendor live pricing via API where it honestly
exists.

## Vendor price API census (2026-12-07, primary/vendor sources)

| Vendor | Route | Terms found | Disposition in qudit |
|---|---|---|---|
| Best Buy | Products API, `api.bestbuy.com/v1/products(...)`, fields `salePrice`/`regularPrice` | Free key by email signup at developer.bestbuy.com; 5 calls/s, 50,000/day; caching ≤ 72 h + attribution required by the API terms | **Full adapter built** (`BestBuyProvider`: documented query URL, response parser fixture-tested). Key read from env `QUDIT_BESTBUY_API_KEY`; absent key → typed `MissingCredential` naming the Owner act |
| eBay | Browse API `buy/browse/v1/item_summary/search` | Free; developer keyset (App ID + Cert ID) under an eBay account; OAuth2 client-credentials app token (~5,000 calls/day default) | **Parser built + fixture-tested** (`parse_ebay_search_response`, exact decimal-string→cents); credentialed call path is a stub returning typed `MissingCredential`/`Unavailable` until the Owner creates the keyset |
| Amazon | PA-API 5.0 | **Retired 2026-05-15** (endpoint switched off; calls get 403 AccessDeniedException). Successor Creators API requires an Associates account with **≥ 10 qualifying sales in the trailing 30 days**, OAuth2 credentials from Associates Central | Stub provider returning typed `Unavailable` with the retirement + sales gate stated. Not a viable route for an internal tool; the Owner act is named in the error text and explicitly not recommended |
| Newegg | — | **No public product/price API exists.** developer.newegg.com documents only the Marketplace API, for sellers managing *their own* listings (seller ID + secret key) | Stub provider returning typed `Unavailable` stating the finding. Third-party scraper APIs exist but are paid and non-first-party — excluded under NO-SPEND |

Design rule honoured throughout: a live price is a refreshable
*annotation* (`pricing::annotate` renders vendor, price, fetch
date, age, and a STALE flag past the rules threshold — 7 days in
the seed rules). It never overwrites the catalog reference price.

## Architecture

- `qudit-core` — the product's centre. Parts are TOML data files
  under `catalog/` (one file per category family; every record
  carries a `source` citation — the canon pin). Loading is
  two-phase: serde parses loose records, conversion validates every
  field a category requires and fails with a typed error naming
  part + field. Engine parameters (PSU headroom %, draw model,
  staleness threshold, catalog as-of date) are themselves data in
  `catalog/rules.toml`.
- Compatibility engine v1 rules: socket-match, memory-generation,
  memory-slots, ecc-required, ecc-support, form-factor,
  cooler-socket, cooler-tdp, cooler-clearance, gpu-clearance,
  **pcie-lane-budget** (sums GPU + NIC + NVMe lanes against the
  board record's cited `lane_budget`; refusal shows the full
  arithmetic), pcie-slots, m2-slots, transceiver-port-match,
  module-compat; warnings (never refusals) for psu-headroom and
  ups-capacity. Severities are deliberate: an under-headroom PSU is
  bad advice, not an impossible machine.
- `Session` (core) is the document both surfaces edit; quote
  rendering (text + JSON, sorted keys, category-ordered lines) is
  core code. Both binaries share `qudit_core::cli::run_script` for
  `--script` mode. Parity is therefore architectural, and the
  `qudit-parity` gate still verifies it at the binary level.
- `qudit-gui` — Slint 1.19.1 (exact pin per the estate face rule).
  Category grid incl. a Laptop Selector entry; click-to-add parts;
  click-to-remove build lines; live verdict panel; export writes
  `quote.txt` + `quote.json`.
- `qudit-tui` — Ratatui 0.30 (0.29 was unresolvable beside Slint
  1.19.1: it pins `unicode-width =0.2.0` while the Slint compiler
  needs `^0.2.2`). Three panes (categories / items / build+verdict),
  same session calls as the GUI.
- Laptop model: `ServiceFact<T>` per subsystem (RAM, storage,
  battery, WiFi) — each fact carries its own source or renders
  UNVERIFIED. Framework modules (mainboards, the 16's RX 7700S
  graphics module, expansion cards, memory kit, numpad) are
  catalog *parts* with `compatible_systems`, checked by the engine.
  Modelling note: Framework Desktop sits in the laptop selector
  because it is a fixed-configuration system; its battery fact is
  recorded as "not applicable: desktop" with that source text.

## Seed catalog (53 part records incl. 8 Framework modules, 5 laptops)

Real parts per category with maker-page citations, enough to
exercise every rule family. Reference prices are planning figures
recorded 2026-12-07 (catalog as-of date in rules.toml), labelled
as such in every rendering. Example builds in `examples/`:
`ai-workstation.toml` (passes clean; lanes 36/40, draw 734 W),
`microserver.toml` (passes clean; EPYC + BMC board + ECC + 25G),
`framework-16.toml` (laptop + modules pass), and the planted
controls `oversubscribed.toml`, `ddr-mismatch.toml`,
`underwatt.toml`.

## Build environment notes (this seat)

- Toolchain pinned in `rust-toolchain.toml`:
  nightly-2026-10-30, edition 2024.
- The sandbox LLVM symlinks had been wiped by a VM restart;
  restored with `~/workspace/bin/ensure-sandbox-clang`
  (clang/lld 23.1.5) before building.
- sccache's Redis backend (primo) refused connections throughout;
  all builds ran with `RUSTC_WRAPPER=` (no cache) — build times
  here are cold-cache numbers.
- `CARGO_BUILD_JOBS=3` under the seat's memory budget.

## Gates

Run 2026-12-07 in the hatch seat (Linux, nightly-2026-10-30,
edition 2024):

- **Core controls: 13/13 PASS** (`cargo test -p qudit-core`). Planted
  controls, each verified to trip: lane-oversubscribed build REFUSED
  with the arithmetic in the message (52 used vs 40 budget); DDR4 kit
  on a DDR5 board REFUSED; wrong-socket CPU REFUSED; ECC-required
  build with a non-ECC kit REFUSED; Framework module on the wrong
  system REFUSED; catalog file with a missing field = typed
  `MissingField` error naming part and field; unknown part id = typed
  error. Passing builds verified end-to-end: the AI-workstation
  example (lanes 36/40, draw 734 W, COMPATIBLE), the microserver
  example (lanes 16/24, COMPATIBLE), the Framework 16 laptop example,
  and the under-watt example (WARN psu-headroom only, still
  COMPATIBLE).
- **Pricing contracts: 11/11 PASS** against recorded fixtures in
  `fixtures/` — no live network in tests. Best Buy and eBay parsers
  verified against fixture payloads incl. exact decimal→cents
  conversion; every provider without credentials returns a typed
  error naming the Owner act; stale annotation renders fetch date +
  age + STALE past the 7-day threshold.
- **Parity gate: 3/3 PASS** (`cargo test -p qudit-parity`) — both
  binaries over all six examples in text and JSON modes, byte-
  identical stdout, plus content assertions (REFUSED +
  pcie-lane-budget + "52" on the oversubscribed example;
  `"compatible": true` in JSON for the workstation). Gate order
  note: `cargo build --workspace` must precede the parity test —
  cargo does not order a non-dependency binary's link before another
  package's tests; the first workspace run caught exactly that
  (2 parity failures from the missing TUI binary, green on re-run).
- **TUI tests: 2/2 PASS** — a scripted keystroke sequence drives the
  real session (category switch, part add, export writes quote.txt +
  quote.json), and a TestBackend render asserts the verdict text
  reaches the frame.
- **fmt:** `cargo fmt --all -- --check` clean.
- **clippy:** `cargo clippy --workspace --all-targets` — **0
  warnings, 0 errors** (workspace lints deny clippy correctness;
  the pedantic set was also driven to zero: collapsible-if and
  format/write conversions, checked numeric conversions at the
  UI/engine boundaries, `# Errors` doc sections on every public
  fallible function).
- **Final combined run: 29/29 tests PASS** (13 core controls + 11
  pricing contracts + 3 parity + 2 TUI), fmt clean, clippy clean.

What ran headless vs what needs the Owner: everything above ran
headless. The GUI's *windowed* mode has never been eyeballed — it
compiles and its script mode (the same core path the window drives)
is parity-proven, but opening the actual window needs the Owner's
desktop session (this seat is headless). A Windows build/run is
likewise unverified: the tree targets Windows by construction (no
platform-specific code outside the two UI shells), but no Windows
toolchain run happened in this tranche.

## Hand-off checklist — what the next tranche consumes

1. **Catalog growth**: more boards (esp. W680 / WRX90 / dual-socket
   server), SFP56/QSFP NICs, rackmount PSUs, 19" KVM, laptop set
   expansion. Every record needs its `source` citation; lane
   budgets need the maker's slot-sharing table, not a guess.
2. **Vendor keys (Owner acts)**: Best Buy free key
   (developer.bestbuy.com signup) → Secure Vault as
   `QUDIT_BESTBUY_API_KEY`; eBay keyset (developer.ebay.com) →
   `QUDIT_EBAY_CLIENT_ID` / `QUDIT_EBAY_CLIENT_SECRET`, after which
   the eBay OAuth token exchange gets wired (parser already
   gated). Amazon/Newegg stay stubs unless the Owner directs
   otherwise.
3. **Vendor SKU mappings**: seed catalog `skus` maps are empty —
   Best Buy/eBay lookups return typed `NoMapping` until real SKUs
   are recorded per part.
4. **Windows run-verification**: the workspace targets Windows +
   Linux, but this seat is Linux-only. First Windows act: build
   both binaries on a Windows host, run the parity gate there
   (`QUDIT_BIN_DIR` points the test at the built binaries), and
   eyeball the GUI on a desktop session — the GUI's windowed mode
   has not been seen by anyone yet (see Gates).
5. **Repo placement + naming**: directory rename from
   `pc-builder-20261207` and GitHub placement are Owner acts.
6. **Engine v2 candidates**: chipset uplink contention modelling
   (lane budget is currently a cited per-board constant), cooler
   RAM-clearance, GPU slot-width (3.5-slot cards blocking adjacent
   slots), switch/PDU power budgeting per rack unit, monitor
   count vs GPU outputs.

## Skills used

local-tiger-style-rust (operational core + full guide discipline),
local-tiger-style-slint (version pin, state split, host-owns-logic).

## Continuation — Amazon/Newegg query-price route (2026-12-07)

**Owner ruling (2026-12-07 ~17:56 PT): Keepa is declined — no
spend.** Keepa was considered for Amazon price data at €49/mo and
is not to be signed up for or resurfaced as a recommendation. The
on-demand query-provider route is the only route for Amazon and
Newegg prices in qudit: user-initiated, per-part queries through a
real browser session (vendor pages directly, or PCPartPicker's
per-part aggregation where it proves workable firsthand), with
every returned price stored as a dated annotation carrying
provenance (vendor, source URL, fetch timestamp, route name) —
never catalog truth. Failure stays typed and never fabricates a
number.

## Continuation — query-price feasibility + build, extended census (2026-12-07)

Owner commission 2026-12-07 ~17:55 PT, scope extended ~17:58 PT
(Micro Center first-class; B2B quote/discount vendors censused;
refurbished/open-box channels censused, with condition as part of
the annotation). Keepa remains DECLINED per the ruling above and
appears nowhere below as a route. Method note, stated plainly:
this seat's fetches return extracted page text, not raw HTML, so
an HTML-markup extraction claim cannot be verified from those
fetches alone. Where a search index had itself extracted a page's
schema.org structured data, that extraction is cited as the
evidence; where only a stale cache or a refusal was obtainable,
the verdict says so. No route is called "blocked" without refusal
evidence and none is called "workable" without an extracted price.

### Phase 1 — feasibility, per route

| Route | Evidence (2026-12-07) | Verdict |
|---|---|---|
| Newegg product page | Search-index crawls of the vendor page itself extracted its structured Product Offer (990 PRO 2TB: 387.95 USD, crawl 2026-11-22); other crawls of the same item read 384.99–449.99 across sellers/dates. The seat's own text fetch of the page dropped the price block — the price lives in the page's structured data, not its extracted text. | WORKABLE — JSON-LD offer parser built. Terms note: third-party census reporting records that Newegg's terms bar automated collection; the shipped shape is the commissioned one (user-initiated, per-part, human-scale, no bulk/background mode exists in the code). |
| Micro Center product page | Index extracted a Product Offer from a microcenter.com product page (Intel Core Ultra 5 250K Plus: 139.99 USD, InStock); human-visible reads of Micro Center pages quote per-store stock ("25+ in stock" at Santa Clara) and pickup-only terms from the page itself. Open-box units appear on the product page's `?ob=1` view with an Open-Box ID, condition text ("INCOMPLETE: AS IS"), and "remaining manufacturer warranty applies". | WORKABLE — JSON-LD parser built, with the store/stock line and open-box condition text carried into the quote's note, per the scope addition. |
| B&H product page | Index extracted the page's Product Offer (990 PRO 2TB: 384.99 USD, crawl 2026-12-02); the same crawl's visible price read $384.99. | WORKABLE — JSON-LD parser built (public list prices; the B2B programme is a separate stub). |
| Best Buy Open Box (API) | The existing Products API adapter did NOT surface outlet pricing. Primary-source check: Best Buy runs a separate beta Buying Options / Open Box API (`GET /beta/products/{sku}/openBox`) on the same free developer key; documented response shape `results[]` with `prices.current`, `links.web`, grade. | WORKABLE via API — `BestBuyOpenBoxProvider` built on the existing key/transport; no page query needed. |
| Amazon product page | Two fetches of the 990 PRO page (ASIN B0BHJJ9Y77) returned only a 209-day-old cached copy (crawled 2026-05-12) whose extracted text contains the full item details but no buy-box price anywhere; a fresh-crawl request failed (no copy within 30 minutes exists). No CAPTCHA or bot wall was observed either. | NOT PROVEN from this seat — neither workable nor blocked on this evidence. Parser built against Amazon's recorded buy-box markup shape (`a-offscreen` in the core price block; whole/fraction split as second shape) and fixture-proven; the route ships labelled unverified-live. Named verification step: one read through a real browser session. |
| PCPartPicker part page | Direct fetch returned HTTP 403 (access denied) at the source. Per instruction the request was not repeated in any form and the denial was not bypassed. | BLOCKED on that evidence — stub with the measured reason; no API exists. |
| Dell Refurbished (dellrefurbished.com) | Public prices with cosmetic grades (deal-press reads of live listings: Latitude 5440 Grade B at $969–$979, Precision 3660 Grade B $1,249 / Grade A $1,409, 100-day Dell warranty, promo-code pricing on top). Server-rendered storefront. | WORKABLE (shape-recorded fixture) — parser built: price span + grade + stated warranty into the note; REFURBISHED class. |
| Newegg refurbished storefront | Same product-page template and JSON-LD shape as the new route. | WORKABLE — same parser, separate provider, REFURBISHED class. |
| Dell Outlet (dell.com) | Dell's own crawl text: certified refurbished with "the same warranty available on new systems" (90-day on monitors), public listing prices. JS-heavy storefront; no price-element shape demonstrated from this seat. | Classified publicly priced; record-only stub this tranche (parser follow-on named). |
| Lenovo Outlet / Certified Refurbished | Public prices (ThinkPad T14 Gen 2 at $599, 1-year depot warranty, 80%+ battery guarantee; Nov 2026 comparison of record). JS storefront; shape not demonstrated from this seat. | Classified publicly priced; record-only stub (parser follow-on named). |
| Apple Certified Refurbished | Public prices (MacBook Air M2 $679, 1-year warranty, AppleCare-eligible). Shape not demonstrated from this seat. | Classified publicly priced; record-only stub (parser follow-on named). |

Verifier cross-checks (extracted price vs human-visible read of
the same page; the clause requires two parts — three were done):
(1) Samsung 990 PRO 2TB / Newegg — index-extracted Product Offer
$387.95 == the same crawl's visible buy-box snippet $387.95 (list
$408.95). (2) Intel Core Ultra 5 250K Plus / Micro Center —
index-extracted Product Offer $139.99 == human-visible deal read
of the page: $139.99, 25+ in stock, Santa Clara, pickup only.
(3) Samsung 990 PRO 2TB / B&H — Product Offer $384.99 == visible
$384.99 in the same crawl. Amazon cross-check is partial by
construction: human-visible reads exist ($389.99 reported
2026-10-02 for this ASIN; $384.99 Black Friday reporting) and the
fixture reproduces $389.99 from the recorded markup shape, but no
machine extraction from the live page was demonstrated — hence
NOT PROVEN above, not a pass.

### Extended census — B2B quote/discount vendors

| Vendor | Classification | Disposition |
|---|---|---|
| CDW | Public site carries list prices; B2B value is contract pricing behind an account login. No CDW product page was readable from the census seat; no public price API. | Typed stub naming the account act. |
| Insight | Contract/group-purchasing pricing requires an online account (Insight Public Sector, verbatim: "you'll need an online account before you can purchase from a contract"); public pages are list prices. | Typed stub. |
| Connection | Account-based contract catalogues (connection.com / GovConnection); public pages show list prices, discounts account-gated. | Typed stub. |
| SHI | Account-based custom quotes only — G2's vendor profile lists IT hardware, software, and services all as "Contact Us"; quote documents are account artefacts. | Typed stub. |
| Zones | Quote programme via account executive + ZonesConnect portal; no public per-item contract pricing. | Typed stub. |
| B&H B2B | Account pricing at sign-in (B2B / EDU / Government programmes). Public list prices are separately queryable and routed. | Typed stub for the programme; page route built for public prices. |

No account-gated programme was signed up for; each stub names the
programme and the exact Owner act (open the business account),
exactly like the credential-gated API stubs.

### Extended census — refurbished / open-box channels

| Channel | Classification | Disposition |
|---|---|---|
| Dell Refurbished (dellrefurbished.com) | Public prices, Grade A/B condition, 100-day warranty. | Parser built, REFURBISHED. |
| Dell Outlet (dell.com) | Public prices, certified refurbished / scratch & dent, same-as-new warranty. | Stub (follow-on parser). |
| Lenovo Outlet | Public prices, 1-year warranty, 80%+ battery. | Stub (follow-on parser). |
| Apple Refurbished | Public prices, 1-year warranty, AppleCare-eligible. | Stub (follow-on parser). |
| Micro Center open-box | Public, per-store single units, `?ob=1` page view, as-is condition text, remaining manufacturer warranty. | Parser built (shared with the new route), OPEN-BOX. |
| Best Buy Outlet / open-box | Beta Open Box API on the existing free key (see Phase 1). | Provider built, OPEN-BOX. |
| Newegg refurbished | Public storefront, same page shape as new. | Parser built (shared), REFURBISHED. |

### Phase 2 — what was built

All in `crates/qudit-core/src/pricing.rs` (plus tests + fixtures +
one catalog record); no surface changes were needed (providers are
library-level; surfaces construct them when wired).

- **Provenance completed**: `PriceQuote` gains `route` (route
  name), `condition` (`Condition`: New / OpenBox / Refurbished),
  and `note` (page-stated context only — store stock line, grade,
  warranty — never invented). `annotate()` now renders
  `vendor: $X USD [CONDITION via route] (fetched DATE, Nd ago)
  [STALE] [— note]`; condition always renders, so a refurbished
  or open-box price can never read as interchangeable with a new
  price (pinned by a contract test). The existing STALE machinery
  is unchanged.
- **Typed failures completed**: `PriceError` gains `Blocked`
  (bot wall / CAPTCHA / 403 from the page route) and `NoPriceFound`
  (page loaded, no price readable; also an empty Best Buy open-box
  result set). `NoMapping` already existed. No path fabricates a
  number.
- **Parsers** (free functions, transport-injected, fixture-driven;
  bounded scan window 4 MiB, JSON-LD search depth/node/block
  capped, price reads windowed past their anchor so a missing
  price cannot be "found" in a related-items carousel):
  `parse_amazon_page` (robot-check → Blocked; `a-offscreen`
  buy box; whole/fraction fallback), `parse_newegg_page`
  (JSON-LD offer; `price-current` split markup fallback),
  `parse_microcenter_page` (JSON-LD + store stock note +
  open-box condition/warranty text), `parse_bh_page` (JSON-LD),
  `parse_dell_refurbished_page` (price span + grade + warranty),
  `parse_bestbuy_openbox_response` (beta API shape), shared
  `json_ld_offer` / `money_after` / `decimal_cents_for` helpers.
- **Providers**: `PageQueryProvider` (one user-initiated GET of
  one part's page; no crawl, pagination, or background mode
  exists) with constructors `amazon_page_provider`,
  `newegg_page_provider`, `newegg_refurbished_provider`,
  `microcenter_provider`, `microcenter_openbox_provider`,
  `bhphotovideo_provider`, `dell_refurbished_provider`;
  `BestBuyOpenBoxProvider` on the existing Best Buy key;
  `ProgrammeStub` + ten named stubs (shi, zones, cdw, insight,
  connection, bh-b2b, pcpartpicker, apple-refurbished,
  lenovo-outlet, dell-outlet).
- **The tranche-1 API stubs stay, deliberately**: `AmazonProvider`
  / `NeweggProvider` record the API census (PA-API retired;
  Newegg has no public API) and remain true statements about the
  API routes; the page-query routes are separate providers beside
  them, not replacements. The two tranche-1 tests asserting the
  API stubs' reasons therefore still pass unchanged.
- **Catalog**: hand-off item 3 discharged for one part —
  `ssd-990pro-2tb` now records `amazon = B0BHJJ9Y77`,
  `newegg = N82E16820147861`, `bestbuy = 6523595`, each verified
  firsthand in this census (ASIN from the page's own item details;
  Newegg item from its product URL; Best Buy SKU from its product
  page). All other parts still return typed `NoMapping` until
  their identifiers are recorded; no Micro Center product ID for
  a seed part was found firsthand, so none is recorded.
- **Fixtures** (in `fixtures/`, each header states its provenance;
  no test touches the network): newegg_product.html,
  newegg_refurb_product.html, amazon_product.html,
  amazon_captcha.html, microcenter_product.html,
  microcenter_openbox.html, bhphotovideo_product.html,
  bestbuy_openbox.json, dell_refurbished_product.html.

### Gates

- **44/44 tests PASS** (13 core controls unchanged, pricing
  contracts 11 → 26 with 15 new tests and none removed, parity
  3/3, TUI 2/2). New coverage: JSON-LD extraction per route,
  CAPTCHA → Blocked, missing price → NoPriceFound, empty open-box
  results → NoPriceFound, store context in the Micro Center note,
  grade + warranty in the Dell Refurbished note, open-box grade in
  the Best Buy note, all ten programme stubs typed, and the
  annotation test pinning that REFURBISHED never renders like NEW.
- `cargo fmt --check` clean; `cargo clippy --workspace
  --all-targets` 0 warnings / 0 errors (four warnings from the
  first run — two doc backticks, one collapsible if, one manual
  char comparison — fixed in the code, not allowed).
- Builds ran with `RUSTC_WRAPPER=` (the sccache Redis refusal
  from tranche 1 is unchanged). No pushes; no spend; no accounts
  created.

### Named remainders

1. Amazon route is shipped unverified-live (above); one real
   browser-session read of an Amazon product page closes it.
2. Follow-on parser tranche for the three publicly priced JS
   storefronts stubbed here (Apple Refurbished, Lenovo Outlet,
   Dell Outlet): record a page fixture per store, then promote
   each stub to a provider exactly as Dell Refurbished was done.
3. Vendor SKU mappings for the remaining seed parts (the pattern
   is set by the 990 PRO record); Micro Center product IDs in
   particular were not found firsthand for any seed part.
4. eBay OAuth wiring and the Best Buy key signup remain the
   tranche-1 Owner acts; the open-box provider rides the same
   Best Buy key when it lands.

## Skills used (this continuation)

local-tiger-style-rust (operational core: contracts first, typed
errors for external data, bounded scans with named constants, no
recursion over untrusted depth).

## Continuation — MCP + A2A faces (2026-12-09)

Owner commission 2026-12-09 13:56 PT: add MCP/A2A capability to
qudit. Landed on branch `pax/qudit-mcp-a2a-20261209` (local commits
only, NO push — the `qompassai/qudit` GitHub repo does not exist
yet, 404 of record, so there is nothing to push to; publication
remains a separate Owner act).

### Shape (the phlow pattern: one core, many faces)

New crate **`qudit-mcp`** (binary `qudit-mcp`) over the unchanged
`qudit-core`. Both faces call one `QuditService` (Catalog +
Session + engine); no business logic is duplicated, and the Slint
GUI / Ratatui TUI are untouched — the surfaces are additive
(dual-usability doctrine). Modes: `qudit-mcp [serve]
[--catalog <dir>]` = MCP over stdio; `qudit-mcp a2a-serve
[--catalog <dir>] [--a2a-port <n>]` = A2A over loopback HTTP
(port: flag, else `QUDIT_A2A_PORT`, else 8739; malformed env is
fail-closed; bind is loopback-only by construction).

### MCP surface census (6 tools, rmcp =3.8.0, era 2026-07-28 ONLY)

Fleet standard per D-113: `supported_protocol_versions` narrowed
to `2026-07-28`; a legacy `initialize` is refused with
UNSUPPORTED_PROTOCOL_VERSION (-32022), proven by the wire gate.
All tools are pure functions of the loaded catalog + arguments
(no mutation, no network, no file writes) and carry all four MCP
annotations saying so (readOnlyHint true, destructiveHint false,
idempotentHint true, openWorldHint false — asserted per tool by
the wire gate).

| Tool | Class | What it does (from the code, not aspiration) |
|---|---|---|
| `qudit_status` | read | versions, protocol versions offered, tool inventory, catalog summary (53 parts / 5 laptops / 20 categories on the seed catalog) |
| `catalog_list_parts` | read | parts by optional category slug; id, name, maker, category, reference price, source citation |
| `catalog_get_part` | read | one part by id with full spec payload + vendor SKU map |
| `catalog_list_laptops` | read | laptops with per-subsystem repairability facts (each fact carries its source or is marked unverified) |
| `build_validate` | read | build script (TOML) → verdict, per-rule issues, totals, draw, lane budget |
| `build_quote` | read (generation) | build script (TOML) → build sheet text + JSON, byte-identical to the surfaces' `--script` rendering for the same script (asserted against qudit-core recomputed in the test) |

Bounds: script input ≤ 65,536 bytes (`MAX_SCRIPT_BYTES`), part
lists ≤ 512 (`MAX_LIST_PARTS`); over-bound or malformed input is
a typed error, never a panic.

### A2A surface census (A2A v1.0, JSONRPC binding, loopback)

- `GET /.well-known/agent-card.json` — the served card,
  generated from the same constants the tests assert against;
  one skill (`build-sheet`).
- `POST /a2a` JSONRPC: `message/send` (build script as a text
  part, or a data part with `script_toml`), `tasks/get`,
  `tasks/cancel`. Task lifecycle SUBMITTED → WORKING →
  COMPLETED (artifacts `quote.txt` text part + `quote.json` data
  part) / FAILED (reason in the status message) / CANCELED
  (non-terminal only; cancel on a terminal task returns it
  unchanged). Unknown task → -32001 (TaskNotFound); unknown
  method → -32601. In-memory store, bounded at 256 tasks with
  oldest-terminal eviction.
- Dependency note: the lockfile pins `rmcp-macros` to 3.8.0 to
  match rmcp 3.8.0 — a fresh resolve floats it to 3.13, whose
  generated code does not compile against the 3.8 library
  (`reject_cursor`); `cargo update -p rmcp-macros --precise
  3.8.0` was applied and is recorded here so a future lockfile
  regeneration keeps the pin.

### Manifests (registry pair)

- `server.json` (repo root): name `ai.qompass/qudit`, title
  "Qudit", version 0.1.0, cargo package `qudit-mcp` (stdio).
- `.well-known/agent-card.json` (repo root): the fleet
  MCP-profile card (D-1607) — compact JSON, sorted keys; one
  interface (the MCP custom binding, command
  `~/.local/bin/qudit-mcp`, args `["serve"]`); the extension
  params also carry the A2A face's activation facts (phlow
  pattern). Skills: `catalogue`, `build-validation`,
  `build-sheet` (== `qudit_mcp::CARD_SKILL_IDS`).
- Validation (agent-cards skill route): official A2A JSON Schema
  (cached copy at `fleet-docs-pass-20261208/work/validate/a2a.json`)
  → 0 errors; positive control (empty supportedInterfaces +
  stateTransitionHistory added) → invalid, as required; the
  structural/join minimums are held by
  `tests/manifest_agreement.rs`. Version of record is the crate
  version 0.1.0 (no published artifact exists yet to disagree).

### Gates (hatch seat, nightly-2026-10-30, `RUSTC_WRAPPER=`,
`CARGO_BUILD_JOBS=3`)

- `cargo test -p qudit-mcp`: **21/21 PASS** — 9 lib unit (service
  + A2A dispatch lifecycle), 9 wire (discover modern-only, census
  == TOOL_NAMES, annotations asserted, get_part + build_quote
  round-trips verified against core, lane-refusal validation,
  legacy-initialize -32022, typed-error adversarial set,
  malformed-frame survival), 2 manifest agreement, 1 A2A HTTP
  (card fetch + full task round-trip over a real socket).
- `cargo test --workspace`: **77/77 PASS** (the tranche-2 44,
  qudit-mcp's 21, GUI/TUI/parity suites) — existing surfaces
  unchanged and green.
- `cargo clippy -p qudit-mcp --all-targets`: **0 warnings**
  (pedantic set driven to zero in the new crate; workspace-wide
  clippy RC=0 with warnings only in the new crate's first pass,
  all fixed and re-verified).
- `cargo fmt --all -- --check`: clean.
- Binary smoke (manual, loopback): `qudit-mcp a2a-serve
  --a2a-port 18739` served the card, accepted a message/send for
  `cpu-7950x`, and tasks/get returned the completed task with
  both artifacts (quote text rendering the 7950X at $459.00,
  Verdict: COMPATIBLE).

### Tree-state note (for the next lane)

This seat's tree (`~/workspace/pc-builder-20261207/`) had NO
commits at all when this lane started (every tranche-1/2 file
untracked on an unborn `main`). This lane therefore committed
only its own scope on `pax/qudit-mcp-a2a-20261209`: root
`Cargo.toml` (workspace member added), `Cargo.lock`,
`crates/qudit-mcp/`, `server.json`, `.well-known/agent-card.json`,
and this RECORD.md. The pre-existing crates/catalog/examples
remain untracked on disk exactly as found — committing the
tranche-1/2 tree is a separate act, not this lane's scope. No
version-bump or flake files were touched (the tree has neither).

## Skills used (this continuation)

local-flow-agent (phlow face pattern), local-agent-cards (card
authoring + validation route), local-tiger-style-rust.

## GitHub repo created — qompassai/qudit (2026-12-09 18:32 PT)

Owner act performed on Matt's direct instruction ("please create
qompassai_qudit", 2026-12-09 18:32 PT) via the personal GitHub
connector (identity PhaedrusFlow, verified firsthand), on the
2026-12-09 schisma/gunsmith publication precedent.

- Repo: https://github.com/qompassai/qudit — PUBLIC (matching the
  schisma/gunsmith posture), description "Rust/Slint+Ratatui
  PC/laptop builder for SMB on-prem workstations, microservers,
  and AI rigs" per the naming record.
- Created EMPTY (no seed commit): read-back verified — size 0,
  zero branches, commits endpoint 409 "Git Repository is empty.",
  default branch main (unborn).
- Primo mirror created per the local-mirror rule:
  `~/.GH/Qompass/qudit` (empty clone; remote resolves to the SSH
  form under primo's gitconfig, as with the sibling mirrors).
- The founding push WAITS on the base-tree commit commission,
  which is currently flag-stopped (instance
  call_01a25dcb7ffa74b1a27f72201c6847f7, in
  ~/workspace/pc-builder-20261207/) pending its own per-instance
  Owner clearance. Nothing has been pushed; the repo stays empty
  until that commission lands the founding commit.

## Base tree committed — founding commit on main (2026-12-09)

The base-commit commission landed (resumption lane; the original
lane stopped on flag instance call_01a25dcb7ffa74b1a27f72201c6847f7,
cleared by the Owner 2026-12-09 18:33 PT for this tree). The repo
no longer sits on an unborn main with an untracked tranche tree.

### Correction to the banked state

The stopped lane's banked state listed the workspace root files
(Cargo.toml, Cargo.lock, RECORD.md, server.json, .well-known/) as
untracked. Firsthand they were TRACKED — carried solely by the
MCP+A2A commit 3cd1884 — and RECORD.md carried a +24-line
working-tree append (verified purely additive: 24 insertions,
0 deletions; preserved through this landing and committed with
this section). The founding commit therefore carries those root
files at their 3cd1884 content, so the base is self-contained and
the branch commit reduces to exactly its own crate.

### Census / attribution (founding set, 213 files)

COMMITTED: `.gitignore`, `rust-toolchain.toml` (nightly-2026-10-30),
`catalog/` (13 .toml), `crates/qudit-core` (10 src + 3 test files),
`crates/qudit-tui`, `crates/qudit-gui` (build.rs, ui/app.slint,
gen_part_images bin, and the part/category PNG assets, 1.3 MB),
`crates/qudit-parity`, `examples/` (6 .toml), `fixtures/` (11
scraped-page test fixtures, 44 KB), `eyeball-20261208/` (14
screenshots + CAPTURE/ENRICH/FIX.md — the GUI eyeball evidence of
record, 1.6 MB), and the root files named above. No secret-shaped
filenames anywhere in the set; largest single file 172 KB.

EXCLUDED: `target/` (build artefact; already covered by the
tree's own .gitignore) and `crates/qudit-mcp/` (the MCP+A2A
branch's own work — it lands via the rebase below, not the
founding commit).

### Hashes

- Founding commit (main): `5a9dbe3ea77dfa1b6dd2fabf0d372228fca0fac4`
  — 213 files, 17,268 insertions.
- MCP+A2A branch reconciled: `pax/qudit-mcp-a2a-20261209` rebased
  onto the founding commit; `3cd1884` replayed as
  `d636d51` (full hash in git log). `git diff main..HEAD` is
  exactly the 8 crates/qudit-mcp files; the root files resolved
  identical, no conflict, nothing forced. The pre-rebase working
  copy of crates/qudit-mcp was set aside and verified
  byte-identical to the rebased tree (diff -r clean) before
  removal.
- This record section is committed on the branch tip; main
  remains exactly the founding commit.

### Gates

`cargo test --workspace` on the reconciled tree (hatch,
nightly-2026-10-30, `RUSTC_WRAPPER=`): **77 passed, 0 failed**
(13+12+26 core/gui/parity suites, 9+1+2+9+3+2 mcp suites) —
the expected 77/77. One environmental note: the first run failed
at link time (`/usr/bin/clang` not found) because the sandbox
LLVM symlinks are ephemeral across VM restarts; restored with
`~/workspace/bin/ensure-sandbox-clang` (clang 23.1.5, the pinned
version) and the re-run was green. No tree state was at fault.

### Remaining acts

No push was made. The founding push to qompassai/qudit (created
empty, previous section) is the next act, on the Owner's word:
push main (5a9dbe3) first; the branch follows its own ruling.
