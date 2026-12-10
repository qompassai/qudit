//! Engine gate tests: the seed example builds must pass clean, and
//! every planted control must fail (or warn) exactly as designed.
//! A control that stops tripping is a failing gate, not a pass.

use std::path::PathBuf;

use qudit_core::session::BuildScript;
use qudit_core::{Catalog, Session};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn catalog() -> Catalog {
    Catalog::load_dir(&workspace_root().join("catalog")).expect("seed catalog must load")
}

fn run_example(name: &str) -> (Vec<String>, qudit_core::Verdict, Vec<qudit_core::Issue>) {
    let cat = catalog();
    let path = workspace_root().join("examples").join(name);
    let text = std::fs::read_to_string(&path).expect("example script readable");
    let script = BuildScript::from_toml(&text).expect("example script parses");
    let mut session = Session::new(&cat);
    session
        .apply_script(&script)
        .expect("example script applies");
    let messages: Vec<String> = session
        .verdict()
        .issues
        .iter()
        .map(|i| i.message.clone())
        .collect();
    (messages, session.verdict(), session.module_issues())
}

fn script_session(parts: &[&str]) -> (Catalog, Vec<qudit_core::Issue>) {
    let cat = catalog();
    let script = BuildScript {
        parts: parts.iter().map(|s| (*s).to_string()).collect(),
        laptop: None,
        modules: Vec::new(),
    };
    let mut session = Session::new(&cat);
    session.apply_script(&script).expect("script applies");
    let issues = session.verdict().issues;
    (cat, issues)
}

#[test]
fn catalog_loads_with_expected_shape() {
    let cat = catalog();
    assert!(
        cat.all_parts().len() >= 40,
        "parts: {}",
        cat.all_parts().len()
    );
    assert_eq!(cat.all_laptops().len(), 5);
    // Framework line is first-class: both laptops and modules exist.
    assert!(cat.laptop("laptop-fw13").is_some());
    assert!(cat.laptop("laptop-fw16").is_some());
    assert!(cat.laptop("laptop-fw-desktop").is_some());
    assert!(cat.part("fw16-gpu-7700s").is_some());
}

#[test]
fn ai_workstation_passes_clean() {
    let (_messages, verdict, module_issues) = run_example("ai-workstation.toml");
    assert!(verdict.issues.is_empty(), "issues: {:?}", verdict.issues);
    assert_eq!(module_issues, [] as [qudit_core::Issue; 0]);
    assert_eq!(verdict.lanes_used, 36);
    assert_eq!(verdict.lane_budget, 40);
    assert_eq!(verdict.draw_w, 734);
}

#[test]
fn microserver_passes_clean() {
    let (_messages, verdict, _) = run_example("microserver.toml");
    assert!(verdict.issues.is_empty(), "issues: {:?}", verdict.issues);
    assert_eq!(verdict.lanes_used, 16);
    assert_eq!(verdict.lane_budget, 24);
}

#[test]
fn planted_lane_oversubscription_is_refused_with_arithmetic() {
    let (_messages, verdict, _) = run_example("oversubscribed.toml");
    assert!(verdict.refused());
    let issue = verdict
        .issues
        .iter()
        .find(|i| i.rule == "pcie-lane-budget")
        .expect("lane budget refusal present");
    assert!(
        issue.message.contains("52"),
        "arithmetic in message: {}",
        issue.message
    );
    assert!(
        issue.message.contains("40"),
        "budget in message: {}",
        issue.message
    );
}

#[test]
fn planted_ddr_mismatch_is_refused() {
    let (_messages, verdict, _) = run_example("ddr-mismatch.toml");
    assert!(verdict.refused());
    assert!(verdict.issues.iter().any(|i| i.rule == "memory-generation"));
}

#[test]
fn planted_underwatt_psu_warns_but_does_not_refuse() {
    let (_messages, verdict, _) = run_example("underwatt.toml");
    assert!(
        verdict.compatible(),
        "under-watt is a warning class: {:?}",
        verdict.issues
    );
    assert!(
        verdict
            .issues
            .iter()
            .any(|i| i.rule == "psu-headroom" && i.severity == qudit_core::Severity::Warn)
    );
}

#[test]
fn planted_socket_mismatch_is_refused() {
    let (_cat, issues) = script_session(&["cpu-14900k", "board-proart-x670e"]);
    assert!(issues.iter().any(|i| i.rule == "socket-match"));
}

#[test]
fn planted_ecc_on_non_ecc_board_is_refused() {
    let (_cat, issues) = script_session(&["cpu-7950x", "board-z790-tomahawk", "mem-ddr5-ecc-64"]);
    assert!(
        issues.iter().any(|i| i.rule == "ecc-support"),
        "issues: {issues:?}"
    );
}

#[test]
fn framework16_modules_pass() {
    let (_messages, _verdict, module_issues) = run_example("framework-16.toml");
    assert!(module_issues.is_empty(), "issues: {module_issues:?}");
}

#[test]
fn planted_module_on_wrong_system_is_refused() {
    let cat = catalog();
    let script = BuildScript {
        parts: Vec::new(),
        laptop: Some("laptop-fw-desktop".to_string()),
        modules: vec!["fw-memory-ddr5-32".to_string()],
    };
    let mut session = Session::new(&cat);
    session.apply_script(&script).expect("script applies");
    let issues = session.module_issues();
    assert!(
        issues.iter().any(|i| i.rule == "module-compat"),
        "issues: {issues:?}"
    );
}

#[test]
fn catalog_missing_required_field_is_a_typed_error() {
    // Adversarial: a CPU record without tdp_w must not load, and the
    // error must name the part and the field.
    let dir = std::env::temp_dir().join("qudit-test-missing-field");
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(
        dir.join("bad.toml"),
        "[[parts]]\nid = \"cpu-broken\"\nname = \"Broken\"\nmaker = \"Test\"\n\
         category = \"cpu\"\nprice_cents = 1\nsource = \"test\"\n\n\
         [parts.spec]\nsocket = \"AM5\"\ncores = 4\necc_support = false\n",
    )
    .expect("write fixture");
    let err = Catalog::load_dir(&dir).expect_err("broken catalog must refuse to load");
    assert_eq!(
        err,
        qudit_core::BuildError::MissingField {
            part_id: "cpu-broken".to_string(),
            field: "tdp_w"
        }
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn unknown_part_in_script_is_a_typed_error() {
    let cat = catalog();
    let mut session = Session::new(&cat);
    let err = session
        .select("cpu-does-not-exist")
        .expect_err("unknown id refused");
    assert_eq!(
        err,
        qudit_core::BuildError::UnknownPart {
            id: "cpu-does-not-exist".to_string()
        }
    );
}

#[test]
fn repairability_facts_carry_verification_state() {
    let cat = catalog();
    let fw = cat
        .laptop("laptop-fw-desktop")
        .expect("framework desktop present");
    // The Desktop's soldered RAM is a cited fact; every seeded laptop
    // fact in this tranche is cited, so verified() holds throughout.
    assert_eq!(fw.ram.value, qudit_core::model::ServiceKind::Soldered);
    assert!(fw.ram.verified());
    let air = cat
        .laptop("laptop-macbook-air-15")
        .expect("macbook present");
    assert_eq!(air.storage.value, qudit_core::model::ServiceKind::Soldered);
}
