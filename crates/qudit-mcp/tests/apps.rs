//! MCP Apps protocol proof (SEP-1865), the gunsmith pilot's
//! acceptance shape applied to qudit-mcp: a scripted stdio client
//! drives the real binary in two sessions that differ ONLY in
//! whether the client declares the `io.modelcontextprotocol/ui`
//! extension.
//!
//! - Negotiated session: `server/discover` advertises the
//!   extension back; tools and resources capabilities are both
//!   present; `resources/list` returns exactly the one build-sheet
//!   surface with the Apps MIME type and the empty CSP `_meta`;
//!   `resources/read` returns the page rendered from the live
//!   catalog; `tools/list` shows `build_quote`'s definition
//!   carrying the `_meta.ui.resourceUri` link.
//! - Unnegotiated session: `build_quote`'s result is
//!   byte-identical to the negotiated session's (structural
//!   degradation — the handler never branches on negotiation).
//! - Adversarial: an unknown-URI read is a typed `-32602` refusal
//!   naming the URI; a URI-less read is refused `-32602`.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(60);
const SHEET_URI: &str = "ui://qudit/build-sheet";
const APPS_MIME: &str = "text/html;profile=mcp-app";

fn meta(negotiate_apps: bool) -> Value {
    let mut capabilities = json!({});
    if negotiate_apps {
        capabilities["extensions"] = json!({
            "io.modelcontextprotocol/ui": {"mimeTypes": [APPS_MIME]}
        });
    }
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "qudit-apps-test", "version": "1.0.0"},
        "io.modelcontextprotocol/clientCapabilities": capabilities
    })
}

fn catalog_arg() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../catalog")
        .to_string_lossy()
        .into_owned()
}

struct Wire {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    next_id: i64,
    meta: Value,
}

impl Wire {
    fn spawn(negotiate_apps: bool) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qudit-mcp"))
            .arg("serve")
            .arg("--catalog")
            .arg(catalog_arg())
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
            meta: meta(negotiate_apps),
        }
    }

    fn rpc(&mut self, method: &str, params: &Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        let mut params = params.clone();
        params
            .as_object_mut()
            .expect("params object")
            .insert("_meta".to_string(), self.meta.clone());
        let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.stdin, "{frame}").expect("write frame");
        self.stdin.flush().expect("flush");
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
        self.rpc("tools/call", &json!({"name": tool, "arguments": arguments}))
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn example_script() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/ai-workstation.toml");
    std::fs::read_to_string(path).expect("example readable")
}

#[test]
fn apps_session_negotiates_fetches_and_falls_back() {
    let mut a = Wire::spawn(true);

    // Discover advertises the extension back, with both the tools
    // and resources capabilities present.
    let resp = a.rpc("server/discover", &json!({}));
    let capabilities = resp
        .pointer("/result/capabilities")
        .unwrap_or_else(|| panic!("discover failed: {resp}"));
    assert_eq!(
        capabilities["extensions"]["io.modelcontextprotocol/ui"]["mimeTypes"],
        json!([APPS_MIME]),
        "discover must advertise the ui extension: {capabilities}"
    );
    assert!(
        capabilities.get("tools").is_some(),
        "tools capability: {capabilities}"
    );
    assert!(
        capabilities.get("resources").is_some(),
        "resources capability: {capabilities}"
    );

    // Exactly one surface, with the Apps shape and empty CSP.
    let resp = a.rpc("resources/list", &json!({}));
    let resources = resp
        .pointer("/result/resources")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("resources/list failed: {resp}"));
    assert_eq!(resources.len(), 1, "exactly one surface: {resources:?}");
    let sheet = &resources[0];
    assert_eq!(sheet["uri"], json!(SHEET_URI));
    assert_eq!(sheet["mimeType"], json!(APPS_MIME));
    let csp = &sheet["_meta"]["ui"]["csp"];
    for key in [
        "connectDomains",
        "resourceDomains",
        "frameDomains",
        "baseUriDomains",
    ] {
        assert_eq!(csp[key], json!([]), "CSP {key} must be empty: {sheet}");
    }
    assert_eq!(sheet["_meta"]["ui"]["permissions"], json!({}));

    // The read renders the live catalog: the seed workstation's
    // CPU and verdict are visibly in the payload.
    let resp = a.rpc("resources/read", &json!({"uri": SHEET_URI}));
    let contents = resp
        .pointer("/result/contents")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("resources/read failed: {resp}"));
    assert_eq!(contents.len(), 1);
    assert_eq!(contents[0]["mimeType"], json!(APPS_MIME));
    assert_eq!(
        contents[0]["_meta"]["ui"]["csp"]["connectDomains"],
        json!([]),
        "content item carries the same CSP _meta: {}",
        contents[0]
    );
    let page = contents[0]["text"].as_str().expect("page text");
    assert!(
        page.contains("cpu-7950x"),
        "page renders the live build's parts"
    );
    assert!(
        page.contains("id=\"qudit-data\""),
        "page carries the embedded payload"
    );

    // The backing tool's DEFINITION carries the link.
    let resp = a.rpc("tools/list", &json!({}));
    let tools = resp
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("tools/list failed: {resp}"));
    let quote_tool = tools
        .iter()
        .find(|t| t["name"] == json!("build_quote"))
        .expect("build_quote listed");
    assert_eq!(
        quote_tool["_meta"]["ui"]["resourceUri"],
        json!(SHEET_URI),
        "build_quote definition must link the surface: {quote_tool}"
    );

    // Degradation: the unnegotiated session's build_quote result
    // is byte-identical to the negotiated session's.
    let script = example_script();
    let resp_a = a.call("build_quote", &json!({"script_toml": script}));
    let result_a = resp_a
        .get("result")
        .unwrap_or_else(|| panic!("negotiated build_quote failed: {resp_a}"));

    let mut b = Wire::spawn(false);
    let resp_b = b.call("build_quote", &json!({"script_toml": example_script()}));
    let result_b = resp_b
        .get("result")
        .unwrap_or_else(|| panic!("unnegotiated build_quote failed: {resp_b}"));

    assert_eq!(
        serde_json::to_string(result_a).expect("result serializes"),
        serde_json::to_string(result_b).expect("result serializes"),
        "build_quote result must be byte-identical with/without the extension"
    );
}

#[test]
fn unknown_resource_read_is_a_typed_refusal() {
    let mut wire = Wire::spawn(true);
    let resp = wire.rpc("resources/read", &json!({"uri": "ui://qudit/nope"}));
    let error = resp
        .get("error")
        .unwrap_or_else(|| panic!("unknown URI must be refused: {resp}"));
    assert_eq!(
        error.get("code").and_then(Value::as_i64),
        Some(-32602),
        "expected invalid params (-32602): {error}"
    );
    assert!(
        error["message"]
            .as_str()
            .unwrap_or_default()
            .contains("ui://qudit/nope"),
        "the refusal names the URI: {error}"
    );
}

#[test]
fn read_without_uri_is_refused() {
    let mut wire = Wire::spawn(true);
    // No _meta injection here: the raw frame carries no uri at all.
    wire.next_id += 1;
    let id = wire.next_id;
    let frame = json!({"jsonrpc": "2.0", "id": id, "method": "resources/read", "params": {}});
    writeln!(wire.stdin, "{frame}").expect("write frame");
    wire.stdin.flush().expect("flush");
    let line = wire.lines.recv_timeout(TIMEOUT).expect("a refusal arrives");
    let resp: Value = serde_json::from_str(&line).expect("JSON refusal");
    let error = resp
        .get("error")
        .unwrap_or_else(|| panic!("URI-less read must be refused: {resp}"));
    assert_eq!(
        error.get("code").and_then(Value::as_i64),
        Some(-32602),
        "expected invalid params (-32602): {error}"
    );
}
