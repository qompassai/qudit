//! Catalog loading: TOML data files -> validated domain types.
//!
//! Data files are the product's source of truth for parts. The
//! Owner corrects a spec by editing a TOML record, never by
//! recompiling. Loading is two-phase: serde parses loose records,
//! then conversion validates every field a category requires and
//! fails with a typed error naming the part and the field.
//!
//! Bounds (Tiger Style): at most [`MAX_PARTS`] parts, [`MAX_LAPTOPS`]
//! laptops, and [`MAX_FILE_BYTES`] per file. A catalog past a bound
//! is refused, not truncated.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::error::BuildError;
use crate::model::{
    BoardSpec, CaseSpec, Category, CoolerSpec, CpuSpec, FormFactor, GpuSpec, Laptop, MemoryGen,
    MemorySpec, ModuleSpec, NicSpec, Part, PortSpeed, PsuSpec, ServiceFact, ServiceKind, Spec,
    StorageSpec, SwitchSpec, TransceiverSpec, UpsSpec,
};

pub const MAX_PARTS: usize = 10_000;
pub const MAX_LAPTOPS: usize = 2_000;
pub const MAX_FILE_BYTES: usize = 4_194_304;
pub const MAX_FILES: usize = 256;

/// Engine parameters, themselves data (`catalog/rules.toml`) so the
/// Owner tunes policy without recompiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    /// PSU must cover estimated draw times this percentage.
    pub psu_headroom_percent: u32,
    /// Baseline draw (board, fans, USB) in watts.
    pub base_draw_w: u32,
    /// Draw per storage device in watts.
    pub storage_draw_w: u32,
    /// Draw per NIC in watts.
    pub nic_draw_w: u32,
    /// A vendor price older than this many days renders STALE.
    pub stale_price_days: i64,
    /// Unix time the catalog reference prices were recorded.
    pub catalog_as_of_unix: i64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            psu_headroom_percent: 125,
            base_draw_w: 75,
            storage_draw_w: 8,
            nic_draw_w: 15,
            stale_price_days: 7,
            catalog_as_of_unix: 1_767_225_600, // 2026-01-01T00:00:00Z placeholder; data file wins
        }
    }
}

/// The loaded catalog: parts and laptops by id, plus engine rules.
/// Maps are `BTreeMap`s so every listing is in deterministic order.
#[derive(Debug, Clone)]
pub struct Catalog {
    parts: BTreeMap<String, Part>,
    laptops: BTreeMap<String, Laptop>,
    pub rules: Rules,
}

impl Catalog {
    /// Load every `.toml` file under `dir` (non-recursive). Files
    /// named `rules.toml` set engine rules; files named
    /// `laptops.toml` carry laptop records; every other file carries
    /// part records.
    ///
    /// # Errors
    ///
    /// Returns `BuildError` when the directory cannot be read, a
    /// file exceeds the size bounds, a record fails validation, or
    /// two records share an id.
    pub fn load_dir(dir: &Path) -> Result<Catalog, BuildError> {
        let mut files = list_toml_files(dir)?;
        files.sort();
        let mut catalog = Catalog {
            parts: BTreeMap::new(),
            laptops: BTreeMap::new(),
            rules: Rules::default(),
        };
        for path in files {
            catalog.load_file(&path)?;
        }
        if catalog.parts.len() > MAX_PARTS {
            return Err(BuildError::CatalogTooLarge {
                bound: "parts",
                limit: MAX_PARTS,
                actual: catalog.parts.len(),
            });
        }
        if catalog.laptops.len() > MAX_LAPTOPS {
            return Err(BuildError::CatalogTooLarge {
                bound: "laptops",
                limit: MAX_LAPTOPS,
                actual: catalog.laptops.len(),
            });
        }
        Ok(catalog)
    }

    fn load_file(&mut self, path: &Path) -> Result<(), BuildError> {
        let text = read_bounded(path)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "rules.toml" {
            let raw: RawRules = parse_toml(path, &text)?;
            self.rules = raw.into_rules();
            return Ok(());
        }
        if name == "laptops.toml" {
            let raw: RawLaptopFile = parse_toml(path, &text)?;
            for raw_laptop in raw.laptops {
                let laptop = convert_laptop(raw_laptop)?;
                let id = laptop.id.clone();
                if self.laptops.insert(id.clone(), laptop).is_some() || self.parts.contains_key(&id)
                {
                    return Err(BuildError::DuplicateId { id });
                }
            }
            return Ok(());
        }
        let raw: RawPartFile = parse_toml(path, &text)?;
        for raw_part in raw.parts {
            let part = convert_part(raw_part)?;
            let id = part.id.clone();
            if self.parts.insert(id.clone(), part).is_some() || self.laptops.contains_key(&id) {
                return Err(BuildError::DuplicateId { id });
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn part(&self, id: &str) -> Option<&Part> {
        self.parts.get(id)
    }

    #[must_use]
    pub fn laptop(&self, id: &str) -> Option<&Laptop> {
        self.laptops.get(id)
    }

    /// All parts of one category, in id order.
    #[must_use]
    pub fn parts_in(&self, category: Category) -> Vec<&Part> {
        self.parts
            .values()
            .filter(|p| p.category == category)
            .collect()
    }

    #[must_use]
    pub fn all_parts(&self) -> Vec<&Part> {
        self.parts.values().collect()
    }

    #[must_use]
    pub fn all_laptops(&self) -> Vec<&Laptop> {
        self.laptops.values().collect()
    }
}

fn list_toml_files(dir: &Path) -> Result<Vec<PathBuf>, BuildError> {
    let entries = std::fs::read_dir(dir).map_err(|e| BuildError::CatalogIo {
        path: dir.display().to_string(),
        message: e.to_string(),
    })?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| BuildError::CatalogIo {
            path: dir.display().to_string(),
            message: e.to_string(),
        })?;
        let path = entry.path();
        if path.extension().and_then(|x| x.to_str()) == Some("toml") {
            files.push(path);
        }
        if files.len() > MAX_FILES {
            return Err(BuildError::CatalogTooLarge {
                bound: "files",
                limit: MAX_FILES,
                actual: files.len(),
            });
        }
    }
    Ok(files)
}

fn read_bounded(path: &Path) -> Result<String, BuildError> {
    let bytes = std::fs::read(path).map_err(|e| BuildError::CatalogIo {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(BuildError::CatalogTooLarge {
            bound: "file bytes",
            limit: MAX_FILE_BYTES,
            actual: bytes.len(),
        });
    }
    String::from_utf8(bytes).map_err(|e| BuildError::CatalogParse {
        path: path.display().to_string(),
        message: e.to_string(),
    })
}

fn parse_toml<T: for<'de> Deserialize<'de>>(path: &Path, text: &str) -> Result<T, BuildError> {
    toml::from_str(text).map_err(|e| BuildError::CatalogParse {
        path: path.display().to_string(),
        message: e.to_string(),
    })
}

// ---------------------------------------------------------------------------
// Raw records: every spec field optional at parse time; conversion
// below is where required-field contracts are enforced.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawRules {
    psu_headroom_percent: Option<u32>,
    base_draw_w: Option<u32>,
    storage_draw_w: Option<u32>,
    nic_draw_w: Option<u32>,
    stale_price_days: Option<i64>,
    catalog_as_of_unix: Option<i64>,
}

impl RawRules {
    fn into_rules(self) -> Rules {
        let d = Rules::default();
        Rules {
            psu_headroom_percent: self.psu_headroom_percent.unwrap_or(d.psu_headroom_percent),
            base_draw_w: self.base_draw_w.unwrap_or(d.base_draw_w),
            storage_draw_w: self.storage_draw_w.unwrap_or(d.storage_draw_w),
            nic_draw_w: self.nic_draw_w.unwrap_or(d.nic_draw_w),
            stale_price_days: self.stale_price_days.unwrap_or(d.stale_price_days),
            catalog_as_of_unix: self.catalog_as_of_unix.unwrap_or(d.catalog_as_of_unix),
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawPartFile {
    #[serde(default)]
    parts: Vec<RawPart>,
}

#[derive(Debug, Deserialize)]
struct RawPart {
    id: String,
    name: String,
    maker: String,
    category: String,
    price_cents: u64,
    source: String,
    #[serde(default)]
    skus: BTreeMap<String, String>,
    #[serde(default)]
    spec: RawSpec,
}

#[derive(Debug, Default, Deserialize)]
struct RawSpec {
    socket: Option<String>,
    tdp_w: Option<u32>,
    cores: Option<u32>,
    ecc_support: Option<bool>,
    chipset: Option<String>,
    memory_gen: Option<String>,
    memory_slots: Option<u32>,
    form_factor: Option<String>,
    lane_budget: Option<u32>,
    lane_note: Option<String>,
    pcie_slots: Option<u32>,
    m2_slots: Option<u32>,
    requires_ecc: Option<bool>,
    has_bmc: Option<bool>,
    capacity_gb: Option<u32>,
    sticks: Option<u32>,
    ecc: Option<bool>,
    lanes: Option<u32>,
    vram_gb: Option<u32>,
    length_mm: Option<u32>,
    interface: Option<String>,
    height_mm: Option<u32>,
    sockets: Option<Vec<String>>,
    tdp_rating_w: Option<u32>,
    wattage: Option<u32>,
    max_form_factor: Option<String>,
    max_cooler_height_mm: Option<u32>,
    max_gpu_length_mm: Option<u32>,
    rack_units: Option<u32>,
    ports: Option<u32>,
    port_speed: Option<String>,
    cage_uplinks: Option<u32>,
    uplink_speed: Option<String>,
    va_rating: Option<u32>,
    module_kind: Option<String>,
    compatible_systems: Option<Vec<String>>,
}

fn req<T>(part_id: &str, field: &'static str, value: Option<T>) -> Result<T, BuildError> {
    value.ok_or_else(|| BuildError::MissingField {
        part_id: part_id.to_string(),
        field,
    })
}

fn bad(part_id: &str, field: &'static str, value: &str) -> BuildError {
    BuildError::BadValue {
        part_id: part_id.to_string(),
        field,
        value: value.to_string(),
    }
}

fn convert_part(raw: RawPart) -> Result<Part, BuildError> {
    let category = Category::from_slug(&raw.category)
        .ok_or_else(|| bad(&raw.id, "category", &raw.category))?;
    let s = raw.spec;
    let id = raw.id.as_str();
    let spec = match category {
        Category::Cpu => Spec::Cpu(CpuSpec {
            socket: req(id, "socket", s.socket)?,
            tdp_w: req(id, "tdp_w", s.tdp_w)?,
            cores: req(id, "cores", s.cores)?,
            ecc_support: req(id, "ecc_support", s.ecc_support)?,
        }),
        Category::Motherboard => Spec::Motherboard(BoardSpec {
            socket: req(id, "socket", s.socket.clone())?,
            chipset: req(id, "chipset", s.chipset)?,
            memory_gen: parse_gen(id, &req(id, "memory_gen", s.memory_gen)?)?,
            memory_slots: req(id, "memory_slots", s.memory_slots)?,
            form_factor: parse_ff(id, &req(id, "form_factor", s.form_factor)?)?,
            lane_budget: req(id, "lane_budget", s.lane_budget)?,
            lane_note: req(id, "lane_note", s.lane_note)?,
            pcie_slots: req(id, "pcie_slots", s.pcie_slots)?,
            m2_slots: req(id, "m2_slots", s.m2_slots)?,
            ecc_support: req(id, "ecc_support", s.ecc_support)?,
            requires_ecc: s.requires_ecc.unwrap_or(false),
            has_bmc: s.has_bmc.unwrap_or(false),
        }),
        Category::Memory => Spec::Memory(MemorySpec {
            generation: parse_gen(id, &req(id, "memory_gen", s.memory_gen)?)?,
            capacity_gb: req(id, "capacity_gb", s.capacity_gb)?,
            sticks: req(id, "sticks", s.sticks)?,
            ecc: req(id, "ecc", s.ecc)?,
        }),
        Category::Gpu => Spec::Gpu(GpuSpec {
            tdp_w: req(id, "tdp_w", s.tdp_w)?,
            lanes: req(id, "lanes", s.lanes)?,
            vram_gb: req(id, "vram_gb", s.vram_gb)?,
            length_mm: req(id, "length_mm", s.length_mm)?,
        }),
        Category::Storage => Spec::Storage(StorageSpec {
            interface: req(id, "interface", s.interface)?,
            capacity_gb: req(id, "capacity_gb", s.capacity_gb)?,
        }),
        Category::Cooler => Spec::Cooler(CoolerSpec {
            height_mm: req(id, "height_mm", s.height_mm)?,
            sockets: req(id, "sockets", s.sockets)?,
            tdp_rating_w: req(id, "tdp_rating_w", s.tdp_rating_w)?,
        }),
        Category::PowerSupply => Spec::PowerSupply(PsuSpec {
            wattage: req(id, "wattage", s.wattage)?,
        }),
        Category::Case => Spec::Case(CaseSpec {
            max_form_factor: parse_ff(id, &req(id, "max_form_factor", s.max_form_factor)?)?,
            max_cooler_height_mm: req(id, "max_cooler_height_mm", s.max_cooler_height_mm)?,
            max_gpu_length_mm: req(id, "max_gpu_length_mm", s.max_gpu_length_mm)?,
            rack_units: s.rack_units.unwrap_or(0),
        }),
        Category::Nic => Spec::Nic(NicSpec {
            lanes: req(id, "lanes", s.lanes)?,
            ports: req(id, "ports", s.ports)?,
            port_speed: parse_speed(id, &req(id, "port_speed", s.port_speed)?)?,
        }),
        Category::NetworkSwitch => Spec::NetworkSwitch(SwitchSpec {
            ports: req(id, "ports", s.ports)?,
            port_speed: parse_speed(id, &req(id, "port_speed", s.port_speed.clone())?)?,
            cage_uplinks: s.cage_uplinks.unwrap_or(0),
            uplink_speed: match s.uplink_speed {
                Some(v) => Some(parse_speed(id, &v)?),
                None => None,
            },
        }),
        Category::Transceiver => Spec::Transceiver(TransceiverSpec {
            port_speed: parse_speed(id, &req(id, "port_speed", s.port_speed)?)?,
        }),
        Category::Ups => Spec::Ups(UpsSpec {
            va_rating: req(id, "va_rating", s.va_rating)?,
        }),
        Category::LaptopModule => Spec::LaptopModule(ModuleSpec {
            module_kind: req(id, "module_kind", s.module_kind)?,
            compatible_systems: req(id, "compatible_systems", s.compatible_systems)?,
        }),
        Category::OperatingSystem
        | Category::Monitor
        | Category::Keyboard
        | Category::Mouse
        | Category::Accessory
        | Category::Rack
        | Category::Pdu => Spec::Plain,
    };
    Ok(Part {
        id: raw.id,
        name: raw.name,
        maker: raw.maker,
        category,
        price_cents: raw.price_cents,
        source: raw.source,
        skus: raw.skus,
        spec,
    })
}

fn parse_gen(part_id: &str, value: &str) -> Result<MemoryGen, BuildError> {
    MemoryGen::from_slug(value).ok_or_else(|| bad(part_id, "memory_gen", value))
}

fn parse_ff(part_id: &str, value: &str) -> Result<FormFactor, BuildError> {
    FormFactor::from_slug(value).ok_or_else(|| bad(part_id, "form_factor", value))
}

fn parse_speed(part_id: &str, value: &str) -> Result<PortSpeed, BuildError> {
    PortSpeed::from_slug(value).ok_or_else(|| bad(part_id, "port_speed", value))
}

#[derive(Debug, Deserialize)]
struct RawLaptopFile {
    #[serde(default)]
    laptops: Vec<RawLaptop>,
}

#[derive(Debug, Deserialize)]
struct RawLaptop {
    id: String,
    name: String,
    maker: String,
    price_cents: u64,
    source: String,
    ram: RawFact,
    storage: RawFact,
    battery: RawFact,
    wifi: RawFact,
}

#[derive(Debug, Deserialize)]
struct RawFact {
    kind: String,
    source: Option<String>,
}

fn convert_laptop(raw: RawLaptop) -> Result<Laptop, BuildError> {
    let raw_id = raw.id.clone();
    let fact = |f: RawFact, field: &'static str| -> Result<ServiceFact<ServiceKind>, BuildError> {
        let value = ServiceKind::from_slug(&f.kind).ok_or_else(|| bad(&raw_id, field, &f.kind))?;
        Ok(ServiceFact {
            value,
            source: f.source,
        })
    };
    Ok(Laptop {
        id: raw.id,
        name: raw.name,
        maker: raw.maker,
        price_cents: raw.price_cents,
        source: raw.source,
        ram: fact(raw.ram, "ram")?,
        storage: fact(raw.storage, "storage")?,
        battery: fact(raw.battery, "battery")?,
        wifi: fact(raw.wifi, "wifi")?,
    })
}
