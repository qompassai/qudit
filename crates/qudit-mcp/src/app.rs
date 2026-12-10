//! The MCP Apps surface (SEP-1865, `io.modelcontextprotocol/ui`):
//! ONE read-only `ui://` resource — the build sheet + quote view —
//! rendered at read time from the live catalog, following the
//! gunsmith pilot pattern of record (estate skill `local-mcp-apps`).
//!
//! The surface is additive: it sits beside the tools, and the
//! backing tool (`build_quote`) answers in plain text exactly as
//! before whether or not a client negotiated the extension — its
//! handler never inspects client capabilities, so the degradation
//! is structural, not a fallback path.
//!
//! Render bound: a resource read evaluates ONE configured build
//! (the workspace's `examples/ai-workstation.toml`, embedded at
//! build time as the configuration, evaluated fresh against the
//! live catalog at read time) plus the catalog listings. It spawns
//! no sessions, touches no network, and writes nothing.

use rmcp::model::{MetaObject, Resource};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Evaluation, QuditService, TOOL_NAMES};

/// The Apps extension id (SEP-1865 / SEP-1724).
pub const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

/// The one surface this server serves.
pub const BUILD_SHEET_URI: &str = "ui://qudit/build-sheet";

/// The Apps MIME type, advertised and served.
pub const APP_MIME_TYPE: &str = "text/html;profile=mcp-app";

/// The configured build the sheet renders: the workspace example
/// of record, embedded as configuration. Its verdicts, part list,
/// and totals are computed from the live catalog at read time.
const EXAMPLE_BUILD_NAME: &str = "ai-workstation (examples/ai-workstation.toml)";
const EXAMPLE_BUILD_SCRIPT: &str = include_str!("../../../examples/ai-workstation.toml");

/// The extension settings advertised in `server/discover`:
/// exactly the MIME types this server can serve as Apps.
#[must_use]
pub fn extension_settings() -> serde_json::Map<String, Value> {
    let mut settings = serde_json::Map::new();
    settings.insert("mimeTypes".to_string(), json!([APP_MIME_TYPE]));
    settings
}

/// The resource-level `_meta`: CSP with no external origins and
/// no host permissions requested. The page is one self-contained
/// HTML file, so the empty CSP is truthful.
#[must_use]
pub fn resource_ui_meta() -> MetaObject {
    let mut ui = serde_json::Map::new();
    ui.insert(
        "csp".to_string(),
        json!({
            "connectDomains": [],
            "resourceDomains": [],
            "frameDomains": [],
            "baseUriDomains": [],
        }),
    );
    ui.insert("permissions".to_string(), json!({}));
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), Value::Object(ui));
    meta
}

/// The tool-level `_meta`: the link from the backing tool's
/// definition (`build_quote` in `tools/list`) to the surface.
#[must_use]
pub fn tool_ui_meta() -> MetaObject {
    let mut ui = serde_json::Map::new();
    ui.insert("resourceUri".to_string(), json!(BUILD_SHEET_URI));
    let mut meta = MetaObject::new();
    meta.insert("ui".to_string(), Value::Object(ui));
    meta
}

/// The one resource, as listed by `resources/list`.
#[must_use]
pub fn build_sheet_resource() -> Resource {
    Resource::new(BUILD_SHEET_URI, "build-sheet")
        .with_title("Qudit build sheet + quote")
        .with_description(
            "A configured build's part list with validation verdicts and quote \
             totals, rendered at read time from the live catalog. The same data \
             is available as ordinary text from the build_quote, build_validate, \
             catalog_list_parts, catalog_list_laptops, and qudit_status tools.",
        )
        .with_mime_type(APP_MIME_TYPE)
        .with_meta(resource_ui_meta())
}

// ---------------------------------------------------------------------------
// The payload: the same values the five backing tools serve
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct StatusPayload {
    app: String,
    server_name: String,
    server_version: String,
    protocol_versions: Vec<String>,
    tools: Vec<String>,
    catalog: crate::CatalogSummary,
}

#[derive(Debug, Serialize)]
struct SheetPayload {
    status: StatusPayload,
    build_name: String,
    build_script: String,
    quote: Evaluation,
    quote_items: Value,
    parts: Vec<crate::PartSummary>,
    laptops: Vec<crate::LaptopDetail>,
}

fn build_payload(service: &QuditService) -> Result<SheetPayload, String> {
    let quote = service.evaluate(EXAMPLE_BUILD_SCRIPT)?;
    let quote_items = serde_json::from_str::<Value>(&quote.quote_json)
        .map_err(|e| format!("core quote_json did not parse: {e}"))?;
    Ok(SheetPayload {
        status: StatusPayload {
            app: "qudit".to_string(),
            server_name: "qudit-mcp".to_string(),
            server_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_versions: vec![crate::PROTOCOL_VERSION.as_str().to_string()],
            tools: TOOL_NAMES.iter().map(ToString::to_string).collect(),
            catalog: service.catalog_summary(),
        },
        build_name: EXAMPLE_BUILD_NAME.to_string(),
        build_script: EXAMPLE_BUILD_SCRIPT.to_string(),
        quote,
        quote_items,
        parts: service.list_parts(None)?,
        laptops: service.list_laptops(),
    })
}

/// Embed the payload in the page. Every `<` is escaped to
/// `\u003c`, so no payload string (a part name, an issue message)
/// can close the embedded JSON block early.
fn embed_payload(payload: &SheetPayload) -> Result<String, String> {
    let raw = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    Ok(raw.replace('<', "\\u003c"))
}

/// Render the build-sheet page from a fresh snapshot of the
/// service's live state.
///
/// # Errors
///
/// Returns a message when the example build no longer evaluates
/// against the live catalog or the payload cannot be serialized —
/// a render failure is an error, never a partial page.
pub fn render_build_sheet(service: &QuditService) -> Result<String, String> {
    let payload = build_payload(service)?;
    let embedded = embed_payload(&payload)?;
    Ok(PAGE.replace("__QUDIT_DATA__", &embedded))
}

// ---------------------------------------------------------------------------
// The page: one self-contained HTML file. Inline style, inline
// script, data embedded above. The SEP-1865 bridge is enhancement
// only — the page is complete from its embedded snapshot if no
// host ever answers.
// ---------------------------------------------------------------------------

const PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Qudit build sheet + quote</title>
<style>
  body { font-family: system-ui, sans-serif; margin: 1.5rem; line-height: 1.45; }
  h1 { font-size: 1.3rem; margin-bottom: 0.25rem; }
  h2 { font-size: 1.05rem; margin-top: 1.5rem; }
  table { border-collapse: collapse; width: 100%; }
  th, td { border: 1px solid #8884; padding: 0.3rem 0.5rem; text-align: left; }
  .verdict-ok { font-weight: 700; }
  .issue-refuse { font-weight: 700; }
  .muted { opacity: 0.75; }
  pre { white-space: pre-wrap; }
</style>
</head>
<body>
<h1>Qudit build sheet + quote</h1>
<p class="muted" id="status-line"></p>
<h2 id="build-name"></h2>
<p id="verdict"></p>
<p id="totals"></p>
<table>
  <thead><tr><th>Category</th><th>Part</th><th>Maker</th><th>Price</th></tr></thead>
  <tbody id="items"></tbody>
</table>
<h2>Validation issues</h2>
<ul id="issues"></ul>
<h2>Catalog</h2>
<p id="catalog-line"></p>
<table>
  <thead><tr><th>Laptop</th><th>Maker</th><th>Price</th><th>RAM</th><th>Storage</th><th>Battery</th><th>Wi-Fi</th></tr></thead>
  <tbody id="laptops"></tbody>
</table>
<h2>Build sheet (text)</h2>
<pre id="quote-text"></pre>
<script type="application/json" id="qudit-data">__QUDIT_DATA__</script>
<script>
"use strict";
function esc(s) {
  return String(s).replace(/[&<>"']/g, function (c) {
    return {"&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"}[c];
  });
}
function money(cents) { return "$" + (cents / 100).toFixed(2); }
function render(data) {
  var q = data.quote;
  document.getElementById("status-line").textContent =
    data.status.server_name + " " + data.status.server_version +
    " · protocol " + data.status.protocol_versions.join(", ");
  document.getElementById("build-name").textContent = data.build_name;
  var verdict = document.getElementById("verdict");
  verdict.textContent = q.refused ? "Verdict: REFUSED" :
    (q.compatible ? "Verdict: COMPATIBLE" : "Verdict: ISSUES");
  verdict.className = q.compatible ? "verdict-ok" : "issue-refuse";
  document.getElementById("totals").textContent =
    "Total " + money(q.total_cents) + " · draw " + q.draw_w + " W · PCIe lanes " +
    q.lanes_used + " of " + q.lane_budget;
  var items = (data.quote_items && data.quote_items.items) || [];
  document.getElementById("items").innerHTML = items.map(function (it) {
    return "<tr><td>" + esc(it.category) + "</td><td>" + esc(it.name) +
      "</td><td>" + esc(it.maker) + "</td><td>" + esc(money(it.price_cents)) +
      "</td></tr>";
  }).join("");
  document.getElementById("issues").innerHTML = q.issues.length ?
    q.issues.map(function (i) {
      return "<li>[" + esc(i.severity) + "] " + esc(i.rule) + " — " +
        esc(i.message) + "</li>";
    }).join("") : "<li>None.</li>";
  document.getElementById("catalog-line").textContent =
    data.status.catalog.parts + " parts · " + data.status.catalog.laptops +
    " laptops · " + data.status.catalog.categories + " categories · " +
    data.parts.length + " parts listed below in the full catalog view";
  document.getElementById("laptops").innerHTML = data.laptops.map(function (l) {
    function fact(f) { return f.kind + (f.verified ? "" : " (unverified)"); }
    return "<tr><td>" + esc(l.name) + "</td><td>" + esc(l.maker) + "</td><td>" +
      esc(money(l.price_cents)) + "</td><td>" + esc(fact(l.ram)) + "</td><td>" +
      esc(fact(l.storage)) + "</td><td>" + esc(fact(l.battery)) + "</td><td>" +
      esc(fact(l.wifi)) + "</td></tr>";
  }).join("");
  document.getElementById("quote-text").textContent = q.quote_text;
}
var data = JSON.parse(document.getElementById("qudit-data").textContent);
render(data);
/* SEP-1865 bridge (enhancement only): ask the host to refresh the
   quote; on any failure the embedded snapshot stands. */
(function () {
  if (window.parent === window) { return; }
  var nextId = 1;
  var pending = {};
  window.addEventListener("message", function (event) {
    var msg = event.data;
    if (!msg || msg.jsonrpc !== "2.0") { return; }
    if (msg.id !== undefined && pending[msg.id]) {
      var done = pending[msg.id];
      delete pending[msg.id];
      done(msg);
    }
  });
  function send(method, params) {
    return new Promise(function (resolve) {
      var id = nextId++;
      pending[id] = resolve;
      window.parent.postMessage({ jsonrpc: "2.0", id: id, method: method, params: params }, "*");
    });
  }
  send("ui/initialize", {
    protocolVersion: "2026-01-26",
    appInfo: { name: "qudit-build-sheet", version: "1.0.0" },
    appCapabilities: {}
  }).then(function () {
    window.parent.postMessage(
      { jsonrpc: "2.0", method: "ui/notifications/initialized" }, "*");
    return send("tools/call", {
      name: "build_quote",
      arguments: { script_toml: data.build_script }
    });
  }).then(function (msg) {
    try {
      var text = msg.result.content[0].text;
      var fresh = JSON.parse(text);
      data.quote = fresh;
      data.quote_items = JSON.parse(fresh.quote_json);
      render(data);
    } catch (e) { /* embedded snapshot stands */ }
  }).catch(function () { /* keep the embedded snapshot */ });
})();
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn service() -> QuditService {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
        QuditService::load(&dir).expect("seed catalog loads")
    }

    #[test]
    fn extension_settings_name_the_apps_mime_type() {
        let settings = extension_settings();
        assert_eq!(settings["mimeTypes"], json!([APP_MIME_TYPE]));
    }

    #[test]
    fn build_sheet_resource_carries_the_apps_shape() {
        let resource = build_sheet_resource();
        assert_eq!(resource.uri, BUILD_SHEET_URI);
        assert_eq!(resource.mime_type.as_deref(), Some(APP_MIME_TYPE));
        let meta = resource.meta.expect("resource carries _meta");
        let csp = &meta["ui"]["csp"];
        for key in [
            "connectDomains",
            "resourceDomains",
            "frameDomains",
            "baseUriDomains",
        ] {
            assert_eq!(csp[key], json!([]), "CSP {key} must be empty");
        }
        assert_eq!(meta["ui"]["permissions"], json!({}));
    }

    #[test]
    fn tool_meta_links_the_build_sheet() {
        let meta = tool_ui_meta();
        assert_eq!(meta["ui"]["resourceUri"], json!(BUILD_SHEET_URI));
    }

    #[test]
    fn sheet_renders_the_live_catalog() {
        let page = render_build_sheet(&service()).expect("sheet renders");
        assert!(page.contains("Qudit build sheet + quote"));
        // Live fixture data is visibly in the payload: the seed
        // catalog's workstation CPU and the example's verdict.
        assert!(
            page.contains("cpu-7950x"),
            "payload names the build's parts"
        );
        assert!(page.contains("\"compatible\":true"));
        assert!(
            page.contains("\"parts\":53"),
            "status carries the live catalog count"
        );
    }

    #[test]
    fn payload_cannot_close_the_script_block() {
        // Hostile payload in the pilot's shape: if a catalog value
        // ever carried markup, its `<` may only appear escaped.
        let hostile = SheetPayload {
            status: StatusPayload {
                app: "</script><script>alert(1)</script>".to_string(),
                server_name: "qudit-mcp".to_string(),
                server_version: "0.1.0".to_string(),
                protocol_versions: vec!["2026-07-28".to_string()],
                tools: vec![],
                catalog: crate::CatalogSummary {
                    parts: 0,
                    laptops: 0,
                    categories: 0,
                },
            },
            build_name: "x".to_string(),
            build_script: "x".to_string(),
            quote: Evaluation {
                compatible: true,
                refused: false,
                total_cents: 0,
                draw_w: 0,
                lanes_used: 0,
                lane_budget: 0,
                issues: vec![],
                quote_text: "</script>".to_string(),
                quote_json: "{}".to_string(),
            },
            quote_items: json!({}),
            parts: vec![],
            laptops: vec![],
        };
        let embedded = embed_payload(&hostile).expect("payload embeds");
        assert!(
            !embedded.contains("</script>"),
            "payload must not close the block"
        );
        assert!(embedded.contains("\\u003c/script>"));
        let page = PAGE.replace("__QUDIT_DATA__", &embedded);
        assert_eq!(
            page.matches("</script>").count(),
            2,
            "only the template's own two closing tags remain"
        );
    }
}
