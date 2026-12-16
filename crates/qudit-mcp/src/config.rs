//! qudit-mcp's own configuration file: the catalogue directory
//! default and the A2A port default — the server's behaviour
//! settings, as opposed to the catalogue DATA it reads.
//!
//! Resolution: the file is `$XDG_CONFIG_HOME/qudit/qudit.toml`
//! (env-first; fallback `~/.config/qudit/qudit.toml`). Precedence
//! per setting: explicit flag > environment (A2A port only,
//! `QUDIT_A2A_PORT`) > this file > compiled-in default. A missing
//! file is not an error; a file that exists but does not parse is
//! a hard error naming the file.

use std::path::PathBuf;

use serde::Deserialize;

/// The settings the config file may carry.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    /// Default catalogue directory (the `--catalog` default).
    pub catalog_dir: Option<PathBuf>,
    /// Default A2A port (the `--a2a-port` / `QUDIT_A2A_PORT` default).
    pub a2a_port: Option<u16>,
}

/// The config home: `$XDG_CONFIG_HOME` when set non-empty, else
/// `$HOME/.config`. Pure for testability.
fn config_home(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg {
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg));
        }
    }
    home.map(|h| PathBuf::from(h).join(".config"))
}

/// The default config file: `<config home>/qudit/qudit.toml`.
pub fn config_path() -> Option<PathBuf> {
    config_home(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
    .map(|home| home.join("qudit").join("qudit.toml"))
}

/// Load the config file at `path`: missing file → defaults;
/// malformed file → an error naming the file.
///
/// # Errors
/// The file exists but cannot be read or parsed.
pub fn load_from(path: &std::path::Path) -> Result<FileConfig, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(FileConfig::default()),
        Err(e) => return Err(format!("read config {}: {e}", path.display())),
    };
    toml::from_str(&text).map_err(|e| format!("parse config {}: {e}", path.display()))
}

/// Load the config file from its XDG default location.
///
/// # Errors
/// The file exists but cannot be read or parsed.
pub fn load() -> Result<FileConfig, String> {
    match config_path() {
        Some(path) => load_from(&path),
        None => Ok(FileConfig::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn config_home_prefers_xdg_then_dot_config() {
        assert_eq!(
            config_home(
                Some(OsString::from("/cfg")),
                Some(OsString::from("/home/u"))
            ),
            Some(PathBuf::from("/cfg"))
        );
        assert_eq!(
            config_home(None, Some(OsString::from("/home/u"))),
            Some(PathBuf::from("/home/u/.config"))
        );
        assert_eq!(
            config_home(Some(OsString::new()), Some(OsString::from("/home/u"))),
            Some(PathBuf::from("/home/u/.config"))
        );
    }

    #[test]
    fn missing_file_is_defaults_not_error() {
        let dir = std::env::temp_dir().join(format!("qudit-cfg-{}", std::process::id()));
        let cfg = load_from(&dir.join("absent.toml")).unwrap();
        assert!(cfg.catalog_dir.is_none());
        assert!(cfg.a2a_port.is_none());
    }

    #[test]
    fn file_parses_and_broken_file_names_itself() {
        let dir = std::env::temp_dir().join(format!("qudit-cfg2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("qudit.toml");
        std::fs::write(&path, "catalog_dir = \"/cat\"\na2a_port = 9999\n").unwrap();
        let cfg = load_from(&path).unwrap();
        assert_eq!(cfg.catalog_dir, Some(PathBuf::from("/cat")));
        assert_eq!(cfg.a2a_port, Some(9999));
        std::fs::write(&path, "a2a_port = \"wide\"\n").unwrap();
        let err = load_from(&path).unwrap_err();
        assert!(err.contains("qudit.toml"), "error names the file: {err}");
        std::fs::remove_dir_all(&dir).ok();
    }
}
