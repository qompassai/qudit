//! Compatibility engine v1.
//!
//! Rules are evaluated in a fixed order over the selected parts and
//! produce a deterministic [`Verdict`]: a list of [`Issue`]s (each
//! tagged with its rule id), the estimated power draw, the `PCIe` lane
//! arithmetic, and the price total. Two severities exist on purpose:
//! `Refuse` means the build cannot work as selected; `Warn` means it
//! works but a professional would flag it (under-headroom PSU, small
//! UPS). The planted-control tests pin both behaviours.
//!
//! Lane model: each motherboard record carries a `lane_budget` — the
//! usable `PCIe` device lanes the board exposes, per the maker's
//! slot-sharing documentation, with the rationale in `lane_note`.
//! GPUs, NICs and `NVMe` drives consume lanes; the engine sums them
//! and refuses, showing the full arithmetic, when the sum exceeds
//! the budget. This is the classic silent failure of AI-workstation
//! builds (second GPU + dual-port fiber NIC + `NVMe` array) made loud.

use crate::catalog::Rules;
use crate::model::{Category, Part, PortSpeed, Spec};

/// Issue severity: refusal blocks the build; warning flags it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Refuse,
    Warn,
}

impl Severity {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Severity::Refuse => "REFUSE",
            Severity::Warn => "WARN",
        }
    }
}

/// One engine finding, tagged with the rule that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub rule: &'static str,
    pub severity: Severity,
    pub message: String,
}

/// The outcome of evaluating one build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub issues: Vec<Issue>,
    /// Estimated continuous draw in watts (0 when no CPU selected).
    pub draw_w: u32,
    /// `PCIe` lane arithmetic, one human-readable term per consumer,
    /// e.g. "GPU NVIDIA RTX 4090: 16". Empty when no board selected.
    pub lane_terms: Vec<String>,
    pub lanes_used: u32,
    pub lane_budget: u32,
    /// Sum of catalog reference prices, USD cents.
    pub total_cents: u64,
}

impl Verdict {
    #[must_use]
    pub fn refused(&self) -> bool {
        self.issues.iter().any(|i| i.severity == Severity::Refuse)
    }

    #[must_use]
    pub fn compatible(&self) -> bool {
        !self.refused()
    }
}

fn refuse(rule: &'static str, message: String) -> Issue {
    Issue {
        rule,
        severity: Severity::Refuse,
        message,
    }
}

fn warn(rule: &'static str, message: String) -> Issue {
    Issue {
        rule,
        severity: Severity::Warn,
        message,
    }
}

/// Evaluate a desktop build (laptop modules are checked separately
/// by [`check_modules`]). `parts` is the full selection; singleton
/// categories are expected to appear at most once — the session
/// layer enforces that, and if a duplicate slips through, the first
/// in category order wins here so the verdict stays deterministic.
#[must_use]
pub fn evaluate(parts: &[&Part], rules: &Rules) -> Verdict {
    let ctx = Ctx::new(parts);
    let mut issues = Vec::new();
    check_socket(&ctx, &mut issues);
    check_memory(&ctx, &mut issues);
    check_ecc(&ctx, &mut issues);
    check_form_factor(&ctx, &mut issues);
    check_cooler(&ctx, &mut issues);
    check_gpu_fit(&ctx, &mut issues);
    let lanes = check_lanes(&ctx, &mut issues);
    check_slots(&ctx, &mut issues);
    let draw_w = estimate_draw(&ctx, rules);
    check_psu(&ctx, rules, draw_w, &mut issues);
    check_transceivers(&ctx, &mut issues);
    check_ups(&ctx, draw_w, &mut issues);
    let total_cents = parts.iter().map(|p| p.price_cents).sum();
    Verdict {
        issues,
        draw_w,
        lane_terms: lanes.0,
        lanes_used: lanes.1,
        lane_budget: lanes.2,
        total_cents,
    }
}

/// Check Framework-style modules against a chosen laptop.
#[must_use]
pub fn check_modules(laptop_id: &str, laptop_name: &str, modules: &[&Part]) -> Vec<Issue> {
    let mut issues = Vec::new();
    for part in modules {
        if let Spec::LaptopModule(spec) = &part.spec
            && !spec.compatible_systems.iter().any(|s| s == laptop_id)
        {
            issues.push(refuse(
                "module-compat",
                format!(
                    "module {} ({}) does not fit {}",
                    part.name, spec.module_kind, laptop_name
                ),
            ));
        }
    }
    issues
}

/// Indexed view over a selection: first part per singleton category,
/// plus the repeatable-category lists the rules iterate.
struct Ctx<'a> {
    cpu: Option<&'a Part>,
    board: Option<&'a Part>,
    memory: Option<&'a Part>,
    cooler: Option<&'a Part>,
    psu: Option<&'a Part>,
    case: Option<&'a Part>,
    ups: Option<&'a Part>,
    gpus: Vec<&'a Part>,
    storage: Vec<&'a Part>,
    nics: Vec<&'a Part>,
    transceivers: Vec<&'a Part>,
    switches: Vec<&'a Part>,
}

impl<'a> Ctx<'a> {
    fn new(parts: &[&'a Part]) -> Ctx<'a> {
        let first = |cat: Category| parts.iter().copied().find(|p| p.category == cat);
        let all = |cat: Category| {
            parts
                .iter()
                .copied()
                .filter(|p| p.category == cat)
                .collect::<Vec<_>>()
        };
        Ctx {
            cpu: first(Category::Cpu),
            board: first(Category::Motherboard),
            memory: first(Category::Memory),
            cooler: first(Category::Cooler),
            psu: first(Category::PowerSupply),
            case: first(Category::Case),
            ups: first(Category::Ups),
            gpus: all(Category::Gpu),
            storage: all(Category::Storage),
            nics: all(Category::Nic),
            transceivers: all(Category::Transceiver),
            switches: all(Category::NetworkSwitch),
        }
    }
}

fn check_socket(ctx: &Ctx, issues: &mut Vec<Issue>) {
    if let (Some(cpu), Some(board)) = (ctx.cpu, ctx.board)
        && let (Spec::Cpu(c), Spec::Motherboard(b)) = (&cpu.spec, &board.spec)
        && c.socket != b.socket
    {
        issues.push(refuse(
            "socket-match",
            format!(
                "CPU {} is socket {} but board {} is socket {}",
                cpu.name, c.socket, board.name, b.socket
            ),
        ));
    }
}

fn check_memory(ctx: &Ctx, issues: &mut Vec<Issue>) {
    if let (Some(mem), Some(board)) = (ctx.memory, ctx.board)
        && let (Spec::Memory(m), Spec::Motherboard(b)) = (&mem.spec, &board.spec)
    {
        if m.generation != b.memory_gen {
            issues.push(refuse(
                "memory-generation",
                format!(
                    "memory kit {} is {} but board {} takes {}",
                    mem.name,
                    m.generation.label(),
                    board.name,
                    b.memory_gen.label()
                ),
            ));
        }
        if m.sticks > b.memory_slots {
            issues.push(refuse(
                "memory-slots",
                format!(
                    "memory kit {} has {} sticks but board {} has {} slots",
                    mem.name, m.sticks, board.name, b.memory_slots
                ),
            ));
        }
    }
}

fn check_ecc(ctx: &Ctx, issues: &mut Vec<Issue>) {
    let (Some(mem), Some(board)) = (ctx.memory, ctx.board) else {
        return;
    };
    let (Spec::Memory(m), Spec::Motherboard(b)) = (&mem.spec, &board.spec) else {
        return;
    };
    if b.requires_ecc && !m.ecc {
        issues.push(refuse(
            "ecc-required",
            format!(
                "board {} requires ECC memory but kit {} is non-ECC",
                board.name, mem.name
            ),
        ));
        return;
    }
    if m.ecc && !b.ecc_support {
        issues.push(refuse(
            "ecc-support",
            format!(
                "kit {} is ECC but board {} does not support ECC",
                mem.name, board.name
            ),
        ));
        return;
    }
    if m.ecc
        && let Some(cpu) = ctx.cpu
        && let Spec::Cpu(c) = &cpu.spec
        && !c.ecc_support
    {
        issues.push(refuse(
            "ecc-support",
            format!(
                "kit {} is ECC but CPU {} does not support ECC",
                mem.name, cpu.name
            ),
        ));
    }
}

fn check_form_factor(ctx: &Ctx, issues: &mut Vec<Issue>) {
    if let (Some(board), Some(case)) = (ctx.board, ctx.case)
        && let (Spec::Motherboard(b), Spec::Case(c)) = (&board.spec, &case.spec)
        && b.form_factor > c.max_form_factor
    {
        issues.push(refuse(
            "form-factor",
            format!(
                "board {} is {} but case {} fits at most {}",
                board.name,
                b.form_factor.label(),
                case.name,
                c.max_form_factor.label()
            ),
        ));
    }
}

fn check_cooler(ctx: &Ctx, issues: &mut Vec<Issue>) {
    let Some(cooler) = ctx.cooler else { return };
    let Spec::Cooler(k) = &cooler.spec else {
        return;
    };
    if let Some(cpu) = ctx.cpu
        && let Spec::Cpu(c) = &cpu.spec
    {
        if !k.sockets.iter().any(|s| s == &c.socket) {
            issues.push(refuse(
                "cooler-socket",
                format!("cooler {} does not mount socket {}", cooler.name, c.socket),
            ));
        }
        if k.tdp_rating_w < c.tdp_w {
            issues.push(refuse(
                "cooler-tdp",
                format!(
                    "cooler {} is rated {}W but CPU {} is {}W TDP",
                    cooler.name, k.tdp_rating_w, cpu.name, c.tdp_w
                ),
            ));
        }
    }
    if let Some(case) = ctx.case
        && let Spec::Case(cs) = &case.spec
        && k.height_mm > cs.max_cooler_height_mm
    {
        issues.push(refuse(
            "cooler-clearance",
            format!(
                "cooler {} is {}mm tall but case {} allows {}mm",
                cooler.name, k.height_mm, case.name, cs.max_cooler_height_mm
            ),
        ));
    }
}

fn check_gpu_fit(ctx: &Ctx, issues: &mut Vec<Issue>) {
    let Some(case) = ctx.case else { return };
    let Spec::Case(cs) = &case.spec else { return };
    for gpu in &ctx.gpus {
        if let Spec::Gpu(g) = &gpu.spec
            && g.length_mm > cs.max_gpu_length_mm
        {
            issues.push(refuse(
                "gpu-clearance",
                format!(
                    "GPU {} is {}mm long but case {} allows {}mm",
                    gpu.name, g.length_mm, case.name, cs.max_gpu_length_mm
                ),
            ));
        }
    }
}

/// Returns (terms, used, budget).
fn check_lanes(ctx: &Ctx, issues: &mut Vec<Issue>) -> (Vec<String>, u32, u32) {
    let Some(board) = ctx.board else {
        return (Vec::new(), 0, 0);
    };
    let Spec::Motherboard(b) = &board.spec else {
        return (Vec::new(), 0, 0);
    };
    let mut terms: Vec<String> = Vec::new();
    let mut used: u32 = 0;
    for gpu in &ctx.gpus {
        if let Spec::Gpu(g) = &gpu.spec {
            terms.push(format!("GPU {}: {}", gpu.name, g.lanes));
            used += g.lanes;
        }
    }
    for nic in &ctx.nics {
        if let Spec::Nic(n) = &nic.spec {
            terms.push(format!("NIC {}: {}", nic.name, n.lanes));
            used += n.lanes;
        }
    }
    for dev in &ctx.storage {
        if let Spec::Storage(s) = &dev.spec
            && s.interface == "nvme"
        {
            terms.push(format!("NVMe {}: 4", dev.name));
            used += 4;
        }
    }
    if used > b.lane_budget {
        issues.push(refuse(
            "pcie-lane-budget",
            format!(
                "PCIe lanes oversubscribed: {} = {} lanes used, board {} budget is {} ({})",
                terms.join(" + "),
                used,
                board.name,
                b.lane_budget,
                b.lane_note
            ),
        ));
    }
    (terms, used, b.lane_budget)
}

fn check_slots(ctx: &Ctx, issues: &mut Vec<Issue>) {
    let Some(board) = ctx.board else { return };
    let Spec::Motherboard(b) = &board.spec else {
        return;
    };
    let slot_devices = ctx.gpus.len() + ctx.nics.len();
    if count_u32(slot_devices) > b.pcie_slots {
        issues.push(refuse(
            "pcie-slots",
            format!(
                "build needs {} PCIe slot devices (GPUs + NICs) but board {} has {} slots",
                slot_devices, board.name, b.pcie_slots
            ),
        ));
    }
    let nvme_count = ctx
        .storage
        .iter()
        .filter(|d| matches!(&d.spec, Spec::Storage(s) if s.interface == "nvme"))
        .count();
    if count_u32(nvme_count) > b.m2_slots {
        issues.push(refuse(
            "m2-slots",
            format!(
                "build has {} NVMe drives but board {} has {} M.2 slots",
                nvme_count, board.name, b.m2_slots
            ),
        ));
    }
}

/// Selection counts are bounded by the session's `MAX_SELECTIONS`,
/// so this never saturates in practice; the fallback keeps the
/// conversion total instead of panicking.
fn count_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn estimate_draw(ctx: &Ctx, rules: &Rules) -> u32 {
    let Some(cpu) = ctx.cpu else { return 0 };
    let Spec::Cpu(c) = &cpu.spec else { return 0 };
    let mut draw = c.tdp_w + rules.base_draw_w;
    for gpu in &ctx.gpus {
        if let Spec::Gpu(g) = &gpu.spec {
            draw += g.tdp_w;
        }
    }
    draw += rules.storage_draw_w * count_u32(ctx.storage.len());
    draw += rules.nic_draw_w * count_u32(ctx.nics.len());
    draw
}

fn check_psu(ctx: &Ctx, rules: &Rules, draw_w: u32, issues: &mut Vec<Issue>) {
    let Some(psu) = ctx.psu else { return };
    if draw_w == 0 {
        return;
    }
    let Spec::PowerSupply(p) = &psu.spec else {
        return;
    };
    let required = draw_w * rules.psu_headroom_percent / 100;
    if p.wattage < required {
        issues.push(warn(
            "psu-headroom",
            format!(
                "PSU {} is {}W; estimated draw {}W with {}% headroom needs {}W",
                psu.name, p.wattage, draw_w, rules.psu_headroom_percent, required
            ),
        ));
    }
}

fn check_transceivers(ctx: &Ctx, issues: &mut Vec<Issue>) {
    if ctx.transceivers.is_empty() {
        return;
    }
    let mut cage_speeds: Vec<PortSpeed> = Vec::new();
    for nic in &ctx.nics {
        if let Spec::Nic(n) = &nic.spec
            && n.port_speed.is_cage()
        {
            cage_speeds.push(n.port_speed);
        }
    }
    for sw in &ctx.switches {
        if let Spec::NetworkSwitch(s) = &sw.spec {
            if s.port_speed.is_cage() {
                cage_speeds.push(s.port_speed);
            }
            if let Some(up) = s.uplink_speed
                && up.is_cage()
            {
                cage_speeds.push(up);
            }
        }
    }
    for trx in &ctx.transceivers {
        if let Spec::Transceiver(t) = &trx.spec
            && !cage_speeds.contains(&t.port_speed)
        {
            issues.push(refuse(
                "transceiver-port-match",
                format!(
                    "transceiver {} is {} but no NIC or switch cage in the build takes it",
                    trx.name,
                    t.port_speed.label()
                ),
            ));
        }
    }
}

fn check_ups(ctx: &Ctx, draw_w: u32, issues: &mut Vec<Issue>) {
    let Some(ups) = ctx.ups else { return };
    if draw_w == 0 {
        return;
    }
    let Spec::Ups(u) = &ups.spec else { return };
    // Nameplate VA at a conservative 0.6 power factor approximates
    // the usable wattage of a line-interactive UPS.
    let usable_w = u.va_rating * 60 / 100;
    if usable_w < draw_w {
        issues.push(warn(
            "ups-capacity",
            format!(
                "UPS {} is {}VA (~{}W usable) but estimated draw is {}W",
                ups.name, u.va_rating, usable_w, draw_w
            ),
        ));
    }
}
