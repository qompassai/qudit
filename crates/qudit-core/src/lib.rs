//! qudit-core — the centre of qudit.
//!
//! Everything the surfaces show is computed here: the parts catalog
//! (data files the Owner can correct without recompiling), the
//! compatibility engine, build sessions, quote export, and vendor
//! price providers. The Slint GUI and the Ratatui TUI are thin shells
//! over this crate; identical selections through either surface yield
//! byte-identical verdicts and totals because both call the same
//! [`session::Session`].
//!
//! Contracts:
//! - Catalog data is validated at load; a malformed record is a typed
//!   error naming the part and field, never a panic.
//! - The engine is deterministic: issues are emitted in rule order,
//!   line items in category order, and JSON with sorted keys.
//! - Prices from vendors are refreshable annotations with a fetch
//!   timestamp, never catalog truth.

#![forbid(unsafe_code)]

pub mod catalog;
pub mod cli;
pub mod engine;
pub mod enrich;
pub mod error;
pub mod model;
pub mod pricing;
pub mod session;

pub use catalog::Catalog;
pub use engine::{Issue, Severity, Verdict};
pub use error::BuildError;
pub use model::{Category, Laptop, Part};
pub use session::Session;
