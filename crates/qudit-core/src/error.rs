//! Typed errors for catalog loading and session operations.
//!
//! Expected failures (bad data files, unknown part ids, duplicate
//! singleton selections) are values of this enum, never panics.

use std::fmt;

/// Every failure the core can hand back to a surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// A catalog file could not be read.
    CatalogIo { path: String, message: String },
    /// A catalog file failed to parse as TOML.
    CatalogParse { path: String, message: String },
    /// A part record is missing a field its category requires.
    MissingField {
        part_id: String,
        field: &'static str,
    },
    /// A part record carries a value outside the accepted set.
    BadValue {
        part_id: String,
        field: &'static str,
        value: String,
    },
    /// Two parts (or a part and a laptop) share one id.
    DuplicateId { id: String },
    /// A selection names a part that is not in the catalog.
    UnknownPart { id: String },
    /// A selection names a laptop that is not in the catalog.
    UnknownLaptop { id: String },
    /// The catalog exceeds a named bound (parts, laptops, file bytes).
    CatalogTooLarge {
        bound: &'static str,
        limit: usize,
        actual: usize,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CatalogIo { path, message } => {
                write!(f, "catalog read failed at {path}: {message}")
            }
            Self::CatalogParse { path, message } => {
                write!(f, "catalog parse failed at {path}: {message}")
            }
            Self::MissingField { part_id, field } => {
                write!(f, "part {part_id} is missing required field {field}")
            }
            Self::BadValue {
                part_id,
                field,
                value,
            } => {
                write!(f, "part {part_id} has bad value for {field}: {value}")
            }
            Self::DuplicateId { id } => write!(f, "duplicate catalog id: {id}"),
            Self::UnknownPart { id } => write!(f, "unknown part id: {id}"),
            Self::UnknownLaptop { id } => write!(f, "unknown laptop id: {id}"),
            Self::CatalogTooLarge {
                bound,
                limit,
                actual,
            } => {
                write!(f, "catalog {bound} exceeds limit {limit}: {actual}")
            }
        }
    }
}

impl std::error::Error for BuildError {}
