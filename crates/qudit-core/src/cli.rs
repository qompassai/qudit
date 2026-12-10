//! Shared non-interactive entry point for both surfaces.
//!
//! `qudit --catalog <dir> --script <file.toml> [--json]` loads the
//! catalog, applies the build script, and prints the rendered quote
//! to stdout. Both binaries call this exact function in script
//! mode, which is what makes the parity gate meaningful: any
//! divergence would have to live in the surfaces' wiring, and the
//! gate diffs the two binaries' outputs byte for byte.

use std::path::PathBuf;

use crate::catalog::Catalog;
use crate::session::{BuildScript, Session};

/// Parsed script-mode arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptArgs {
    pub catalog_dir: PathBuf,
    pub script_path: PathBuf,
    pub json: bool,
}

/// Parse script-mode arguments. Returns `None` when `--script` is
/// absent (the caller should start its interactive surface),
/// `Some(Err)` for malformed script-mode arguments.
#[must_use]
pub fn parse_script_args(args: &[String]) -> Option<Result<ScriptArgs, String>> {
    if !args.iter().any(|a| a == "--script") {
        return None;
    }
    let mut catalog_dir = PathBuf::from("catalog");
    let mut script_path: Option<PathBuf> = None;
    let mut json = false;
    let mut iter = args.iter().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--catalog" => match iter.next() {
                Some(value) => catalog_dir = PathBuf::from(value),
                None => return Some(Err("--catalog needs a directory argument".to_string())),
            },
            "--script" => match iter.next() {
                Some(value) => script_path = Some(PathBuf::from(value)),
                None => return Some(Err("--script needs a file argument".to_string())),
            },
            "--json" => json = true,
            other => return Some(Err(format!("unknown argument: {other}"))),
        }
    }
    match script_path {
        Some(script_path) => Some(Ok(ScriptArgs {
            catalog_dir,
            script_path,
            json,
        })),
        None => Some(Err("--script needs a file argument".to_string())),
    }
}

/// Run script mode and return the text to print on stdout.
///
/// # Errors
///
/// Returns a human-readable message when the catalog fails to
/// load, the script cannot be read or parsed, or a selection
/// names an unknown part.
pub fn run_script(args: &ScriptArgs) -> Result<String, String> {
    let catalog = Catalog::load_dir(&args.catalog_dir).map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&args.script_path)
        .map_err(|e| format!("script read failed: {e}"))?;
    let script = BuildScript::from_toml(&text).map_err(|e| e.to_string())?;
    let mut session = Session::new(&catalog);
    session.apply_script(&script).map_err(|e| e.to_string())?;
    if args.json {
        Ok(session.quote_json())
    } else {
        Ok(session.quote_text())
    }
}
