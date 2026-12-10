//! The MCP face: qudit's tools over stdio, rmcp, modern era only.
//!
//! Tool surface (census in [`crate::TOOL_NAMES`]):
//! - `qudit_status` — server/app state and the catalog summary.
//! - `catalog_list_parts` / `catalog_get_part` /
//!   `catalog_list_laptops` — the parts catalog and the laptop
//!   selector's repairability records, read-only.
//! - `build_validate` — evaluate a build script (TOML) against
//!   the compatibility engine without rendering a sheet.
//! - `build_quote` — build-sheet generation: the same script,
//!   rendered to the quote text/JSON the surfaces export.
//!
//! Every tool is a pure function of the loaded catalog and its
//! arguments: no tool mutates state, touches the network, or
//! writes a file, and the annotations say so.

use std::borrow::Cow;
use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{
    ExtensionCapabilities, Implementation, ListResourcesResult, PaginatedRequestParams,
    ProtocolVersion, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};

use crate::{Evaluation, LaptopDetail, PartDetail, PartSummary, QuditService, TOOL_NAMES};

fn invalid(message: impl Into<String>) -> ErrorData {
    ErrorData::invalid_params(message.into(), None)
}

// ---------------------------------------------------------------------------
// Tool inputs / outputs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListPartsRequest {
    /// Optional category slug filter (e.g. `cpu`, `gpu`,
    /// `network_switch`). Omit to list the whole catalog.
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ListPartsResult {
    pub count: usize,
    pub parts: Vec<PartSummary>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetPartRequest {
    /// The part id from the catalog (e.g. `cpu-7950x`).
    pub id: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ListLaptopsResult {
    pub count: usize,
    pub laptops: Vec<LaptopDetail>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct BuildScriptRequest {
    /// A build script in qudit's TOML authoring format:
    /// `parts = ["cpu-7950x", "ssd-990pro-2tb*3"]`, optional
    /// `laptop = "..."` and `modules = [...]`. The same format
    /// the surfaces' `--script` mode and the `examples/` builds
    /// use.
    pub script_toml: String,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ValidateResult {
    pub compatible: bool,
    pub refused: bool,
    pub total_cents: u64,
    pub draw_w: u32,
    pub lanes_used: u32,
    pub lane_budget: u32,
    pub issues: Vec<crate::IssueOut>,
}

impl From<&Evaluation> for ValidateResult {
    fn from(eval: &Evaluation) -> Self {
        Self {
            compatible: eval.compatible,
            refused: eval.refused,
            total_cents: eval.total_cents,
            draw_w: eval.draw_w,
            lanes_used: eval.lanes_used,
            lane_budget: eval.lane_budget,
            issues: eval.issues.clone(),
        }
    }
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct StatusResult {
    pub app: String,
    pub server_name: String,
    pub server_version: String,
    pub protocol_versions: Vec<String>,
    pub tools: Vec<String>,
    pub catalog: crate::CatalogSummary,
}

// ---------------------------------------------------------------------------
// The server
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct QuditMcp {
    tool_router: ToolRouter<Self>,
    service: Arc<QuditService>,
}

impl QuditMcp {
    #[must_use]
    pub fn new(service: QuditService) -> Self {
        Self {
            tool_router: Self::tool_router(),
            service: Arc::new(service),
        }
    }
}

#[tool_router]
impl QuditMcp {
    #[tool(
        description = "Report the qudit server state: versions, the protocol versions offered (2026-07-28 only), the tool inventory, and the loaded catalog's summary counts.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn qudit_status(&self) -> Result<Json<StatusResult>, ErrorData> {
        Ok(Json(StatusResult {
            app: "qudit".to_string(),
            server_name: "qudit-mcp".to_string(),
            server_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_versions: vec![crate::PROTOCOL_VERSION.as_str().to_string()],
            tools: TOOL_NAMES.iter().map(ToString::to_string).collect(),
            catalog: self.service.catalog_summary(),
        }))
    }

    #[tool(
        description = "List catalog parts (id, name, maker, category, reference price, source citation), optionally filtered by category slug.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn catalog_list_parts(
        &self,
        Parameters(req): Parameters<ListPartsRequest>,
    ) -> Result<Json<ListPartsResult>, ErrorData> {
        let parts = self
            .service
            .list_parts(req.category.as_deref())
            .map_err(invalid)?;
        Ok(Json(ListPartsResult {
            count: parts.len(),
            parts,
        }))
    }

    #[tool(
        description = "Fetch one catalog part by id with its full spec payload and vendor SKU map.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn catalog_get_part(
        &self,
        Parameters(req): Parameters<GetPartRequest>,
    ) -> Result<Json<PartDetail>, ErrorData> {
        self.service
            .get_part(&req.id)
            .map(Json)
            .ok_or_else(|| invalid(format!("unknown part id: {}", req.id)))
    }

    #[tool(
        description = "List the laptop selector's systems with their per-subsystem repairability facts (each fact carries its own source or is marked unverified).",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn catalog_list_laptops(&self) -> Result<Json<ListLaptopsResult>, ErrorData> {
        let laptops = self.service.list_laptops();
        Ok(Json(ListLaptopsResult {
            count: laptops.len(),
            laptops,
        }))
    }

    #[tool(
        description = "Validate a build script (TOML) against qudit's compatibility engine: verdict, issues with the full rule arithmetic, totals, draw, and PCIe lane budget — without rendering a build sheet.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn build_validate(
        &self,
        Parameters(req): Parameters<BuildScriptRequest>,
    ) -> Result<Json<ValidateResult>, ErrorData> {
        let eval = self.service.evaluate(&req.script_toml).map_err(invalid)?;
        Ok(Json(ValidateResult::from(&eval)))
    }

    #[tool(
        description = "Generate the build sheet for a build script (TOML): the quote text and JSON exactly as the qudit surfaces export them, plus the verdict fields.",
        meta = crate::app::tool_ui_meta(),
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn build_quote(
        &self,
        Parameters(req): Parameters<BuildScriptRequest>,
    ) -> Result<Json<Evaluation>, ErrorData> {
        let eval = self.service.evaluate(&req.script_toml).map_err(invalid)?;
        Ok(Json(eval))
    }
}

#[tool_handler(router = self.tool_router)]
#[allow(clippy::unused_async_trait_impl)] // the rmcp macro generates the async impl
impl ServerHandler for QuditMcp {
    fn get_info(&self) -> ServerConfig {
        // MCP Apps (SEP-1865): advertise the ui extension and
        // enable resources alongside tools. The tools themselves
        // are unchanged — no handler branches on this negotiation.
        let mut extensions = ExtensionCapabilities::new();
        extensions.insert(
            crate::app::UI_EXTENSION_ID.to_string(),
            crate::app::extension_settings(),
        );
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_extensions_with(extensions)
                .build(),
        )
        .with_server_info(Implementation::new("qudit-mcp", env!("CARGO_PKG_VERSION")))
        .with_protocol_version(crate::PROTOCOL_VERSION)
        .with_instructions(
            "Qudit PC/laptop builder over qudit-core: browse the parts catalog \
                 and laptop repairability records, validate build scripts against \
                 the compatibility engine, and generate build sheets. \
                 Modern MCP era only (protocol 2026-07-28).",
        )
    }

    /// The one Apps surface (SEP-1865): exactly one resource.
    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(vec![
            crate::app::build_sheet_resource(),
        ]))
    }

    /// Render the build sheet at read time from the live catalog.
    /// Any other URI is a typed refusal naming the URI.
    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if request.uri != crate::app::BUILD_SHEET_URI {
            return Err(invalid(format!("unknown resource: {}", request.uri)));
        }
        let page = crate::app::render_build_sheet(&self.service)
            .map_err(|e| ErrorData::internal_error(e, None))?;
        let contents = ResourceContents::TextResourceContents {
            uri: crate::app::BUILD_SHEET_URI.to_string(),
            mime_type: Some(crate::app::APP_MIME_TYPE.to_string()),
            text: page,
            meta: Some(crate::app::resource_ui_meta()),
        };
        Ok(ReadResourceResult::new(vec![contents]).into())
    }

    /// Modern-era only: this list is what `server/discover`
    /// advertises and what per-request protocol versions are
    /// validated against. Narrowing it to 2026-07-28 makes a
    /// legacy `initialize` fail with `UNSUPPORTED_PROTOCOL_VERSION`
    /// (-32022) by design.
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[crate::PROTOCOL_VERSION])
    }
}

/// Serve the MCP server over stdio.
///
/// # Errors
///
/// Returns an error if the transport or the serving loop fails.
pub async fn serve_stdio(service: QuditService) -> Result<(), String> {
    use rmcp::ServiceExt;
    let server = QuditMcp::new(service)
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|e| e.to_string())?;
    server.waiting().await.map_err(|e| e.to_string())?;
    Ok(())
}
