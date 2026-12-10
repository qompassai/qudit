//! Enrichment for the catalogue surfaces: per-part explanations and
//! metric tables with tier chips, computed from the validated
//! catalogue records and nothing else. A fact that is not in a
//! part's record does not appear here; a metric whose category
//! values have no spread carries no tier rather than a fabricated
//! one.
//!
//! Tier rule (mechanical): within the part's own category, a metric's
//! values are ranked; the part's tier is the tertile of its
//! midpoint rank — score = (2·less + (equal − 1)) / (2·(n − 1)),
//! where `less` counts peers strictly worse than the part (direction
//! applied) and `equal` counts peers sharing its value, itself
//! included. Score ≥ 2/3 is TOP, ≥ 1/3 is MID, otherwise BOTTOM.
//! Fewer than two peers, or all peers equal (no spread), yields no
//! tier. Directions per metric are named at each metric's
//! definition below: capability metrics (cores, VRAM, capacity,
//! wattage, ratings, clearances, ports, speed) are higher-better;
//! TDP and price are lower-better (less heat to clear, less money
//! spent). Physical dimensions (GPU length, cooler height) and
//! consumption figures (`PCIe` lanes) are fit facts, not class
//! merit, and are listed untiered.

use crate::catalog::Catalog;
use crate::model::{
    BoardSpec, CaseSpec, Category, CoolerSpec, CpuSpec, GpuSpec, Laptop, MemorySpec, ModuleSpec,
    NicSpec, Part, PortSpeed, PsuSpec, Spec, StorageSpec, SwitchSpec, TransceiverSpec, UpsSpec,
};
use crate::session::money;

/// Where a part sits in its category for one metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Top,
    Mid,
    Bottom,
}

impl Tier {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Tier::Top => "TOP",
            Tier::Mid => "MID",
            Tier::Bottom => "BOTTOM",
        }
    }
}

/// One row of a part's metric table: a labelled value and, where
/// the tier rule produced one, its tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metric {
    pub label: String,
    pub value: String,
    pub tier: Option<Tier>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    HigherBetter,
    LowerBetter,
}

/// A metric before tiering: the raw value the tier rule ranks, its
/// display form, and whether it is tiered at all.
struct RawMetric {
    label: &'static str,
    display: String,
    value: f64,
    dir: Dir,
    tiered: bool,
}

impl RawMetric {
    fn tiered(label: &'static str, display: String, value: f64, dir: Dir) -> RawMetric {
        RawMetric {
            label,
            display,
            value,
            dir,
            tiered: true,
        }
    }

    fn fact(label: &'static str, display: String) -> RawMetric {
        RawMetric {
            label,
            display,
            value: 0.0,
            dir: Dir::HigherBetter,
            tiered: false,
        }
    }
}

/// The tier rule, exposed for the gate tests. `values` is the
/// category's full value list for the metric (the part's own value
/// included); `higher_is_better` orients the ranking.
#[must_use]
pub fn tier_for(values: &[f64], value: f64, higher_is_better: bool) -> Option<Tier> {
    let n = values.len();
    if n < 2 {
        return None;
    }
    let (mut less, mut equal) = (0usize, 0usize);
    for &v in values {
        let worse = if higher_is_better {
            v < value
        } else {
            v > value
        };
        if worse {
            less += 1;
        } else if (v - value).abs() < f64::EPSILON {
            equal += 1;
        }
    }
    if equal == n {
        return None; // no spread: every peer shares the value
    }
    // Midpoint-rank score as an exact fraction: num / den.
    let num = 2 * less + (equal - 1);
    let den = 2 * (n - 1);
    if 3 * num >= 2 * den {
        Some(Tier::Top)
    } else if 3 * num >= den {
        Some(Tier::Mid)
    } else {
        Some(Tier::Bottom)
    }
}

fn finish(mine: Vec<RawMetric>, peers: &[Vec<RawMetric>]) -> Vec<Metric> {
    mine.into_iter()
        .map(|m| {
            let tier = if m.tiered {
                let values: Vec<f64> = peers
                    .iter()
                    .filter_map(|pm| pm.iter().find(|x| x.label == m.label).map(|x| x.value))
                    .collect();
                tier_for(&values, m.value, m.dir == Dir::HigherBetter)
            } else {
                None
            };
            Metric {
                label: m.label.to_string(),
                value: m.display,
                tier,
            }
        })
        .collect()
}

fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn speed_gbps(speed: PortSpeed) -> f64 {
    match speed {
        PortSpeed::Rj45_1G => 1.0,
        PortSpeed::SfpPlus10G | PortSpeed::Rj45_10G => 10.0,
        PortSpeed::Sfp28_25G => 25.0,
    }
}

/// Prices in the catalogue are far below 2^53 cents, so the cast
/// to f64 for ranking is exact.
#[allow(clippy::cast_precision_loss)]
fn price_value(cents: u64) -> f64 {
    cents as f64
}

fn price_metric(part: &Part) -> RawMetric {
    RawMetric::tiered(
        "Price",
        money(part.price_cents),
        price_value(part.price_cents),
        Dir::LowerBetter,
    )
}

fn metrics_cpu(out: &mut Vec<RawMetric>, s: &CpuSpec) {
    out.push(RawMetric::tiered(
        "Cores",
        s.cores.to_string(),
        f64::from(s.cores),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "TDP",
        format!("{} W", s.tdp_w),
        f64::from(s.tdp_w),
        Dir::LowerBetter,
    ));
}

fn metrics_board(out: &mut Vec<RawMetric>, s: &BoardSpec) {
    out.push(RawMetric::tiered(
        "PCIe lane budget",
        s.lane_budget.to_string(),
        f64::from(s.lane_budget),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "PCIe slots",
        s.pcie_slots.to_string(),
        f64::from(s.pcie_slots),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "M.2 slots",
        s.m2_slots.to_string(),
        f64::from(s.m2_slots),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "Memory slots",
        s.memory_slots.to_string(),
        f64::from(s.memory_slots),
        Dir::HigherBetter,
    ));
}

fn metrics_memory(out: &mut Vec<RawMetric>, s: &MemorySpec) {
    out.push(RawMetric::tiered(
        "Capacity",
        format!("{} GB", s.capacity_gb),
        f64::from(s.capacity_gb),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::fact("Sticks", s.sticks.to_string()));
}

fn metrics_gpu(out: &mut Vec<RawMetric>, s: &GpuSpec) {
    out.push(RawMetric::tiered(
        "VRAM",
        format!("{} GB", s.vram_gb),
        f64::from(s.vram_gb),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "TDP",
        format!("{} W", s.tdp_w),
        f64::from(s.tdp_w),
        Dir::LowerBetter,
    ));
    out.push(RawMetric::fact("Length", format!("{} mm", s.length_mm)));
}

fn metrics_storage(out: &mut Vec<RawMetric>, s: &StorageSpec) {
    out.push(RawMetric::tiered(
        "Capacity",
        format!("{} GB", grouped(u64::from(s.capacity_gb))),
        f64::from(s.capacity_gb),
        Dir::HigherBetter,
    ));
}

fn metrics_cooler(out: &mut Vec<RawMetric>, s: &CoolerSpec) {
    out.push(RawMetric::tiered(
        "TDP rating",
        format!("{} W", s.tdp_rating_w),
        f64::from(s.tdp_rating_w),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::fact("Height", format!("{} mm", s.height_mm)));
}

fn metrics_psu(out: &mut Vec<RawMetric>, s: &PsuSpec) {
    out.push(RawMetric::tiered(
        "Wattage",
        format!("{} W", s.wattage),
        f64::from(s.wattage),
        Dir::HigherBetter,
    ));
}

fn metrics_case(out: &mut Vec<RawMetric>, s: &CaseSpec) {
    out.push(RawMetric::tiered(
        "GPU clearance",
        format!("{} mm", s.max_gpu_length_mm),
        f64::from(s.max_gpu_length_mm),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "Cooler clearance",
        format!("{} mm", s.max_cooler_height_mm),
        f64::from(s.max_cooler_height_mm),
        Dir::HigherBetter,
    ));
    if s.rack_units > 0 {
        out.push(RawMetric::fact("Rack units", format!("{}U", s.rack_units)));
    }
}

fn metrics_nic(out: &mut Vec<RawMetric>, s: &NicSpec) {
    out.push(RawMetric::tiered(
        "Port speed",
        s.port_speed.label().to_string(),
        speed_gbps(s.port_speed),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::tiered(
        "Ports",
        s.ports.to_string(),
        f64::from(s.ports),
        Dir::HigherBetter,
    ));
    out.push(RawMetric::fact("PCIe lanes", s.lanes.to_string()));
}

fn metrics_switch(out: &mut Vec<RawMetric>, s: &SwitchSpec) {
    out.push(RawMetric::tiered(
        "Ports",
        s.ports.to_string(),
        f64::from(s.ports),
        Dir::HigherBetter,
    ));
    if s.cage_uplinks > 0 {
        out.push(RawMetric::fact("Cage uplinks", s.cage_uplinks.to_string()));
    }
}

fn metrics_transceiver(out: &mut Vec<RawMetric>, s: &TransceiverSpec) {
    out.push(RawMetric::tiered(
        "Port speed",
        s.port_speed.label().to_string(),
        speed_gbps(s.port_speed),
        Dir::HigherBetter,
    ));
}

fn metrics_ups(out: &mut Vec<RawMetric>, s: &UpsSpec) {
    out.push(RawMetric::tiered(
        "VA rating",
        format!("{} VA", grouped(u64::from(s.va_rating))),
        f64::from(s.va_rating),
        Dir::HigherBetter,
    ));
}

fn raw_metrics_part(part: &Part) -> Vec<RawMetric> {
    let mut out: Vec<RawMetric> = Vec::new();
    match &part.spec {
        Spec::Cpu(s) => metrics_cpu(&mut out, s),
        Spec::Motherboard(s) => metrics_board(&mut out, s),
        Spec::Memory(s) => metrics_memory(&mut out, s),
        Spec::Gpu(s) => metrics_gpu(&mut out, s),
        Spec::Storage(s) => metrics_storage(&mut out, s),
        Spec::Cooler(s) => metrics_cooler(&mut out, s),
        Spec::PowerSupply(s) => metrics_psu(&mut out, s),
        Spec::Case(s) => metrics_case(&mut out, s),
        Spec::Nic(s) => metrics_nic(&mut out, s),
        Spec::NetworkSwitch(s) => metrics_switch(&mut out, s),
        Spec::Transceiver(s) => metrics_transceiver(&mut out, s),
        Spec::Ups(s) => metrics_ups(&mut out, s),
        Spec::LaptopModule(_) | Spec::Plain => {}
    }
    out.push(price_metric(part));
    out
}

/// The metric table for one part, tiered against its category.
#[must_use]
pub fn part_metrics(catalog: &Catalog, part: &Part) -> Vec<Metric> {
    let peers: Vec<Vec<RawMetric>> = catalog
        .parts_in(part.category)
        .iter()
        .map(|p| raw_metrics_part(p))
        .collect();
    finish(raw_metrics_part(part), &peers)
}

/// The metric table for one laptop: the selector carries price as
/// its only ranked figure; serviceability is prose (see
/// [`laptop_explanation`]), not a metric.
#[must_use]
pub fn laptop_metrics(catalog: &Catalog, laptop: &Laptop) -> Vec<Metric> {
    let values: Vec<f64> = catalog
        .all_laptops()
        .iter()
        .map(|l| price_value(l.price_cents))
        .collect();
    vec![Metric {
        label: "Price".to_string(),
        value: money(laptop.price_cents),
        tier: tier_for(&values, price_value(laptop.price_cents), false),
    }]
}

fn explain_cpu(head: &str, s: &CpuSpec) -> String {
    format!(
        "{head} — a {}-core {} processor. The core count is the build's \
         parallel-work budget, and its {} W TDP is the heat the cooler \
         must clear and a floor under power-supply sizing. {}",
        s.cores,
        s.socket,
        s.tdp_w,
        if s.ecc_support {
            "It supports ECC memory, which suits it to server and \
             workstation builds that check memory errors."
        } else {
            "It has no ECC memory support, so it belongs in performance \
             desktops rather than error-checked server builds."
        }
    )
}

fn explain_board(head: &str, s: &BoardSpec) -> String {
    format!(
        "{head} — a {} {} motherboard for {} processors, with {} {} \
         memory slots. It exposes {} usable PCIe lanes across {} slots \
         and {} M.2 sockets. {} {} {}",
        s.form_factor.label(),
        s.chipset,
        s.socket,
        s.memory_slots,
        s.memory_gen.label(),
        s.lane_budget,
        s.pcie_slots,
        s.m2_slots,
        s.lane_note,
        if s.has_bmc {
            "Its BMC with IPMI allows remote management without a \
             working OS."
        } else {
            ""
        },
        if s.ecc_support {
            "It supports ECC memory."
        } else {
            "It does not support ECC memory."
        }
    )
}

fn explain_memory(head: &str, s: &MemorySpec) -> String {
    format!(
        "{head} — a {} GB {} memory kit of {} sticks{}. Capacity is the \
         build's working-set room; the generation must match the \
         motherboard's slots, which the compatibility engine enforces.",
        s.capacity_gb,
        s.generation.label(),
        s.sticks,
        if s.ecc {
            ", with ECC error checking"
        } else {
            ", without ECC"
        }
    )
}

fn explain_gpu(head: &str, s: &GpuSpec) -> String {
    format!(
        "{head} — a graphics card with {} GB of video memory. VRAM \
         bounds the models and textures it can hold — the binding \
         constraint for local AI work — and its {} W draw drives \
         power-supply sizing. At {} mm long it needs a case with at \
         least that much GPU clearance.",
        s.vram_gb, s.tdp_w, s.length_mm
    )
}

fn explain_storage(head: &str, s: &StorageSpec) -> String {
    format!(
        "{head} — {} GB of {} storage. {}",
        grouped(u64::from(s.capacity_gb)),
        if s.interface == "nvme" {
            "NVMe"
        } else {
            "SATA"
        },
        if s.interface == "nvme" {
            "As an NVMe device it consumes four PCIe lanes and one \
             M.2 slot."
        } else {
            "As a SATA device it consumes no PCIe lanes and no M.2 \
             slot."
        }
    )
}

fn explain_cooler(head: &str, s: &CoolerSpec) -> String {
    format!(
        "{head} — a CPU cooler with a {} W planning rating, standing \
         {} mm tall. The rating must cover the processor's TDP and \
         the height must fit the case's cooler clearance; it mounts \
         on {}.",
        s.tdp_rating_w,
        s.height_mm,
        s.sockets.join(", ")
    )
}

fn explain_psu(head: &str, s: &PsuSpec) -> String {
    format!(
        "{head} — a {} W power supply. Its wattage must cover the \
         build's estimated draw with headroom; the verdict panel \
         tracks the running total.",
        s.wattage
    )
}

fn explain_case(head: &str, s: &CaseSpec) -> String {
    format!(
        "{head} — a case taking boards up to {}, with room for \
         coolers {} mm tall and graphics cards {} mm long.{} These \
         clearances are the fit constraints the engine checks parts \
         against.",
        s.max_form_factor.label(),
        s.max_cooler_height_mm,
        s.max_gpu_length_mm,
        if s.rack_units > 0 {
            format!(" It is a {}U rackmount chassis.", s.rack_units)
        } else {
            String::new()
        }
    )
}

fn explain_nic(head: &str, s: &NicSpec) -> String {
    format!(
        "{head} — a network adapter with {} {} ports on a PCIe x{} \
         card. Port speed and count set the build's network \
         ceiling. {}",
        s.ports,
        s.port_speed.label(),
        s.lanes,
        if s.port_speed.is_cage() {
            "Its cage ports take transceiver modules, which the \
             engine matches by speed class."
        } else {
            "Its RJ45 ports take plain copper cables."
        }
    )
}

fn explain_switch(head: &str, s: &SwitchSpec) -> String {
    format!(
        "{head} — a network switch with {} ports at {}.{} Port \
         count is how many devices the build's network can land in \
         one box.",
        s.ports,
        s.port_speed.label(),
        if s.cage_uplinks > 0 {
            format!(
                " It also carries {} cage uplinks{}.",
                s.cage_uplinks,
                match s.uplink_speed {
                    Some(u) => format!(" at {}", u.label()),
                    None => String::new(),
                }
            )
        } else {
            String::new()
        }
    )
}

fn explain_transceiver(head: &str, s: &TransceiverSpec) -> String {
    format!(
        "{head} — a {} transceiver module. It plugs into a matching \
         {} cage on a network adapter or switch; the engine refuses \
         pairings across speed classes.",
        s.port_speed.label(),
        s.port_speed.label()
    )
}

fn explain_ups(head: &str, s: &UpsSpec) -> String {
    format!(
        "{head} — a {} VA uninterruptible power supply. The VA \
         rating is the load it can carry through an outage; how \
         long it carries it depends on the actual draw, which the \
         verdict estimates.",
        grouped(u64::from(s.va_rating))
    )
}

fn explain_module(catalog: &Catalog, head: &str, s: &ModuleSpec) -> String {
    let systems: Vec<String> = s
        .compatible_systems
        .iter()
        .map(|id| {
            catalog
                .laptop(id)
                .map_or_else(|| id.clone(), |l| l.name.clone())
        })
        .collect();
    format!(
        "{head} — a {} module for the Framework laptop line. It \
         fits: {}. The engine refuses it paired with any other \
         system.",
        s.module_kind,
        systems.join("; ")
    )
}

/// What a part is and what its headline specs mean for a build,
/// written from the record's own fields.
#[must_use]
pub fn part_explanation(catalog: &Catalog, part: &Part) -> String {
    let head = format!("{} {}", part.maker, part.name);
    match &part.spec {
        Spec::Cpu(s) => explain_cpu(&head, s),
        Spec::Motherboard(s) => explain_board(&head, s),
        Spec::Memory(s) => explain_memory(&head, s),
        Spec::Gpu(s) => explain_gpu(&head, s),
        Spec::Storage(s) => explain_storage(&head, s),
        Spec::Cooler(s) => explain_cooler(&head, s),
        Spec::PowerSupply(s) => explain_psu(&head, s),
        Spec::Case(s) => explain_case(&head, s),
        Spec::Nic(s) => explain_nic(&head, s),
        Spec::NetworkSwitch(s) => explain_switch(&head, s),
        Spec::Transceiver(s) => explain_transceiver(&head, s),
        Spec::Ups(s) => explain_ups(&head, s),
        Spec::LaptopModule(s) => explain_module(catalog, &head, s),
        Spec::Plain => format!(
            "{head} — {}. The catalogue records no engine-checked \
             specification for {} in v1; judge it by the maker's \
             listing cited below.",
            plain_role(part.category),
            part.category.label().to_lowercase()
        ),
    }
}

fn plain_role(category: Category) -> &'static str {
    match category {
        Category::OperatingSystem => "the operating system the build boots into",
        Category::Monitor => "a display for the build",
        Category::Keyboard => "a keyboard for the build",
        Category::Mouse => "a mouse for the build",
        Category::Accessory => "an accessory for the build",
        Category::Rack => "rack furniture the build mounts into",
        Category::Pdu => "a power distribution unit for the rack",
        _ => "a part for the build",
    }
}

/// What a laptop is, on the selector's own axis: serviceability.
#[must_use]
pub fn laptop_explanation(laptop: &Laptop) -> String {
    format!(
        "{} {} — a complete system in the selector, priced as one \
         line. This selector's axis is serviceability: RAM is {}, \
         storage is {}, the battery is {}, and WiFi is {}. Socketed \
         parts swap with hand tools; soldered parts mean a \
         board-level repair; service-part-only parts exist but go \
         through a service procedure. Any field marked UNVERIFIED in \
         the list carries no cited source.",
        laptop.maker,
        laptop.name,
        laptop.ram.value.label(),
        laptop.storage.value.label(),
        laptop.battery.value.label(),
        laptop.wifi.value.label()
    )
}
