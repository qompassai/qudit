//! Manifest agreement gate (the fleet pattern, after Meister's):
//! the repo-root agent card and `server.json` are a provisioning
//! pair and must agree exactly, and the card must be truthful
//! about the live tool surface.
//!
//! Asserts:
//! - card `name` == server.json `title`
//! - card `version` == server.json `version` == this crate's version
//! - extension `params.registryName` == server.json `name`
//! - the card declares exactly one interface, with the fleet MCP
//!   binding URI, and its `url` == the extension's
//!   `invocation.command`
//! - `capabilities.stateTransitionHistory` is absent (removed in
//!   A2A v1.0; its presence fails schema validation)
//! - card skill ids == `qudit_mcp::CARD_SKILL_IDS`
//! - the extension's A2A params describe the face this binary
//!   actually serves (JSONRPC binding, the card path, one skill)
//! - structural minimums the official schema does not enforce:
//!   all 8 required top-level fields present, required arrays
//!   non-empty, every skill fully populated.

use std::path::PathBuf;

use serde_json::Value;

fn repo_file(rel: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
}

#[test]
fn card_and_server_json_agree() {
    let card = repo_file("../../.well-known/agent-card.json");
    let server = repo_file("../../server.json");

    assert_eq!(card["name"], server["title"]);
    assert_eq!(card["version"], server["version"]);
    assert_eq!(
        card["version"],
        Value::String(env!("CARGO_PKG_VERSION").to_string()),
        "card version must be the crate's version of record"
    );

    let extensions = card["capabilities"]["extensions"]
        .as_array()
        .expect("extensions array");
    assert_eq!(extensions.len(), 1);
    let ext = &extensions[0];
    assert_eq!(
        ext["uri"],
        Value::String("https://qompass.ai/extensions/mcp-interface/v1".to_string())
    );
    let params = &ext["params"];
    assert_eq!(params["registryName"], server["name"]);
    assert_eq!(params["implementation"], Value::String("rmcp".to_string()));
    assert_eq!(
        params["invocation"]["protocolEra"],
        Value::String("2026-07-28".to_string())
    );

    let interfaces = card["supportedInterfaces"]
        .as_array()
        .expect("supportedInterfaces array");
    assert_eq!(interfaces.len(), 1, "exactly one declared interface");
    assert_eq!(
        interfaces[0]["protocolBinding"],
        Value::String("https://qompass.ai/extensions/mcp-interface/v1".to_string())
    );
    assert_eq!(interfaces[0]["url"], params["invocation"]["command"]);

    // The A2A face the card advertises in its extension params is
    // the one a2a.rs serves: JSONRPC binding, the well-known card
    // path, one skill.
    let a2a = &params["a2a"];
    assert_eq!(a2a["protocolBinding"], Value::String("JSONRPC".to_string()));
    assert_eq!(
        a2a["cardPath"],
        Value::String("/.well-known/agent-card.json".to_string())
    );
    assert_eq!(a2a["skills"], Value::from(1));
    let served_card = qudit_mcp::a2a::agent_card(qudit_mcp::a2a::DEFAULT_A2A_PORT);
    assert_eq!(served_card["skills"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        served_card["supportedInterfaces"][0]["protocolBinding"],
        a2a["protocolBinding"]
    );

    assert!(
        card["capabilities"].get("stateTransitionHistory").is_none(),
        "stateTransitionHistory was removed in A2A v1.0 and must be absent"
    );

    let mut skill_ids: Vec<&str> = card["skills"]
        .as_array()
        .expect("skills array")
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    skill_ids.sort_unstable();
    assert_eq!(skill_ids, qudit_mcp::CARD_SKILL_IDS);
}

#[test]
fn card_is_structurally_complete() {
    let card = repo_file("../../.well-known/agent-card.json");
    for field in [
        "name",
        "description",
        "supportedInterfaces",
        "version",
        "capabilities",
        "defaultInputModes",
        "defaultOutputModes",
        "skills",
    ] {
        assert!(card.get(field).is_some(), "missing required field {field}");
    }
    assert_ne!(card["supportedInterfaces"].as_array().unwrap().len(), 0);
    assert_ne!(card["defaultInputModes"].as_array().unwrap().len(), 0);
    assert_ne!(card["defaultOutputModes"].as_array().unwrap().len(), 0);
    let skills = card["skills"].as_array().unwrap();
    assert_ne!(skills.len(), 0);
    for skill in skills {
        for field in ["id", "name", "description", "tags"] {
            assert!(
                skill.get(field).is_some(),
                "skill {} missing {field}",
                skill["id"]
            );
        }
        assert_ne!(skill["tags"].as_array().unwrap().len(), 0);
    }
    let provider = &card["provider"];
    assert!(provider["organization"].is_string());
    assert!(provider["url"].is_string());
}
