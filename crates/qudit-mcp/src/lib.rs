//! qudit-mcp — the agent faces of qudit, over the one core.
//!
//! Two faces, no duplicated business logic (the phlow pattern):
//!
//! - **MCP** ([`mcp`]): an rmcp server over stdio exposing qudit's
//!   real capabilities as tools — catalog lookup, build-script
//!   validation, and build-sheet (quote) generation. Fleet standard
//!   per D-113: rmcp 3.8.0, modern era ONLY — the server advertises
//!   exactly one protocol version, **2026-07-28**, and a legacy
//!   `initialize` is refused with `UNSUPPORTED_PROTOCOL_VERSION`
//!   (-32022) by design.
//! - **A2A** ([`a2a`]): the same binary with `a2a-serve` serves an
//!   A2A v1.0 JSONRPC face over loopback HTTP, with the task
//!   lifecycle wrapped around build-sheet generation, and serves
//!   its own agent card at `/.well-known/agent-card.json`.
//!
//! Both faces call [`QuditService`], which is a thin, bounded
//! wrapper over `qudit_core` (`Catalog` + `Session` + the
//! compatibility engine). The Slint GUI and Ratatui TUI are
//! untouched: these surfaces are additive.
//!
//! Contracts:
//! - Every input is bounded (script bytes, list sizes) with named
//!   constants; an over-bound or malformed input is a typed error,
//!   never a panic and never a fabricated result.
//! - Rendering is the core's: a build sheet produced here is
//!   byte-identical to the surfaces' `--script` output for the
//!   same build script, because both go through `Session`.

#![forbid(unsafe_code)]

pub mod a2a;
pub mod app;
pub mod config;
pub mod mcp;

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;

use qudit_core::BuildError;
use qudit_core::catalog::Catalog;
use qudit_core::engine::Severity;
use qudit_core::model::{Category, Laptop, Part, Spec};
use qudit_core::session::{BuildScript, Session};

/// The one MCP protocol version this server offers (D-113).
pub const PROTOCOL_VERSION: rmcp::model::ProtocolVersion =
    rmcp::model::ProtocolVersion::V_2026_07_28;

/// Largest build script (TOML text) a tool or task accepts.
pub const MAX_SCRIPT_BYTES: usize = 65_536;

/// Largest part list a single `catalog_list_parts` call returns.
pub const MAX_LIST_PARTS: usize = 512;

/// Tool names, in `tools/list` order (rmcp's router serves them
/// alphabetically). Single-sourced so the status tool, the agent
/// card, and the wire gate all assert against the same list.
pub const TOOL_NAMES: [&str; 6] = [
    "build_quote",
    "build_validate",
    "catalog_get_part",
    "catalog_list_laptops",
    "catalog_list_parts",
    "qudit_status",
];

/// Skill ids declared on the repo agent card, one per tool group
/// (fleet convention). The manifest-agreement gate asserts the
/// committed card carries exactly these.
pub const CARD_SKILL_IDS: [&str; 3] = ["build-sheet", "build-validation", "catalogue"];

// ---------------------------------------------------------------------------
// Service: the shared core both faces call
// ---------------------------------------------------------------------------

/// A loaded qudit catalog plus the operations the faces expose.
/// Cheap to clone (the catalog is shared); all operations are
/// pure reads or pure computations over it.
#[derive(Debug, Clone)]
pub struct QuditService {
    catalog: Arc<Catalog>,
}

impl QuditService {
    /// Load the catalog from a directory of TOML data files.
    ///
    /// # Errors
    ///
    /// Returns the core's typed `BuildError` when the catalog
    /// cannot be read or a record fails validation.
    pub fn load(catalog_dir: &Path) -> Result<Self, BuildError> {
        Ok(Self {
            catalog: Arc::new(Catalog::load_dir(catalog_dir)?),
        })
    }

    /// Wrap an already-loaded catalog (tests, embedders).
    #[must_use]
    pub fn from_catalog(catalog: Catalog) -> Self {
        Self {
            catalog: Arc::new(catalog),
        }
    }

    #[must_use]
    pub fn catalog_summary(&self) -> CatalogSummary {
        CatalogSummary {
            parts: self.catalog.all_parts().len(),
            laptops: self.catalog.all_laptops().len(),
            categories: Category::ALL.len(),
        }
    }

    /// List parts, optionally restricted to one category slug.
    ///
    /// # Errors
    ///
    /// Returns a message naming the slug when `category` is not a
    /// known category slug.
    pub fn list_parts(&self, category: Option<&str>) -> Result<Vec<PartSummary>, String> {
        let parts: Vec<&Part> = match category {
            None => self.catalog.all_parts(),
            Some(slug) => {
                let category = Category::from_slug(slug)
                    .ok_or_else(|| format!("unknown category slug: {slug}"))?;
                self.catalog.parts_in(category)
            }
        };
        Ok(parts
            .into_iter()
            .take(MAX_LIST_PARTS)
            .map(PartSummary::from)
            .collect())
    }

    /// One part by id, with its full spec; `None` when absent.
    #[must_use]
    pub fn get_part(&self, id: &str) -> Option<PartDetail> {
        self.catalog.part(id).map(PartDetail::from)
    }

    #[must_use]
    pub fn list_laptops(&self) -> Vec<LaptopDetail> {
        self.catalog
            .all_laptops()
            .into_iter()
            .map(LaptopDetail::from)
            .collect()
    }

    /// Evaluate a build script (the TOML authoring format the
    /// surfaces' `--script` mode consumes) and render its build
    /// sheet. This is the single computation behind the MCP
    /// validate/quote tools and the A2A build-sheet task.
    ///
    /// # Errors
    ///
    /// Returns a human-readable message when the script exceeds
    /// [`MAX_SCRIPT_BYTES`], fails to parse, or names an unknown
    /// part or laptop.
    pub fn evaluate(&self, script_toml: &str) -> Result<Evaluation, String> {
        if script_toml.len() > MAX_SCRIPT_BYTES {
            return Err(format!(
                "script exceeds the {MAX_SCRIPT_BYTES}-byte bound (got {})",
                script_toml.len()
            ));
        }
        let script = BuildScript::from_toml(script_toml).map_err(|e| e.to_string())?;
        let mut session = Session::new(&self.catalog);
        session.apply_script(&script).map_err(|e| e.to_string())?;
        let verdict = session.verdict();
        let module_issues = session.module_issues();
        let refused =
            verdict.refused() || module_issues.iter().any(|i| i.severity == Severity::Refuse);
        let compatible = verdict.compatible() && module_issues.is_empty();
        let mut issues: Vec<IssueOut> = verdict
            .issues
            .iter()
            .map(|i| IssueOut {
                rule: i.rule.to_string(),
                severity: i.severity.label().to_string(),
                message: i.message.clone(),
            })
            .collect();
        issues.extend(module_issues.iter().map(|i| IssueOut {
            rule: i.rule.to_string(),
            severity: i.severity.label().to_string(),
            message: i.message.clone(),
        }));
        Ok(Evaluation {
            compatible,
            refused,
            total_cents: session.grand_total_cents(),
            draw_w: verdict.draw_w,
            lanes_used: verdict.lanes_used,
            lane_budget: verdict.lane_budget,
            issues,
            quote_text: session.quote_text(),
            quote_json: session.quote_json(),
        })
    }
}

// ---------------------------------------------------------------------------
// Wire shapes (shared by the MCP tools; the A2A face wraps the same
// Evaluation in task artifacts)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct CatalogSummary {
    pub parts: usize,
    pub laptops: usize,
    pub categories: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PartSummary {
    pub id: String,
    pub name: String,
    pub maker: String,
    /// Category slug (e.g. `cpu`, `motherboard`).
    pub category: String,
    /// Catalog reference price in USD cents (a planning figure,
    /// not a live vendor quote).
    pub price_cents: u64,
    /// Where this record's specs come from (maker page, spec
    /// sheet, PSREF) — the record's canon pin.
    pub source: String,
}

impl From<&Part> for PartSummary {
    fn from(part: &Part) -> Self {
        Self {
            id: part.id.clone(),
            name: part.name.clone(),
            maker: part.maker.clone(),
            category: part.category.slug().to_string(),
            price_cents: part.price_cents,
            source: part.source.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct PartDetail {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub category: String,
    pub price_cents: u64,
    pub source: String,
    /// Vendor -> SKU mapping used by the price providers.
    pub skus: std::collections::BTreeMap<String, String>,
    /// The category's spec payload as a JSON object (field names
    /// match the catalog data files).
    pub spec: serde_json::Value,
}

impl From<&Part> for PartDetail {
    fn from(part: &Part) -> Self {
        Self {
            id: part.id.clone(),
            name: part.name.clone(),
            maker: part.maker.clone(),
            category: part.category.slug().to_string(),
            price_cents: part.price_cents,
            source: part.source.clone(),
            skus: part.skus.clone(),
            spec: spec_json(&part.spec),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ServiceFactOut {
    /// `soldered`, `socketed`, `service part only`, or `modular`.
    pub kind: String,
    /// The fact's own source citation; `null` renders UNVERIFIED
    /// on the surfaces and must never be presented as established.
    pub source: Option<String>,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct LaptopDetail {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub price_cents: u64,
    pub source: String,
    pub ram: ServiceFactOut,
    pub storage: ServiceFactOut,
    pub battery: ServiceFactOut,
    pub wifi: ServiceFactOut,
}

impl From<&Laptop> for LaptopDetail {
    fn from(laptop: &Laptop) -> Self {
        let fact =
            |f: &qudit_core::model::ServiceFact<qudit_core::model::ServiceKind>| ServiceFactOut {
                kind: f.value.label().to_string(),
                source: f.source.clone(),
                verified: f.verified(),
            };
        Self {
            id: laptop.id.clone(),
            name: laptop.name.clone(),
            maker: laptop.maker.clone(),
            price_cents: laptop.price_cents,
            source: laptop.source.clone(),
            ram: fact(&laptop.ram),
            storage: fact(&laptop.storage),
            battery: fact(&laptop.battery),
            wifi: fact(&laptop.wifi),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct IssueOut {
    pub rule: String,
    /// The engine's severity label: `REFUSE` or `WARN`.
    pub severity: String,
    pub message: String,
}

/// The result of evaluating one build script: the verdict fields
/// plus both build-sheet renderings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Evaluation {
    /// True when the build has no issues at all.
    pub compatible: bool,
    /// True when any issue is a refusal (the build cannot be
    /// built as specified).
    pub refused: bool,
    pub total_cents: u64,
    pub draw_w: u32,
    pub lanes_used: u32,
    pub lane_budget: u32,
    pub issues: Vec<IssueOut>,
    /// The build sheet as plain text (byte-identical to the
    /// surfaces' `--script` output for the same script).
    pub quote_text: String,
    /// The build sheet as JSON (sorted keys).
    pub quote_json: String,
}

/// Render a part's spec payload as a JSON object whose field names
/// match the catalog data files.
fn spec_json(spec: &Spec) -> serde_json::Value {
    use serde_json::json;
    match spec {
        Spec::Cpu(s) => json!({
            "socket": s.socket, "tdp_w": s.tdp_w, "cores": s.cores,
            "ecc_support": s.ecc_support,
        }),
        Spec::Motherboard(s) => json!({
            "socket": s.socket, "chipset": s.chipset,
            "memory_gen": s.memory_gen.label(), "memory_slots": s.memory_slots,
            "form_factor": s.form_factor.label(), "lane_budget": s.lane_budget,
            "lane_note": s.lane_note, "pcie_slots": s.pcie_slots,
            "m2_slots": s.m2_slots, "ecc_support": s.ecc_support,
            "requires_ecc": s.requires_ecc, "has_bmc": s.has_bmc,
        }),
        Spec::Memory(s) => json!({
            "memory_gen": s.generation.label(), "capacity_gb": s.capacity_gb,
            "sticks": s.sticks, "ecc": s.ecc,
        }),
        Spec::Gpu(s) => json!({
            "tdp_w": s.tdp_w, "lanes": s.lanes, "vram_gb": s.vram_gb,
            "length_mm": s.length_mm,
        }),
        Spec::Storage(s) => json!({
            "interface": s.interface, "capacity_gb": s.capacity_gb,
        }),
        Spec::Cooler(s) => json!({
            "height_mm": s.height_mm, "sockets": s.sockets,
            "tdp_rating_w": s.tdp_rating_w,
        }),
        Spec::PowerSupply(s) => json!({ "wattage": s.wattage }),
        Spec::Case(s) => json!({
            "max_form_factor": s.max_form_factor.label(),
            "max_cooler_height_mm": s.max_cooler_height_mm,
            "max_gpu_length_mm": s.max_gpu_length_mm,
            "rack_units": s.rack_units,
        }),
        Spec::Nic(s) => json!({
            "lanes": s.lanes, "ports": s.ports,
            "port_speed": s.port_speed.label(),
        }),
        Spec::NetworkSwitch(s) => json!({
            "ports": s.ports, "port_speed": s.port_speed.label(),
            "cage_uplinks": s.cage_uplinks,
            "uplink_speed": s.uplink_speed.map(qudit_core::model::PortSpeed::label),
        }),
        Spec::Transceiver(s) => json!({ "port_speed": s.port_speed.label() }),
        Spec::Ups(s) => json!({ "va_rating": s.va_rating }),
        Spec::LaptopModule(s) => json!({
            "module_kind": s.module_kind,
            "compatible_systems": s.compatible_systems,
        }),
        Spec::Plain => json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn service() -> QuditService {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
        QuditService::load(&dir).expect("seed catalog loads")
    }

    #[test]
    fn summary_matches_the_seed_catalog() {
        let summary = service().catalog_summary();
        assert_eq!(summary.parts, 53);
        assert_eq!(summary.laptops, 5);
        assert_eq!(summary.categories, 20);
    }

    #[test]
    fn evaluate_renders_the_workstation_example() {
        let text = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/ai-workstation.toml"),
        )
        .expect("example readable");
        let eval = service().evaluate(&text).expect("example evaluates");
        assert!(eval.compatible, "issues: {:?}", eval.issues);
        assert!(!eval.refused);
        assert_eq!(eval.lanes_used, 36);
        assert_eq!(eval.lane_budget, 40);
        assert!(eval.quote_text.contains("Verdict: COMPATIBLE"));
    }

    #[test]
    fn evaluate_refuses_the_planted_lane_violation() {
        let text = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/oversubscribed.toml"),
        )
        .expect("example readable");
        let eval = service().evaluate(&text).expect("example evaluates");
        assert!(eval.refused);
        assert!(!eval.compatible);
        assert!(
            eval.issues.iter().any(|i| i.rule == "pcie-lane-budget"),
            "issues: {:?}",
            eval.issues
        );
    }

    #[test]
    fn evaluate_bounds_and_typed_errors() {
        let svc = service();
        let big = "x".repeat(MAX_SCRIPT_BYTES + 1);
        assert!(svc.evaluate(&big).is_err());
        assert!(svc.evaluate("parts = [\"no-such-part\"]").is_err());
        assert!(svc.evaluate("this is not toml = =").is_err());
    }

    #[test]
    fn list_parts_filters_by_category() {
        let svc = service();
        let cpus = svc.list_parts(Some("cpu")).expect("cpu slug");
        assert_ne!(cpus.len(), 0);
        assert!(cpus.iter().all(|p| p.category == "cpu"));
        assert!(svc.list_parts(Some("flux-capacitor")).is_err());
        let detail = svc.get_part("cpu-7950x").expect("seed cpu exists");
        assert_eq!(detail.spec["socket"], serde_json::json!("AM5"));
    }
}
