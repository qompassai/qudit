//! `qudit-mcp` binary — the agent faces of qudit.
//!
//! Modes:
//! - `qudit-mcp [serve] [--catalog <dir>]` — MCP over stdio
//!   (default). Stdout is the wire; diagnostics go to stderr.
//! - `qudit-mcp a2a-serve [--catalog <dir>] [--a2a-port <n>]` —
//!   the A2A face over loopback HTTP. The port comes from the
//!   flag, else `QUDIT_A2A_PORT`, else
//!   [`qudit_mcp::a2a::DEFAULT_A2A_PORT`]; a malformed env value
//!   is fail-closed. The bind is loopback-only by construction.
//! - `qudit-mcp --version`
//!
//! The catalog defaults to `./catalog` (the workspace layout);
//! `--catalog` points at any catalog directory.

#![forbid(unsafe_code)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use qudit_mcp::QuditService;

fn usage() -> &'static str {
    "usage: qudit-mcp [serve | a2a-serve] [--catalog <dir>] [--a2a-port <n>]"
}

struct Args {
    catalog_dir: PathBuf,
    a2a_port: Option<u16>,
}

fn parse_args(args: &[String]) -> Result<(String, Args), String> {
    let mut mode = "serve".to_string();
    let mut catalog_dir = PathBuf::from("catalog");
    let mut a2a_port: Option<u16> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "serve" | "a2a-serve" => {
                args[i].clone_into(&mut mode);
                i += 1;
            }
            "--catalog" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "--catalog requires a value".to_string())?;
                catalog_dir = PathBuf::from(value);
                i += 2;
            }
            "--a2a-port" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "--a2a-port requires a value".to_string())?;
                a2a_port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|e| format!("invalid --a2a-port {value:?}: {e}"))?,
                );
                i += 2;
            }
            other => return Err(format!("unknown argument {other:?}\n{}", usage())),
        }
    }
    Ok((
        mode,
        Args {
            catalog_dir,
            a2a_port,
        },
    ))
}

fn resolve_a2a_port(flag: Option<u16>) -> Result<u16, String> {
    if let Some(port) = flag {
        return Ok(port);
    }
    match std::env::var("QUDIT_A2A_PORT") {
        Ok(value) => value
            .parse::<u16>()
            .map_err(|e| format!("QUDIT_A2A_PORT {value:?} is malformed (fail-closed): {e}")),
        Err(_) => Ok(qudit_mcp::a2a::DEFAULT_A2A_PORT),
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "version") {
        println!("qudit-mcp {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let (mode, parsed) = parse_args(&args)?;
    let service =
        QuditService::load(&parsed.catalog_dir).map_err(|e| format!("catalog load failed: {e}"))?;
    match mode.as_str() {
        "serve" => qudit_mcp::mcp::serve_stdio(service).await,
        "a2a-serve" => {
            let port = resolve_a2a_port(parsed.a2a_port)?;
            let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
            let (bound, handle) = qudit_mcp::a2a::serve(addr, service).await?;
            eprintln!(
                "qudit-mcp A2A face on http://{bound}/a2a (card: /.well-known/agent-card.json)"
            );
            handle
                .await
                .map_err(|e| format!("A2A task panicked: {e}"))?
        }
        _ => Err(format!("unknown mode {mode:?}\n{}", usage())),
    }
}
