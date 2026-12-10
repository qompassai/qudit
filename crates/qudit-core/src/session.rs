//! Build sessions and quote export.
//!
//! A [`Session`] is the document both surfaces edit: an ordered set
//! of selected part ids, plus an optional laptop with its modules.
//! Surfaces translate clicks and keystrokes into `select` /
//! `deselect` calls; everything they display — verdict, totals,
//! exported quote — is rendered from this one type, which is what
//! makes GUI/TUI parity a property of the architecture rather than
//! a hope. Rendering is deterministic: line items in category
//! order, JSON keys sorted.

use serde::Deserialize;

use crate::catalog::Catalog;
use crate::engine::{self, Issue, Verdict};
use crate::error::BuildError;
use crate::model::{Category, Part};

/// Maximum selections in one build (a bound, per Tiger Style).
pub const MAX_SELECTIONS: usize = 128;

/// Maximum quantity suffix on one script entry.
pub const MAX_QUANTITY: usize = 64;

/// One editing session over a loaded catalog.
pub struct Session<'a> {
    catalog: &'a Catalog,
    selected: Vec<String>,
    laptop_id: Option<String>,
    module_ids: Vec<String>,
}

impl<'a> Session<'a> {
    #[must_use]
    pub fn new(catalog: &'a Catalog) -> Session<'a> {
        Session {
            catalog,
            selected: Vec::new(),
            laptop_id: None,
            module_ids: Vec::new(),
        }
    }

    /// Select one instance of a part. Singleton categories replace
    /// the previous pick (configurator behaviour); repeatable
    /// categories append, duplicates included — three identical
    /// `NVMe` drives are three selections, and the lane and slot
    /// rules count each one.
    ///
    /// # Errors
    ///
    /// Returns `BuildError::UnknownPart` for an id not in the
    /// catalog, or `BuildError::TooManySelections` at the bound.
    pub fn select(&mut self, part_id: &str) -> Result<(), BuildError> {
        let part = self
            .catalog
            .part(part_id)
            .ok_or_else(|| BuildError::UnknownPart {
                id: part_id.to_string(),
            })?;
        if part.category == Category::LaptopModule {
            self.module_ids.push(part_id.to_string());
            return Ok(());
        }
        if !part.category.allows_multiple() {
            self.selected.retain(|id| {
                self.catalog
                    .part(id)
                    .is_some_and(|p| p.category != part.category)
            });
        }
        if self.selected.len() >= MAX_SELECTIONS {
            return Err(BuildError::CatalogTooLarge {
                bound: "selections",
                limit: MAX_SELECTIONS,
                actual: self.selected.len() + 1,
            });
        }
        self.selected.push(part_id.to_string());
        Ok(())
    }

    /// Remove one instance of a part (or module) from the selection.
    pub fn deselect(&mut self, part_id: &str) {
        if let Some(pos) = self.selected.iter().position(|id| id == part_id) {
            self.selected.remove(pos);
        }
        if let Some(pos) = self.module_ids.iter().position(|id| id == part_id) {
            self.module_ids.remove(pos);
        }
    }

    /// Choose the laptop for the selector side of the session.
    ///
    /// # Errors
    ///
    /// Returns `BuildError::UnknownLaptop` for an id not in the
    /// catalog.
    pub fn select_laptop(&mut self, laptop_id: &str) -> Result<(), BuildError> {
        if self.catalog.laptop(laptop_id).is_none() {
            return Err(BuildError::UnknownLaptop {
                id: laptop_id.to_string(),
            });
        }
        self.laptop_id = Some(laptop_id.to_string());
        Ok(())
    }

    #[must_use]
    pub fn laptop_id(&self) -> Option<&str> {
        self.laptop_id.as_deref()
    }

    /// Remove the laptop choice (its modules stay selected and will
    /// simply report no issues until a laptop is chosen again).
    pub fn clear_laptop(&mut self) {
        self.laptop_id = None;
    }

    #[must_use]
    pub fn selected_parts(&self) -> Vec<&Part> {
        self.selected
            .iter()
            .filter_map(|id| self.catalog.part(id))
            .collect()
    }

    #[must_use]
    pub fn module_parts(&self) -> Vec<&Part> {
        self.module_ids
            .iter()
            .filter_map(|id| self.catalog.part(id))
            .collect()
    }

    /// Evaluate the desktop build.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        engine::evaluate(&self.selected_parts(), &self.catalog.rules)
    }

    /// Evaluate laptop module compatibility (empty when no laptop).
    #[must_use]
    pub fn module_issues(&self) -> Vec<Issue> {
        let Some(id) = &self.laptop_id else {
            return Vec::new();
        };
        let Some(laptop) = self.catalog.laptop(id) else {
            return Vec::new();
        };
        engine::check_modules(id, &laptop.name, &self.module_parts())
    }

    /// Total across desktop parts, modules, and the laptop itself.
    #[must_use]
    pub fn grand_total_cents(&self) -> u64 {
        let mut total = self.verdict().total_cents;
        total += self
            .module_parts()
            .iter()
            .map(|p| p.price_cents)
            .sum::<u64>();
        if let Some(id) = &self.laptop_id
            && let Some(laptop) = self.catalog.laptop(id)
        {
            total += laptop.price_cents;
        }
        total
    }

    /// Render the quote as plain text (the export both surfaces
    /// write to `quote.txt` and print in `--script` mode).
    #[must_use]
    pub fn quote_text(&self) -> String {
        use std::fmt::Write as _;
        let verdict = self.verdict();
        let mut out = String::new();
        out.push_str("qudit build quote\n");
        out.push_str("=================\n");
        for part in ordered_parts(&self.selected_parts()) {
            let _ = writeln!(
                out,
                "[{}] {} {} — {}",
                part.category.label(),
                part.maker,
                part.name,
                money(part.price_cents)
            );
        }
        if let Some(id) = &self.laptop_id
            && let Some(laptop) = self.catalog.laptop(id)
        {
            let _ = writeln!(
                out,
                "[Laptop] {} {} — {}",
                laptop.maker,
                laptop.name,
                money(laptop.price_cents)
            );
            for part in self.module_parts() {
                let _ = writeln!(
                    out,
                    "[Laptop Module] {} {} — {}",
                    part.maker,
                    part.name,
                    money(part.price_cents)
                );
            }
        }
        let _ = writeln!(
            out,
            "Total (catalog reference prices): {}",
            money(self.grand_total_cents())
        );
        let _ = writeln!(out, "Estimated draw: {} W", verdict.draw_w);
        if verdict.lane_budget > 0 {
            let _ = writeln!(
                out,
                "PCIe lanes: {} of {} used ({})",
                verdict.lanes_used,
                verdict.lane_budget,
                verdict.lane_terms.join(", ")
            );
        }
        out.push_str(&verdict_block(&verdict, &self.module_issues()));
        out
    }

    /// Render the quote as JSON (sorted keys, stable field order).
    #[must_use]
    pub fn quote_json(&self) -> String {
        let verdict = self.verdict();
        let module_issues = self.module_issues();
        let mut items: Vec<serde_json::Value> = Vec::new();
        for part in ordered_parts(&self.selected_parts()) {
            items.push(serde_json::json!({
                "category": part.category.slug(),
                "id": part.id,
                "maker": part.maker,
                "name": part.name,
                "price_cents": part.price_cents,
            }));
        }
        if let Some(id) = &self.laptop_id
            && let Some(laptop) = self.catalog.laptop(id)
        {
            items.push(serde_json::json!({
                "category": "laptop",
                "id": laptop.id,
                "maker": laptop.maker,
                "name": laptop.name,
                "price_cents": laptop.price_cents,
            }));
        }
        for part in self.module_parts() {
            items.push(serde_json::json!({
                "category": "laptop_module",
                "id": part.id,
                "maker": part.maker,
                "name": part.name,
                "price_cents": part.price_cents,
            }));
        }
        let issues: Vec<serde_json::Value> = verdict
            .issues
            .iter()
            .chain(module_issues.iter())
            .map(|i| {
                serde_json::json!({
                    "rule": i.rule,
                    "severity": i.severity.label(),
                    "message": i.message,
                })
            })
            .collect();
        let doc = serde_json::json!({
            "tool": "qudit",
            "items": items,
            "total_cents": self.grand_total_cents(),
            "draw_w": verdict.draw_w,
            "lanes_used": verdict.lanes_used,
            "lane_budget": verdict.lane_budget,
            "issues": issues,
            "compatible": verdict.compatible() && module_issues.is_empty(),
        });
        serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string())
    }

    /// Apply a build script (see [`BuildScript`]) in file order.
    /// Entries may carry a quantity suffix, `"<part-id>*3"`, which
    /// selects that many instances (bounded by [`MAX_QUANTITY`]).
    ///
    /// # Errors
    ///
    /// Returns the first `BuildError` a script entry produces
    /// (unknown id, bad quantity, bound exceeded).
    pub fn apply_script(&mut self, script: &BuildScript) -> Result<(), BuildError> {
        if let Some(laptop) = &script.laptop {
            self.select_laptop(laptop)?;
        }
        for entry in &script.parts {
            self.select_entry(entry)?;
        }
        for entry in &script.modules {
            self.select_entry(entry)?;
        }
        Ok(())
    }

    fn select_entry(&mut self, entry: &str) -> Result<(), BuildError> {
        let (id, qty) = match entry.split_once('*') {
            Some((id, n)) => {
                let qty: usize = n.parse().map_err(|_| BuildError::BadValue {
                    part_id: id.to_string(),
                    field: "quantity",
                    value: entry.to_string(),
                })?;
                if qty == 0 || qty > MAX_QUANTITY {
                    return Err(BuildError::BadValue {
                        part_id: id.to_string(),
                        field: "quantity",
                        value: entry.to_string(),
                    });
                }
                (id, qty)
            }
            None => (entry, 1),
        };
        for _ in 0..qty {
            self.select(id)?;
        }
        Ok(())
    }
}

/// A build script: the file form of a session, used by the example
/// builds, by both surfaces' `--script` mode, and by the parity
/// gate. TOML: `parts = [...]`, optional `laptop = "..."`,
/// `modules = [...]`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct BuildScript {
    #[serde(default)]
    pub parts: Vec<String>,
    #[serde(default)]
    pub laptop: Option<String>,
    #[serde(default)]
    pub modules: Vec<String>,
}

impl BuildScript {
    /// # Errors
    ///
    /// Returns `BuildError::ScriptParse` when the text is not a
    /// valid build script.
    pub fn from_toml(text: &str) -> Result<BuildScript, BuildError> {
        toml::from_str(text).map_err(|e| BuildError::CatalogParse {
            path: "<script>".to_string(),
            message: e.to_string(),
        })
    }
}

/// Parts sorted by (category order, name) for stable rendering.
fn ordered_parts<'a>(parts: &[&'a Part]) -> Vec<&'a Part> {
    let mut ordered: Vec<&Part> = parts.to_vec();
    ordered.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    ordered
}

fn verdict_block(verdict: &Verdict, module_issues: &[Issue]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let all: Vec<&Issue> = verdict.issues.iter().chain(module_issues.iter()).collect();
    if all.is_empty() {
        out.push_str("Verdict: COMPATIBLE\n");
        return out;
    }
    if verdict.refused()
        || module_issues
            .iter()
            .any(|i| i.severity == crate::engine::Severity::Refuse)
    {
        out.push_str("Verdict: REFUSED\n");
    } else {
        out.push_str("Verdict: COMPATIBLE WITH WARNINGS\n");
    }
    for issue in all {
        let _ = writeln!(
            out,
            "  [{}] {}: {}",
            issue.severity.label(),
            issue.rule,
            issue.message
        );
    }
    out
}

/// Format USD cents as `$1,234.56` (no locale dependence).
#[must_use]
pub fn money(cents: u64) -> String {
    let dollars = cents / 100;
    let rem = cents % 100;
    let digits = dollars.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("${grouped}.{rem:02}")
}
