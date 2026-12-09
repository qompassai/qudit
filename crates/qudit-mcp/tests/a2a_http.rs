//! A2A face over real HTTP: the in-process server is bound to an
//! ephemeral loopback port and driven with a raw TCP client —
//! card fetch, one full task round-trip (message/send → poll
//! tasks/get → artifacts), a cancel on a terminal task (state
//! must be returned unchanged), and the unknown-task error.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

fn catalog_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog")
}

fn http(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nhost: {addr}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut raw = String::new();
    stream.read_to_string(&mut raw).expect("read");
    let status: u16 = raw
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("status line");
    let body_start = raw.find("\r\n\r\n").expect("header/body split") + 4;
    let parsed: Value = if raw.len() > body_start && raw[body_start..].starts_with('{') {
        serde_json::from_str(&raw[body_start..]).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    (status, parsed)
}

fn rpc(addr: SocketAddr, id: i64, method: &str, params: &Value) -> Value {
    let frame = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    let (status, body) = http(addr, "POST", "/a2a", Some(&frame.to_string()));
    assert_eq!(status, 200, "rpc {method} http status");
    body
}

#[tokio::test(flavor = "multi_thread")]
async fn card_fetch_and_task_round_trip() {
    let service = qudit_mcp::QuditService::load(&catalog_dir()).expect("catalog loads");
    let (addr, _server) = qudit_mcp::a2a::serve("127.0.0.1:0".parse().unwrap(), service)
        .await
        .expect("a2a binds");

    // Card fetch: the served card names the bound port and the
    // JSONRPC binding.
    let (status, card) = http(addr, "GET", "/.well-known/agent-card.json", None);
    assert_eq!(status, 200);
    assert_eq!(card["name"], json!("Qudit"));
    assert_eq!(
        card["supportedInterfaces"][0]["protocolBinding"],
        json!("JSONRPC")
    );
    assert_eq!(
        card["supportedInterfaces"][0]["url"],
        json!(format!("http://{addr}/a2a"))
    );

    // Task round-trip: send a build script, poll to completion,
    // check both artifacts.
    let script = std::fs::read_to_string(catalog_dir().join("../examples/ai-workstation.toml"))
        .expect("example readable");
    let sent = rpc(
        addr,
        1,
        "message/send",
        &json!({"message": {
            "messageId": "m-1", "role": "ROLE_USER",
            "parts": [{"text": script}],
        }}),
    );
    let task = sent
        .get("result")
        .unwrap_or_else(|| panic!("message/send failed: {sent}"));
    let task_id = task["id"].as_str().expect("task id").to_string();

    let deadline = Instant::now() + Duration::from_secs(30);
    let completed = loop {
        let got = rpc(addr, 2, "tasks/get", &json!({"id": task_id}));
        let task = got.get("result").expect("tasks/get result");
        match task["status"]["state"].as_str() {
            Some("TASK_STATE_COMPLETED") => break task.clone(),
            Some("TASK_STATE_FAILED") => panic!("task failed: {task}"),
            _ => {
                assert!(Instant::now() < deadline, "task did not complete in time");
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    };
    let artifacts = completed["artifacts"].as_array().expect("artifacts");
    assert_eq!(artifacts.len(), 2);
    assert_eq!(artifacts[0]["name"], json!("quote.txt"));
    let text = artifacts[0]["parts"][0]["text"]
        .as_str()
        .expect("text part");
    assert!(text.contains("Verdict: COMPATIBLE"), "sheet: {text}");
    assert_eq!(artifacts[1]["name"], json!("quote.json"));
    assert_eq!(artifacts[1]["parts"][0]["data"]["compatible"], json!(true));

    // Cancel on a terminal task returns it unchanged.
    let canceled = rpc(addr, 3, "tasks/cancel", &json!({"id": task_id}));
    assert_eq!(
        canceled["result"]["status"]["state"],
        json!("TASK_STATE_COMPLETED")
    );

    // Unknown task: the A2A TaskNotFound error.
    let missing = rpc(addr, 4, "tasks/get", &json!({"id": "task-424242"}));
    assert_eq!(missing["error"]["code"], json!(-32001));
}
