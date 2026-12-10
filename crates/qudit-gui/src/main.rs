//! qudit — the Slint GUI surface over qudit-core.
//!
//! The host owns the core session; the .slint side declares
//! structure and reports intent through callbacks. No compatibility
//! logic lives here. `--script` mode runs the shared core entry
//! point before any window exists, so headless verification and the
//! GUI/TUI parity gate exercise the same binary the Owner runs.

#![deny(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;

use qudit_core::cli;
use qudit_core::enrich::{self, Tier};
use qudit_core::model::{Category, ServiceKind};
use qudit_core::session::money;
use qudit_core::{Catalog, Session};
use slint::{
    ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};

// Slint's generated bindings contain unsafe internals (the runtime's
// own FFI-free but unsafe-based machinery). The allow is scoped to
// the generated module only; every line of our own code in this
// crate stays under deny(unsafe_code).
mod ui {
    #![allow(unsafe_code)]
    slint::include_modules!();
}

use ui::{AppWindow, MetricRow, PartRow};

/// View-side listing state: a part category or the laptop selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listing {
    Category(Category),
    Laptops,
}

/// One removable build line, mirroring the TUI's entries.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BuildEntry {
    Part(String),
    Laptop(String),
    Module(String),
}

struct Host<'a> {
    catalog: &'a Catalog,
    session: Session<'a>,
    listing: Listing,
    current_ids: Vec<String>,
    status: String,
    /// The part or laptop whose details the detail pane shows, in
    /// the active listing; `None` shows the category plate.
    selected: Option<String>,
    /// Decoded catalogue imagery, loaded once per id. The assets
    /// are build artefacts of the app (see `assets_dir`); a missing
    /// or unreadable file yields an empty image, never a failure.
    image_cache: RefCell<HashMap<String, Image>>,
}

impl<'a> Host<'a> {
    fn new(catalog: &'a Catalog) -> Host<'a> {
        Host {
            catalog,
            session: Session::new(catalog),
            listing: Listing::Category(Category::Cpu),
            current_ids: Vec::new(),
            status: "Select a category, click a part for details.".to_string(),
            selected: None,
            image_cache: RefCell::new(HashMap::new()),
        }
    }

    fn image(&self, relative: &str) -> Image {
        if let Some(image) = self.image_cache.borrow().get(relative) {
            return image.clone();
        }
        let image = load_image(&assets_dir().join(relative));
        self.image_cache
            .borrow_mut()
            .insert(relative.to_string(), image.clone());
        image
    }

    fn build_entries(&self) -> Vec<BuildEntry> {
        let mut entries: Vec<BuildEntry> = self
            .session
            .selected_parts()
            .iter()
            .map(|p| BuildEntry::Part(p.id.clone()))
            .collect();
        if let Some(id) = self.session.laptop_id() {
            entries.push(BuildEntry::Laptop(id.to_string()));
        }
        entries.extend(
            self.session
                .module_parts()
                .iter()
                .map(|p| BuildEntry::Module(p.id.clone())),
        );
        entries
    }

    fn entry_label(&self, entry: &BuildEntry) -> String {
        match entry {
            BuildEntry::Part(id) => match self.catalog.part(id) {
                Some(p) => format!(
                    "[{}] {} {} — {}",
                    p.category.label(),
                    p.maker,
                    p.name,
                    money(p.price_cents)
                ),
                None => id.clone(),
            },
            BuildEntry::Laptop(id) => match self.catalog.laptop(id) {
                Some(l) => format!("[Laptop] {} {} — {}", l.maker, l.name, money(l.price_cents)),
                None => id.clone(),
            },
            BuildEntry::Module(id) => match self.catalog.part(id) {
                Some(p) => {
                    format!(
                        "[Laptop Module] {} {} — {}",
                        p.maker,
                        p.name,
                        money(p.price_cents)
                    )
                }
                None => id.clone(),
            },
        }
    }
}

/// Where the app's image assets live: build artefacts of the app,
/// generated into the crate tree by the `gen-part-images` bin.
/// `QUDIT_ASSET_DIR` overrides (a deployment that installs the
/// assets elsewhere); nothing here writes to the user's home.
fn assets_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("QUDIT_ASSET_DIR") {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn load_image(path: &PathBuf) -> Image {
    let Ok(decoded) = image::open(path) else {
        return Image::default();
    };
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    let buffer =
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba.as_raw().as_slice(), width, height);
    Image::from_rgba8(buffer)
}

fn metric_rows(metrics: &[enrich::Metric]) -> Vec<MetricRow> {
    metrics
        .iter()
        .map(|m| MetricRow {
            label: SharedString::from(m.label.clone()),
            value: SharedString::from(m.value.clone()),
            tier: match m.tier {
                None => 0,
                Some(Tier::Top) => 1,
                Some(Tier::Mid) => 2,
                Some(Tier::Bottom) => 3,
            },
            tier_text: SharedString::from(m.tier.map_or("", Tier::label)),
        })
        .collect()
}

/// Fill the detail pane: the selected part's image, explanation,
/// metric table and source, or the active category's plate when
/// nothing in the listing is selected.
fn refresh_detail(app: &AppWindow, host: &Host) {
    let selected_part = host.selected.as_ref().and_then(|id| host.catalog.part(id));
    let selected_laptop = host
        .selected
        .as_ref()
        .and_then(|id| host.catalog.laptop(id));
    if let Some(part) = selected_part {
        app.set_detail_image(host.image(&format!("parts/{}.png", part.id)));
        app.set_detail_title(SharedString::from(format!("{} {}", part.maker, part.name)));
        app.set_detail_subtitle(SharedString::from(format!(
            "{} · {}",
            part.category.label(),
            money(part.price_cents)
        )));
        app.set_detail_explanation(SharedString::from(enrich::part_explanation(
            host.catalog,
            part,
        )));
        app.set_detail_metrics(ModelRc::new(VecModel::from(metric_rows(
            &enrich::part_metrics(host.catalog, part),
        ))));
        app.set_detail_source(SharedString::from(format!("Source: {}", part.source)));
        app.set_detail_has_selection(true);
    } else if let Some(laptop) = selected_laptop {
        app.set_detail_image(host.image(&format!("parts/{}.png", laptop.id)));
        app.set_detail_title(SharedString::from(format!(
            "{} {}",
            laptop.maker, laptop.name
        )));
        app.set_detail_subtitle(SharedString::from(format!(
            "Laptop · {}",
            money(laptop.price_cents)
        )));
        app.set_detail_explanation(SharedString::from(enrich::laptop_explanation(laptop)));
        app.set_detail_metrics(ModelRc::new(VecModel::from(metric_rows(
            &enrich::laptop_metrics(host.catalog, laptop),
        ))));
        app.set_detail_source(SharedString::from(format!("Source: {}", laptop.source)));
        app.set_detail_has_selection(true);
    } else {
        let (slug, title, count) = match host.listing {
            Listing::Category(cat) => (cat.slug(), cat.label(), host.catalog.parts_in(cat).len()),
            Listing::Laptops => (
                "laptops",
                "Laptop Selector",
                host.catalog.all_laptops().len(),
            ),
        };
        app.set_detail_image(host.image(&format!("categories/{slug}.png")));
        app.set_detail_title(SharedString::from(title));
        app.set_detail_subtitle(SharedString::from(format!(
            "{count} items in the catalogue"
        )));
        app.set_detail_explanation(SharedString::default());
        app.set_detail_metrics(ModelRc::new(VecModel::from(Vec::<MetricRow>::new())));
        app.set_detail_source(SharedString::default());
        app.set_detail_has_selection(false);
    }
}

fn refresh(app: &AppWindow, host: &Host) {
    // Parts model for the active listing. (The matching id list is
    // maintained by refresh_with_ids, which owns the sync.)
    let mut rows: Vec<PartRow> = Vec::new();
    match host.listing {
        Listing::Category(cat) => {
            for part in host.catalog.parts_in(cat) {
                rows.push(PartRow {
                    name: SharedString::from(format!("{} {}", part.maker, part.name)),
                    detail: SharedString::from(part.source.clone()),
                    price: SharedString::from(money(part.price_cents)),
                    thumb: host.image(&format!("parts/{}.thumb.png", part.id)),
                });
            }
        }
        Listing::Laptops => {
            for laptop in host.catalog.all_laptops() {
                rows.push(PartRow {
                    name: SharedString::from(format!("{} {}", laptop.maker, laptop.name)),
                    detail: SharedString::from(format!(
                        "RAM {} · storage {} · battery {} · WiFi {}",
                        fact_label(laptop.ram.value, laptop.ram.verified()),
                        fact_label(laptop.storage.value, laptop.storage.verified()),
                        fact_label(laptop.battery.value, laptop.battery.verified()),
                        fact_label(laptop.wifi.value, laptop.wifi.verified()),
                    )),
                    price: SharedString::from(money(laptop.price_cents)),
                    thumb: host.image(&format!("parts/{}.thumb.png", laptop.id)),
                });
            }
        }
    }
    app.set_parts(ModelRc::new(VecModel::from(rows)));
    refresh_detail(app, host);
    // Build lines + totals + verdict.
    let lines: Vec<SharedString> = host
        .build_entries()
        .iter()
        .map(|e| SharedString::from(host.entry_label(e)))
        .collect();
    app.set_build_lines(ModelRc::new(VecModel::from(lines)));
    app.set_total_text(SharedString::from(format!(
        "Total (catalog reference prices): {}",
        money(host.session.grand_total_cents())
    )));
    app.set_verdict_text(SharedString::from(verdict_text(host)));
    app.set_status_text(SharedString::from(host.status.clone()));
}

fn fact_label(kind: ServiceKind, verified: bool) -> String {
    if verified {
        kind.label().to_string()
    } else {
        format!("{} (UNVERIFIED)", kind.label())
    }
}

fn verdict_text(host: &Host) -> String {
    use std::fmt::Write as _;
    let verdict = host.session.verdict();
    let module_issues = host.session.module_issues();
    let mut out = String::new();
    if verdict.issues.is_empty() && module_issues.is_empty() {
        out.push_str("COMPATIBLE\n");
    } else if verdict.refused()
        || module_issues
            .iter()
            .any(|i| i.severity == qudit_core::Severity::Refuse)
    {
        out.push_str("REFUSED\n");
    } else {
        out.push_str("COMPATIBLE WITH WARNINGS\n");
    }
    for issue in verdict.issues.iter().chain(module_issues.iter()) {
        let _ = writeln!(
            out,
            "[{}] {}: {}",
            issue.severity.label(),
            issue.rule,
            issue.message
        );
    }
    let _ = write!(
        out,
        "Estimated draw: {} W · PCIe lanes {} of {}",
        verdict.draw_w, verdict.lanes_used, verdict.lane_budget
    );
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if let Some(script) = cli::parse_script_args(&args) {
        return match script.and_then(|a| cli::run_script(&a)) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("qudit: {message}");
                ExitCode::from(2)
            }
        };
    }
    let catalog_dir = catalog_dir_from_args(&args);
    let catalog = match Catalog::load_dir(&catalog_dir) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("qudit: catalog: {e}");
            return ExitCode::from(2);
        }
    };
    match run_gui(&catalog) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("qudit: {message}");
            ExitCode::from(2)
        }
    }
}

fn catalog_dir_from_args(args: &[String]) -> PathBuf {
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        if arg == "--catalog"
            && let Some(value) = iter.next()
        {
            return PathBuf::from(value);
        }
    }
    PathBuf::from("catalog")
}

/// Slint row callbacks deliver `i32` indices from our own models,
/// so they are always non-negative in practice; the conversion is
/// total anyway (out-of-range becomes "no such row").
fn row_index(index: i32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

/// Register the window's callbacks. Every callback follows the
/// borrow discipline: a host borrow is never live across a call
/// into the window — mutate inside a block, release the borrow,
/// then refresh (`refresh_with_ids` borrows the host itself, and a
/// borrow held across it panics).
fn wire_callbacks(app: &AppWindow, host: &Rc<RefCell<Host<'static>>>) {
    let host_cb = host.clone();
    let app_weak = app.as_weak();
    app.on_category_chosen(move |index| {
        // Borrow discipline (applies to every callback below): a
        // host borrow is never live across a call into the window.
        // Mutate inside a block, release the borrow, then refresh —
        // refresh_with_ids borrows the host itself, and a borrow
        // held across it panics.
        {
            let mut h = host_cb.borrow_mut();
            h.listing = match Category::ALL.get(row_index(index)) {
                Some(category) => Listing::Category(*category),
                None => Listing::Laptops,
            };
            h.selected = None;
            h.status = "Category selected.".to_string();
        }
        if let Some(app) = app_weak.upgrade() {
            app.set_active_category(index);
            refresh_with_ids(&app, &host_cb);
        }
    });

    let host_cb = host.clone();
    let app_weak = app.as_weak();
    app.on_part_chosen(move |index| {
        // Clicking a part now selects it for the detail pane; the
        // build changes only through the detail pane's Add button
        // (on_add_chosen below).
        {
            let mut h = host_cb.borrow_mut();
            let Some(id) = h.current_ids.get(row_index(index)).cloned() else {
                return;
            };
            h.selected = Some(id.clone());
            h.status = format!("Selected {id} — details in the Details pane.");
        }
        if let Some(app) = app_weak.upgrade() {
            refresh_with_ids(&app, &host_cb);
        }
    });

    let host_cb = host.clone();
    let app_weak = app.as_weak();
    app.on_add_chosen(move || {
        {
            let mut h = host_cb.borrow_mut();
            let Some(id) = h.selected.clone() else {
                return;
            };
            let result = match h.listing {
                Listing::Category(_) => h.session.select(&id),
                Listing::Laptops => h.session.select_laptop(&id),
            };
            h.status = match result {
                Ok(()) => format!("Added {id}"),
                Err(e) => format!("Refused: {e}"),
            };
        }
        if let Some(app) = app_weak.upgrade() {
            refresh_with_ids(&app, &host_cb);
        }
    });

    let host_cb = host.clone();
    let app_weak = app.as_weak();
    app.on_build_line_chosen(move |index| {
        {
            let mut h = host_cb.borrow_mut();
            let entries = h.build_entries();
            if let Some(entry) = entries.get(row_index(index)) {
                match entry {
                    BuildEntry::Laptop(_) => h.session.clear_laptop(),
                    BuildEntry::Part(id) | BuildEntry::Module(id) => h.session.deselect(id),
                }
                h.status = "Removed one line.".to_string();
            }
        }
        if let Some(app) = app_weak.upgrade() {
            refresh_with_ids(&app, &host_cb);
        }
    });

    let host_cb = host.clone();
    let app_weak = app.as_weak();
    app.on_export_quote(move || {
        let status = {
            let mut h = host_cb.borrow_mut();
            let text = h.session.quote_text();
            let json = h.session.quote_json();
            h.status = match (
                std::fs::write("quote.txt", text),
                std::fs::write("quote.json", json),
            ) {
                (Ok(()), Ok(())) => "Exported quote.txt + quote.json".to_string(),
                (Err(e), _) | (_, Err(e)) => format!("Export failed: {e}"),
            };
            h.status.clone()
        };
        if let Some(app) = app_weak.upgrade() {
            app.set_status_text(SharedString::from(status));
        }
    });
}

fn run_gui(catalog: &Catalog) -> Result<(), String> {
    // Slint callbacks are 'static, so the catalog must outlive every
    // closure. It is loaded once and lives for the whole process;
    // leaking this one bounded allocation (validated against the
    // core's MAX_PARTS / MAX_LAPTOPS bounds at load) is the standard
    // shape for a single-window desktop app.
    let catalog: &'static Catalog = Box::leak(Box::new(catalog.clone()));
    let app = AppWindow::new().map_err(|e| format!("window: {e}"))?;
    let host = Rc::new(RefCell::new(Host::new(catalog)));

    let mut labels: Vec<SharedString> = Category::ALL
        .iter()
        .map(|c| SharedString::from(c.label()))
        .collect();
    labels.push(SharedString::from("Laptop Selector"));
    app.set_categories(ModelRc::new(VecModel::from(labels)));
    refresh_with_ids(&app, &host);

    wire_callbacks(&app, &host);

    app.run().map_err(|e| format!("run: {e}"))
}

/// Refresh the window and keep the host's `current_ids` in sync with
/// the parts model the window now shows.
///
/// Takes the host's one borrow for the whole refresh: callers must
/// not hold a borrow of their own when calling (see the borrow
/// discipline note on the callbacks in `run_gui`).
fn refresh_with_ids(app: &AppWindow, host: &Rc<RefCell<Host>>) {
    let mut h = host.borrow_mut();
    h.current_ids = match h.listing {
        Listing::Category(cat) => h
            .catalog
            .parts_in(cat)
            .iter()
            .map(|p| p.id.clone())
            .collect::<Vec<String>>(),
        Listing::Laptops => h
            .catalog
            .all_laptops()
            .iter()
            .map(|l| l.id.clone())
            .collect::<Vec<String>>(),
    };
    refresh(app, &h);
}
