//! Domain model: parts, per-category specs, laptops, repairability.
//!
//! A [`Part`] is a validated catalog record. Raw TOML is parsed into
//! loose records first (see `catalog`); conversion into these types
//! checks every field the part's category requires, so downstream
//! code never handles an absent spec field.

use std::collections::BTreeMap;

/// Part categories, in configurator flow order. The first block is the
/// classic desktop grid; the second is the SMB on-prem extension
/// (networking and server furniture); `LaptopModule` covers the
/// Framework module system, whose parts attach to a laptop rather
/// than to a desktop build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Cpu,
    Motherboard,
    Memory,
    Gpu,
    Storage,
    Cooler,
    PowerSupply,
    Case,
    OperatingSystem,
    Monitor,
    Ups,
    Keyboard,
    Mouse,
    Accessory,
    NetworkSwitch,
    Nic,
    Transceiver,
    Rack,
    Pdu,
    LaptopModule,
}

impl Category {
    /// All categories in display order.
    pub const ALL: [Category; 20] = [
        Category::Cpu,
        Category::Motherboard,
        Category::Memory,
        Category::Gpu,
        Category::Storage,
        Category::Cooler,
        Category::PowerSupply,
        Category::Case,
        Category::OperatingSystem,
        Category::Monitor,
        Category::Ups,
        Category::Keyboard,
        Category::Mouse,
        Category::Accessory,
        Category::NetworkSwitch,
        Category::Nic,
        Category::Transceiver,
        Category::Rack,
        Category::Pdu,
        Category::LaptopModule,
    ];

    /// Stable slug used in data files and scripts.
    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Category::Cpu => "cpu",
            Category::Motherboard => "motherboard",
            Category::Memory => "memory",
            Category::Gpu => "gpu",
            Category::Storage => "storage",
            Category::Cooler => "cooler",
            Category::PowerSupply => "power_supply",
            Category::Case => "case",
            Category::OperatingSystem => "operating_system",
            Category::Monitor => "monitor",
            Category::Ups => "ups",
            Category::Keyboard => "keyboard",
            Category::Mouse => "mouse",
            Category::Accessory => "accessory",
            Category::NetworkSwitch => "network_switch",
            Category::Nic => "nic",
            Category::Transceiver => "transceiver",
            Category::Rack => "rack",
            Category::Pdu => "pdu",
            Category::LaptopModule => "laptop_module",
        }
    }

    /// Human label for the surfaces.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Category::Cpu => "CPU",
            Category::Motherboard => "Motherboard",
            Category::Memory => "Memory",
            Category::Gpu => "Graphics Cards",
            Category::Storage => "Storage",
            Category::Cooler => "CPU Cooler",
            Category::PowerSupply => "Power Supply",
            Category::Case => "Case",
            Category::OperatingSystem => "Operating System",
            Category::Monitor => "Monitors",
            Category::Ups => "UPS",
            Category::Keyboard => "Keyboard",
            Category::Mouse => "Mouse",
            Category::Accessory => "Accessories",
            Category::NetworkSwitch => "Switches",
            Category::Nic => "Network Adapters",
            Category::Transceiver => "Transceivers",
            Category::Rack => "Racks",
            Category::Pdu => "PDUs",
            Category::LaptopModule => "Laptop Modules",
        }
    }

    /// Whether a build may hold more than one part of this category.
    /// Singletons are the classic one-per-build slots; storage, GPUs,
    /// NICs, transceivers, monitors and modules legitimately repeat.
    #[must_use]
    pub fn allows_multiple(self) -> bool {
        matches!(
            self,
            Category::Gpu
                | Category::Storage
                | Category::Nic
                | Category::Transceiver
                | Category::Monitor
                | Category::Accessory
                | Category::LaptopModule
        )
    }

    /// Parse a slug from a data file.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.slug() == slug)
    }
}

/// Memory generation; the engine refuses cross-generation pairings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryGen {
    Ddr4,
    Ddr5,
}

impl MemoryGen {
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<MemoryGen> {
        match slug {
            "ddr4" => Some(MemoryGen::Ddr4),
            "ddr5" => Some(MemoryGen::Ddr5),
            _ => None,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            MemoryGen::Ddr4 => "DDR4",
            MemoryGen::Ddr5 => "DDR5",
        }
    }
}

/// Physical form factor, ordered smallest to largest so a case fits a
/// board when its rank is at least the board's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FormFactor {
    MiniItx,
    MicroAtx,
    Atx,
    Eatx,
}

impl FormFactor {
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<FormFactor> {
        match slug {
            "mini_itx" => Some(FormFactor::MiniItx),
            "micro_atx" => Some(FormFactor::MicroAtx),
            "atx" => Some(FormFactor::Atx),
            "eatx" => Some(FormFactor::Eatx),
            _ => None,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            FormFactor::MiniItx => "Mini-ITX",
            FormFactor::MicroAtx => "Micro-ATX",
            FormFactor::Atx => "ATX",
            FormFactor::Eatx => "E-ATX",
        }
    }
}

/// SFP port / module speed class. Transceivers must match a port
/// class present in the build (NIC or switch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortSpeed {
    SfpPlus10G,
    Sfp28_25G,
    Rj45_1G,
    Rj45_10G,
}

impl PortSpeed {
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<PortSpeed> {
        match slug {
            "sfp+_10g" => Some(PortSpeed::SfpPlus10G),
            "sfp28_25g" => Some(PortSpeed::Sfp28_25G),
            "rj45_1g" => Some(PortSpeed::Rj45_1G),
            "rj45_10g" => Some(PortSpeed::Rj45_10G),
            _ => None,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            PortSpeed::SfpPlus10G => "SFP+ 10G",
            PortSpeed::Sfp28_25G => "SFP28 25G",
            PortSpeed::Rj45_1G => "RJ45 1G",
            PortSpeed::Rj45_10G => "RJ45 10GBase-T",
        }
    }

    /// Whether this class needs a transceiver module (fiber/DAC cage)
    /// as opposed to a fixed copper port.
    #[must_use]
    pub fn is_cage(self) -> bool {
        matches!(self, PortSpeed::SfpPlus10G | PortSpeed::Sfp28_25G)
    }
}

/// Per-category specification payload. Every variant carries exactly
/// the fields the compatibility engine reads for that category.
#[derive(Debug, Clone, PartialEq)]
pub enum Spec {
    Cpu(CpuSpec),
    Motherboard(BoardSpec),
    Memory(MemorySpec),
    Gpu(GpuSpec),
    Storage(StorageSpec),
    Cooler(CoolerSpec),
    PowerSupply(PsuSpec),
    Case(CaseSpec),
    Nic(NicSpec),
    NetworkSwitch(SwitchSpec),
    Transceiver(TransceiverSpec),
    Ups(UpsSpec),
    LaptopModule(ModuleSpec),
    /// Categories with no engine inputs yet (OS, monitor, keyboard,
    /// mouse, accessory, rack, PDU) carry no spec payload in v1.
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuSpec {
    pub socket: String,
    pub tdp_w: u32,
    pub cores: u32,
    pub ecc_support: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardSpec {
    pub socket: String,
    pub chipset: String,
    pub memory_gen: MemoryGen,
    pub memory_slots: u32,
    pub form_factor: FormFactor,
    /// Usable `PCIe` device lanes this board exposes across its slots
    /// and M.2 sockets, per the maker's slot-sharing documentation.
    /// The lane budget rule sums device lanes against this number.
    pub lane_budget: u32,
    /// Why `lane_budget` holds; cited in refusal messages.
    pub lane_note: String,
    pub pcie_slots: u32,
    pub m2_slots: u32,
    pub ecc_support: bool,
    /// Board requires ECC memory (typical of server boards).
    pub requires_ecc: bool,
    /// Has a BMC with IPMI remote management.
    pub has_bmc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemorySpec {
    pub generation: MemoryGen,
    pub capacity_gb: u32,
    pub sticks: u32,
    pub ecc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuSpec {
    pub tdp_w: u32,
    pub lanes: u32,
    pub vram_gb: u32,
    pub length_mm: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSpec {
    /// "nvme" devices consume 4 `PCIe` lanes and one M.2 slot;
    /// "sata" devices consume neither.
    pub interface: String,
    pub capacity_gb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoolerSpec {
    pub height_mm: u32,
    pub sockets: Vec<String>,
    pub tdp_rating_w: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PsuSpec {
    pub wattage: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseSpec {
    pub max_form_factor: FormFactor,
    pub max_cooler_height_mm: u32,
    pub max_gpu_length_mm: u32,
    /// Rack units consumed, for rackmount cases; 0 for towers.
    pub rack_units: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicSpec {
    pub lanes: u32,
    pub ports: u32,
    pub port_speed: PortSpeed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchSpec {
    pub ports: u32,
    pub port_speed: PortSpeed,
    /// Cage (SFP+/SFP28) uplink ports, if any.
    pub cage_uplinks: u32,
    pub uplink_speed: Option<PortSpeed>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransceiverSpec {
    pub port_speed: PortSpeed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsSpec {
    pub va_rating: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleSpec {
    /// "mainboard", "expansion", "gpu", "input", "memory", "storage".
    pub module_kind: String,
    /// Laptop ids this module fits.
    pub compatible_systems: Vec<String>,
}

/// One validated catalog part.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub category: Category,
    /// Catalog reference price in USD cents. This is a planning
    /// figure recorded in the data file, NOT a live vendor quote;
    /// live prices arrive only as provider annotations.
    pub price_cents: u64,
    /// Where the specs in this record come from (maker page, spec
    /// sheet, PSREF). The canon pin for this record.
    pub source: String,
    /// Vendor -> SKU mapping used by price providers.
    pub skus: BTreeMap<String, String>,
    pub spec: Spec,
}

/// How serviceable one laptop subsystem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceKind {
    /// Soldered to the mainboard; replacement means a board swap.
    Soldered,
    /// Socketed / slotted; user-replaceable with hand tools.
    Socketed,
    /// Glued or otherwise service-hostile but a documented service
    /// part exists (typical of batteries in thin laptops).
    ServicePartOnly,
    /// Fixed at purchase through a module bay (Framework-style).
    Modular,
}

impl ServiceKind {
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<ServiceKind> {
        match slug {
            "soldered" => Some(ServiceKind::Soldered),
            "socketed" => Some(ServiceKind::Socketed),
            "service_part_only" => Some(ServiceKind::ServicePartOnly),
            "modular" => Some(ServiceKind::Modular),
            _ => None,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            ServiceKind::Soldered => "soldered",
            ServiceKind::Socketed => "socketed",
            ServiceKind::ServicePartOnly => "service part only",
            ServiceKind::Modular => "modular",
        }
    }
}

/// One repairability fact with its evidence. A fact whose `source`
/// is `None` renders as UNVERIFIED everywhere it appears; the
/// surfaces must never present it as established.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceFact<T> {
    pub value: T,
    pub source: Option<String>,
}

impl<T> ServiceFact<T> {
    #[must_use]
    pub fn verified(&self) -> bool {
        self.source.is_some()
    }
}

/// A laptop (or fixed-configuration small system) in the selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laptop {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub price_cents: u64,
    pub source: String,
    pub ram: ServiceFact<ServiceKind>,
    pub storage: ServiceFact<ServiceKind>,
    pub battery: ServiceFact<ServiceKind>,
    pub wifi: ServiceFact<ServiceKind>,
}
