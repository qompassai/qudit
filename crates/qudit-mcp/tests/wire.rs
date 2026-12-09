//! Wire-level conformance tests: the built `qudit-mcp` binary is
//! driven over stdio with raw JSON-RPC frames, exactly as a
//! foreign client sees it. Split roughly half validation / half
//! adversarial:
//!
//! Validation — modern discover-first contact, the tool census
//! against `qudit_mcp::TOOL_NAMES`, a read-tool round-trip
//! (`catalog_get_part`), and a build-sheet round-trip (`build_quote`)
//! verified against qudit-core recomputed independently here.
//! Adversarial — a legacy-era `initialize` refused with -32022,
//! an unknown part id and a malformed build script refused as
//! typed errors (never panics), an unknown tool refused, and a
//! malformed frame dropped while the server keeps serving.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(60);

fn modern_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "qudit-wire-test", "version": "1.0.0"},
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

fn workspace_path(rel: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

struct Wire {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    next_id: i64,
}

impl Wire {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qudit-mcp"))
            .arg("serve")
            .arg("--catalog")
            .arg(workspace_path("../../catalog"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn qudit-mcp");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = child.stdout.take().expect("stdout");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            child,
            stdin,
            lines: rx,
            next_id: 0,
        }
    }

    fn send_raw(&mut self, frame: &str) {
        writeln!(self.stdin, "{frame}").expect("write frame");
        self.stdin.flush().expect("flush");
    }

    fn rpc(&mut self, method: &str, params: &Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.send_raw(&frame.to_string());
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| panic!("timed out waiting for response to {method}"));
            let value: Value = serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("non-JSON frame from server: {line} ({e})"));
            if value.get("id").and_then(Value::as_i64) == Some(id) {
                return value;
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: &Value) -> Value {
        self.rpc(
            "tools/call",
            &json!({"_meta": modern_meta(), "name": tool, "arguments": arguments}),
        )
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn structured(result: &Value) -> Value {
    if let Some(sc) = result.get("structuredContent") {
        return sc.clone();
    }
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .expect("tool result carries text content");
    serde_json::from_str(text).expect("text content is JSON")
}

#[test]
fn discover_advertises_modern_era_only() {
    let mut wire = Wire::spawn();
    let resp = wire.rpc("server/discover", &json!({"_meta": modern_meta()}));
    let result = resp
        .get("result")
        .unwrap_or_else(|| panic!("discover failed: {resp}"));
    assert_eq!(
        result.get("supportedVersions"),
        Some(&json!(["2026-07-28"])),
        "server must advertise exactly the modern era: {result}"
    );
}

#[test]
fn tools_list_matches_the_census_and_the_card() {
    let mut wire = Wire::spawn();
    let resp = wire.rpc("tools/list", &json!({"_meta": modern_meta()}));
    let tools = resp
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("tools/list failed: {resp}"));
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, qudit_mcp::TOOL_NAMES);
    for tool in tools {
        assert!(
            tool.get("inputSchema").is_some(),
            "tool {} lacks an input schema",
            tool["name"]
        );
        let annotations = tool
            .get("annotations")
            .unwrap_or_else(|| panic!("tool {} lacks annotations", tool["name"]));
        assert_eq!(
            annotations["readOnlyHint"],
            json!(true),
            "tool {}",
            tool["name"]
        );
        assert_eq!(
            annotations["destructiveHint"],
            json!(false),
            "tool {}",
            tool["name"]
        );
    }
}

#[test]
fn catalog_get_part_round_trip() {
    let mut wire = Wire::spawn();
    let resp = wire.call("catalog_get_part", &json!({"id": "cpu-7950x"}));
    let result = resp
        .get("result")
        .unwrap_or_else(|| panic!("catalog_get_part failed: {resp}"));
    let part = structured(result);
    assert_eq!(part["id"], json!("cpu-7950x"));
    assert_eq!(part["category"], json!("cpu"));
    assert_eq!(part["spec"]["socket"], json!("AM5"));
}

#[test]
fn build_quote_round_trip_matches_core() {
    let script = std::fs::read_to_string(workspace_path("../../examples/ai-workstation.toml"))
        .expect("example readable");
    let mut wire = Wire::spawn();
    let resp = wire.call("build_quote", &json!({"script_toml": script}));
    let result = resp
        .get("result")
        .unwrap_or_else(|| panic!("build_quote failed: {resp}"));
    let quote = structured(result);
    assert_eq!(quote["compatible"], json!(true));
    assert_eq!(quote["lanes_used"], json!(36));
    assert_eq!(quote["lane_budget"], json!(40));

    // Independent verification: recompute with qudit-core directly.
    let catalog =
        qudit_core::Catalog::load_dir(std::path::Path::new(&workspace_path("../../catalog")))
            .expect("catalog loads");
    let parsed = qudit_core::session::BuildScript::from_toml(
        &std::fs::read_to_string(workspace_path("../../examples/ai-workstation.toml")).unwrap(),
    )
    .expect("script parses");
    let mut session = qudit_core::Session::new(&catalog);
    session.apply_script(&parsed).expect("script applies");
    assert_eq!(
        quote["quote_text"],
        json!(session.quote_text()),
        "the MCP build sheet must be byte-identical to the core rendering"
    );
    assert_eq!(quote["total_cents"], json!(session.grand_total_cents()));
}

#[test]
fn build_validate_reports_the_lane_refusal() {
    let script = std::fs::read_to_string(workspace_path("../../examples/oversubscribed.toml"))
        .expect("example readable");
    let mut wire = Wire::spawn();
    let resp = wire.call("build_validate", &json!({"script_toml": script}));
    let result = resp
        .get("result")
        .unwrap_or_else(|| panic!("build_validate failed: {resp}"));
    let verdict = structured(result);
    assert_eq!(verdict["refused"], json!(true));
    assert_eq!(verdict["compatible"], json!(false));
    let rules: Vec<&str> = verdict["issues"]
        .as_array()
        .expect("issues")
        .iter()
        .filter_map(|i| i["rule"].as_str())
        .collect();
    assert!(rules.contains(&"pcie-lane-budget"), "rules: {rules:?}");
}

#[test]
fn legacy_initialize_is_refused_with_unsupported_protocol_version() {
    let mut wire = Wire::spawn();
    let resp = wire.rpc(
        "initialize",
        &json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "legacy-client", "version": "1.0"}
        }),
    );
    let error = resp
        .get("error")
        .unwrap_or_else(|| panic!("legacy initialize must not succeed: {resp}"));
    assert_eq!(
        error.get("code").and_then(Value::as_i64),
        Some(-32022),
        "expected UNSUPPORTED_PROTOCOL_VERSION (-32022): {error}"
    );
}

#[test]
fn invalid_arguments_are_typed_errors_not_panics() {
    let mut wire = Wire::spawn();
    let resp = wire.call("catalog_get_part", &json!({"id": "cpu-9000x"}));
    assert!(
        resp.get("error").is_some() || resp.pointer("/result/isError") == Some(&json!(true)),
        "unknown part id must be refused: {resp}"
    );
    let resp = wire.call(
        "build_quote",
        &json!({"script_toml": "parts = [\"nope-1\"]"}),
    );
    assert!(
        resp.get("error").is_some() || resp.pointer("/result/isError") == Some(&json!(true)),
        "unknown part in a script must be refused: {resp}"
    );
    // The server is still alive and correct afterwards.
    let resp = wire.rpc("server/discover", &json!({"_meta": modern_meta()}));
    assert!(resp.get("result").is_some());
}

#[test]
fn unknown_tool_is_refused() {
    let mut wire = Wire::spawn();
    let resp = wire.call("drop_all_tables", &json!({}));
    assert!(
        resp.get("error").is_some() || resp.pointer("/result/isError") == Some(&json!(true)),
        "unknown tool must be refused: {resp}"
    );
}

#[test]
fn malformed_frame_is_dropped_and_server_survives() {
    let mut wire = Wire::spawn();
    wire.send_raw("{this is not json");
    let stray = wire.lines.recv_timeout(Duration::from_secs(2));
    assert!(
        stray.is_err(),
        "malformed frame must not produce a response: {stray:?}"
    );
    let resp = wire.rpc("server/discover", &json!({"_meta": modern_meta()}));
    assert!(
        resp.get("result").is_some(),
        "server survives bad frames: {resp}"
    );
}
