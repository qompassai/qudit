//! The A2A face: qudit as an A2A v1.0 agent over loopback HTTP.
//!
//! Shape (the phlow pattern): the same binary that serves MCP
//! over stdio serves A2A when started as `qudit-mcp a2a-serve`.
//! The face is JSONRPC binding only, loopback only, and it calls
//! the same [`QuditService`] the MCP tools call — there is no
//! second execution path.
//!
//! The one skill is build-sheet generation, and its natural A2A
//! shape is a task: `message/send` carries a build script (TOML)
//! as a text part (or a data part with a `script_toml` field);
//! the task runs the core evaluation and completes with two
//! artifacts — `quote.txt` (text part) and `quote.json` (data
//! part). `tasks/get` polls the lifecycle
//! (SUBMITTED → WORKING → COMPLETED / FAILED), `tasks/cancel`
//! cancels a task that has not reached a terminal state.
//!
//! The served agent card lives at
//! `/.well-known/agent-card.json` and is generated from the same
//! constants the tests assert against; the repo-root card is the
//! MCP-profile manifest of record and describes this face in its
//! extension params (fleet convention).

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::QuditService;

/// Default loopback port for `a2a-serve` (flag `--a2a-port` or
/// the `QUDIT_A2A_PORT` env var overrides).
pub const DEFAULT_A2A_PORT: u16 = 8739;

/// Most tasks the in-memory store retains; past the bound the
/// oldest terminal task is evicted on insert.
pub const MAX_TASKS: usize = 256;

const STATE_SUBMITTED: &str = "TASK_STATE_SUBMITTED";
const STATE_WORKING: &str = "TASK_STATE_WORKING";
const STATE_COMPLETED: &str = "TASK_STATE_COMPLETED";
const STATE_FAILED: &str = "TASK_STATE_FAILED";
const STATE_CANCELED: &str = "TASK_STATE_CANCELED";

fn is_terminal(state: &str) -> bool {
    matches!(state, STATE_COMPLETED | STATE_FAILED | STATE_CANCELED)
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

// ---------------------------------------------------------------------------
// Task store
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Task {
    id: String,
    context_id: String,
    state: &'static str,
    status_text: Option<String>,
    artifacts: Vec<Value>,
    history: Vec<Value>,
}

impl Task {
    fn to_json(&self) -> Value {
        let mut status = json!({
            "state": self.state,
            "timestamp": now_rfc3339(),
        });
        if let Some(text) = &self.status_text {
            status["message"] = json!({
                "messageId": format!("{}-status", self.id),
                "role": "ROLE_AGENT",
                "parts": [{ "text": text }],
            });
        }
        json!({
            "id": self.id,
            "contextId": self.context_id,
            "status": status,
            "artifacts": self.artifacts,
            "history": self.history,
        })
    }
}

#[derive(Debug, Default)]
struct StoreInner {
    tasks: BTreeMap<String, Task>,
    order: Vec<String>,
}

/// In-memory A2A task store. Tasks are bounded ([`MAX_TASKS`]);
/// the store is process state, not a database — a restart clears
/// it, which the card's honesty about this face reflects.
#[derive(Debug, Clone, Default)]
pub struct TaskStore {
    inner: Arc<Mutex<StoreInner>>,
    next_id: Arc<AtomicU64>,
}

impl TaskStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn create(&self, context_id: String, user_message: Value) -> String {
        let n = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("task-{n}");
        let task = Task {
            id: id.clone(),
            context_id,
            state: STATE_SUBMITTED,
            status_text: None,
            artifacts: Vec::new(),
            history: vec![user_message],
        };
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if inner.tasks.len() >= MAX_TASKS {
            // Evict the oldest terminal task; if none is terminal
            // the bound yields rather than refusing live work.
            if let Some(pos) = inner
                .order
                .iter()
                .position(|id| inner.tasks.get(id).is_some_and(|t| is_terminal(t.state)))
            {
                let evicted = inner.order.remove(pos);
                inner.tasks.remove(&evicted);
            }
        }
        inner.order.push(id.clone());
        inner.tasks.insert(id.clone(), task);
        id
    }

    fn set_state(&self, id: &str, state: &'static str, status_text: Option<String>) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(task) = inner.tasks.get_mut(id)
            && !is_terminal(task.state)
        {
            task.state = state;
            if status_text.is_some() {
                task.status_text = status_text;
            }
        }
    }

    fn complete(&self, id: &str, artifacts: Vec<Value>) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(task) = inner.tasks.get_mut(id)
            && !is_terminal(task.state)
        {
            task.state = STATE_COMPLETED;
            task.artifacts = artifacts;
        }
    }

    fn get(&self, id: &str) -> Option<Value> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.tasks.get(id).map(Task::to_json)
    }

    fn cancel(&self, id: &str) -> Option<Value> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let task = inner.tasks.get_mut(id)?;
        if !is_terminal(task.state) {
            task.state = STATE_CANCELED;
            task.status_text = Some("canceled by the client".to_string());
        }
        Some(task.to_json())
    }
}

// ---------------------------------------------------------------------------
// JSONRPC dispatch
// ---------------------------------------------------------------------------

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

fn rpc_result(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Extract the build script from an A2A message: a text part is
/// the script verbatim; a data part may carry it as `script_toml`.
fn extract_script(message: &Value) -> Result<String, String> {
    let parts = message
        .get("parts")
        .and_then(Value::as_array)
        .ok_or("message.parts must be an array")?;
    for part in parts {
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            return Ok(text.to_string());
        }
        if let Some(data) = part.get("data")
            && let Some(text) = data
                .get("script_toml")
                .or_else(|| data.get("scriptToml"))
                .and_then(Value::as_str)
        {
            return Ok(text.to_string());
        }
    }
    Err(
        "no build script found: send a text part with the build script (TOML) \
         or a data part with a script_toml field"
            .to_string(),
    )
}

fn send_message(
    store: &TaskStore,
    service: &QuditService,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let message = params
        .get("message")
        .ok_or((-32602, "params.message is required".to_string()))?;
    let script = extract_script(message).map_err(|e| (-32602, e))?;
    if script.len() > crate::MAX_SCRIPT_BYTES {
        return Err((
            -32602,
            format!(
                "script exceeds the {}-byte bound (got {})",
                crate::MAX_SCRIPT_BYTES,
                script.len()
            ),
        ));
    }
    let context_id = message
        .get("contextId")
        .and_then(Value::as_str)
        .map_or_else(
            || format!("ctx-{}", store.next_id.load(Ordering::SeqCst) + 1),
            ToString::to_string,
        );
    let id = store.create(context_id, message.clone());
    let store_worker = store.clone();
    let service_worker = service.clone();
    let task_id = id.clone();
    std::thread::spawn(move || {
        store_worker.set_state(&task_id, STATE_WORKING, None);
        match service_worker.evaluate(&script) {
            Ok(eval) => {
                let quote_json: Value =
                    serde_json::from_str(&eval.quote_json).unwrap_or_else(|_| json!({}));
                store_worker.complete(
                    &task_id,
                    vec![
                        json!({
                            "artifactId": format!("{task_id}-quote-txt"),
                            "name": "quote.txt",
                            "description": "The build sheet as plain text.",
                            "parts": [{ "text": eval.quote_text }],
                        }),
                        json!({
                            "artifactId": format!("{task_id}-quote-json"),
                            "name": "quote.json",
                            "description": "The build sheet as JSON (sorted keys).",
                            "parts": [{ "data": quote_json }],
                        }),
                    ],
                );
            }
            Err(message) => {
                store_worker.set_state(&task_id, STATE_FAILED, Some(message));
            }
        }
    });
    Ok(store
        .get(&id)
        .unwrap_or_else(|| json!({ "id": id, "status": { "state": STATE_SUBMITTED } })))
}

/// Dispatch one JSONRPC frame. Pure over the store + service, so
/// the wire tests drive it without a socket as well as over HTTP.
#[must_use]
pub fn dispatch(store: &TaskStore, service: &QuditService, frame: &Value) -> Value {
    let id = frame.get("id").cloned().unwrap_or(Value::Null);
    let method = frame.get("method").and_then(Value::as_str).unwrap_or("");
    let params = frame.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "message/send" => match send_message(store, service, &params) {
            Ok(task) => rpc_result(&id, &task),
            Err((code, message)) => rpc_error(&id, code, &message),
        },
        "tasks/get" => {
            let Some(task_id) = params.get("id").and_then(Value::as_str) else {
                return rpc_error(&id, -32602, "params.id is required");
            };
            match store.get(task_id) {
                Some(task) => rpc_result(&id, &task),
                None => rpc_error(&id, -32001, "Task not found"),
            }
        }
        "tasks/cancel" => {
            let Some(task_id) = params.get("id").and_then(Value::as_str) else {
                return rpc_error(&id, -32602, "params.id is required");
            };
            match store.cancel(task_id) {
                Some(task) => rpc_result(&id, &task),
                None => rpc_error(&id, -32001, "Task not found"),
            }
        }
        _ => rpc_error(&id, -32601, "Method not found"),
    }
}

// ---------------------------------------------------------------------------
// The served agent card
// ---------------------------------------------------------------------------

/// The A2A agent card this face serves, for the given bound port.
/// Skills state what the face actually does: one skill, the
/// build-sheet task.
#[must_use]
pub fn agent_card(port: u16) -> Value {
    json!({
        "name": "Qudit",
        "description": "Qudit's A2A face: build-sheet generation for PC/laptop build scripts as A2A tasks, computed by the same qudit-core the MCP tools and the Slint/Ratatui surfaces call. Send a build script (TOML) as a message; the completed task carries quote.txt and quote.json artifacts.",
        "version": env!("CARGO_PKG_VERSION"),
        "provider": { "organization": "Qompass AI", "url": "https://qompass.ai" },
        "documentationUrl": "https://github.com/qompassai/qudit",
        "supportedInterfaces": [{
            "url": format!("http://127.0.0.1:{port}/a2a"),
            "protocolBinding": "JSONRPC",
            "protocolVersion": "1.0",
        }],
        "capabilities": { "streaming": false, "pushNotifications": false },
        "defaultInputModes": ["application/json"],
        "defaultOutputModes": ["application/json"],
        "skills": [{
            "id": "build-sheet",
            "name": "Build-sheet generation",
            "description": "Evaluate a build script (TOML) against the compatibility engine and generate its build sheet (quote text + JSON) as task artifacts.",
            "tags": ["a2a", "build-sheet", "pc-builder"],
            "examples": ["parts = [\"cpu-7950x\", \"board-proart-x670e\"]"],
        }],
    })
}

// ---------------------------------------------------------------------------
// HTTP server (loopback only)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct AppState {
    store: TaskStore,
    service: QuditService,
    port: u16,
}

/// Bind and serve the A2A face on loopback. Returns the bound
/// address and the server task; dropping the handle does not stop
/// the server (the binary awaits it).
///
/// # Errors
///
/// Returns a message when the bind fails.
pub async fn serve(
    addr: SocketAddr,
    service: QuditService,
) -> Result<(SocketAddr, tokio::task::JoinHandle<Result<(), String>>), String> {
    if !addr.ip().is_loopback() {
        return Err(format!("refusing non-loopback A2A bind: {addr}"));
    }
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("A2A bind {addr} failed: {e}"))?;
    let bound = listener.local_addr().map_err(|e| e.to_string())?;
    let state = AppState {
        store: TaskStore::new(),
        service,
        port: bound.port(),
    };
    let app = axum::Router::new()
        .route("/a2a", axum::routing::post(handle_rpc))
        .route(
            "/.well-known/agent-card.json",
            axum::routing::get(handle_card),
        )
        .route("/healthz", axum::routing::get(|| async { "ok" }))
        .with_state(state);
    let handle = tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .map_err(|e| format!("A2A server failed: {e}"))
    });
    Ok((bound, handle))
}

async fn handle_rpc(
    axum::extract::State(state): axum::extract::State<AppState>,
    axum::Json(frame): axum::Json<Value>,
) -> axum::Json<Value> {
    axum::Json(dispatch(&state.store, &state.service, &frame))
}

async fn handle_card(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> axum::Json<Value> {
    axum::Json(agent_card(state.port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn service() -> QuditService {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
        QuditService::load(&dir).expect("seed catalog loads")
    }

    fn send_frame(script: &str) -> Value {
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "message/send",
            "params": { "message": {
                "messageId": "m-1", "role": "ROLE_USER",
                "parts": [{ "text": script }],
            }},
        })
    }

    #[test]
    fn task_lifecycle_completes_with_artifacts() {
        let store = TaskStore::new();
        let svc = service();
        let resp = dispatch(&store, &svc, &send_frame("parts = [\"cpu-7950x\"]"));
        let task = resp.get("result").expect("send returns a task");
        let id = task["id"].as_str().expect("task id").to_string();
        // The worker thread is fast but asynchronous; poll briefly.
        let mut state = String::new();
        for _ in 0..200 {
            let got = dispatch(
                &store,
                &svc,
                &json!({"jsonrpc": "2.0", "id": 2, "method": "tasks/get", "params": {"id": id}}),
            );
            state = got["result"]["status"]["state"]
                .as_str()
                .unwrap_or("")
                .to_string();
            if state == STATE_COMPLETED {
                let artifacts = got["result"]["artifacts"].as_array().expect("artifacts");
                assert_eq!(artifacts.len(), 2);
                let text = artifacts[0]["parts"][0]["text"]
                    .as_str()
                    .expect("quote text part");
                assert!(text.contains("qudit build quote"));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("task never completed (last state {state})");
    }

    #[test]
    fn bad_script_fails_the_task_with_the_reason() {
        let store = TaskStore::new();
        let svc = service();
        let resp = dispatch(&store, &svc, &send_frame("parts = [\"nope-9000\"]"));
        let id = resp["result"]["id"].as_str().expect("task id").to_string();
        for _ in 0..200 {
            let got = dispatch(
                &store,
                &svc,
                &json!({"jsonrpc": "2.0", "id": 2, "method": "tasks/get", "params": {"id": id}}),
            );
            if got["result"]["status"]["state"] == STATE_FAILED {
                let text = got["result"]["status"]["message"]["parts"][0]["text"]
                    .as_str()
                    .expect("failure reason");
                assert!(text.contains("nope-9000"), "reason: {text}");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("task never failed");
    }

    #[test]
    fn unknown_task_and_method_are_typed_errors() {
        let store = TaskStore::new();
        let svc = service();
        let resp = dispatch(
            &store,
            &svc,
            &json!({"jsonrpc": "2.0", "id": 3, "method": "tasks/get", "params": {"id": "task-999"}}),
        );
        assert_eq!(resp["error"]["code"], json!(-32001));
        let resp = dispatch(
            &store,
            &svc,
            &json!({"jsonrpc": "2.0", "id": 4, "method": "tasks/list", "params": {}}),
        );
        assert_eq!(resp["error"]["code"], json!(-32601));
    }

    #[test]
    fn card_declares_the_jsonrpc_interface_and_one_skill() {
        let card = agent_card(8739);
        assert_eq!(card["name"], json!("Qudit"));
        assert_eq!(
            card["supportedInterfaces"][0]["protocolBinding"],
            json!("JSONRPC")
        );
        assert_eq!(
            card["supportedInterfaces"][0]["url"],
            json!("http://127.0.0.1:8739/a2a")
        );
        assert_eq!(card["skills"].as_array().map(Vec::len), Some(1));
        assert!(card.get("stateTransitionHistory").is_none());
    }
}
