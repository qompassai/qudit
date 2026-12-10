//! GUI/TUI parity gate.
//!
//! For every example build, run BOTH surface binaries in --script
//! mode and require byte-identical stdout. The surfaces share the
//! core session and the core script entry point, so a divergence
//! here means a surface's wiring broke — exactly what this gate
//! exists to catch. Content assertions ride along so two identical
//! empty outputs cannot pass vacuously.

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bin_dir() -> PathBuf {
    match std::env::var("QUDIT_BIN_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => workspace_root().join("target/debug"),
    }
}

fn run(bin: &str, script: &str, json: bool) -> String {
    let root = workspace_root();
    let mut cmd = Command::new(bin_dir().join(bin));
    cmd.arg("--catalog").arg(root.join("catalog"));
    cmd.arg("--script").arg(root.join("examples").join(script));
    if json {
        cmd.arg("--json");
    }
    let output = cmd.output().unwrap_or_else(|e| panic!("spawn {bin}: {e}"));
    assert!(
        output.status.success(),
        "{bin} failed on {script}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("stdout is utf8")
}

const EXAMPLES: [&str; 6] = [
    "ai-workstation.toml",
    "microserver.toml",
    "oversubscribed.toml",
    "ddr-mismatch.toml",
    "underwatt.toml",
    "framework-16.toml",
];

#[test]
fn gui_and_tui_render_identical_quotes_for_every_example() {
    for example in EXAMPLES {
        let gui = run("qudit", example, false);
        let tui = run("qudit-tui", example, false);
        assert!(!gui.is_empty(), "empty GUI output for {example}");
        assert!(
            gui.contains("qudit build quote"),
            "header missing for {example}"
        );
        assert_eq!(gui, tui, "GUI/TUI divergence on {example}");
    }
}

#[test]
fn gui_and_tui_render_identical_json() {
    let gui = run("qudit", "ai-workstation.toml", true);
    let tui = run("qudit-tui", "ai-workstation.toml", true);
    assert_eq!(gui, tui);
    assert!(gui.contains("\"compatible\": true"), "json verdict: {gui}");
}

#[test]
fn both_surfaces_agree_on_the_planted_refusal() {
    let gui = run("qudit", "oversubscribed.toml", false);
    assert!(gui.contains("Verdict: REFUSED"), "verdict line: {gui}");
    assert!(gui.contains("pcie-lane-budget"), "rule id: {gui}");
    assert!(gui.contains("52"), "lane arithmetic: {gui}");
}
