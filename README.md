# qudit

mcp-name: ai.qompass/qudit

<a href="./LICENSE"><img src="https://img.shields.io/badge/License-Apache%202.0-blue.svg" alt="License: Apache 2.0"></a>
<a href="https://registry.modelcontextprotocol.io/v0/servers/ai.qompass%2Fqudit/versions"><img src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fregistry.modelcontextprotocol.io%2Fv0%2Fservers%2Fai.qompass%252Fqudit%2Fversions&query=%24.servers%5B0%5D.server.version&label=MCP%20Registry" alt="MCP Registry"></a>

**Qudit** — the Qompass AI PC/laptop builder for SMB on-prem workstations, microservers, and AI rigs: a parts catalog and laptop repairability lookup, build-script validation against the compatibility engine, and build-sheet generation.

The MCP server (`qudit-mcp`, rmcp, modern protocol era only, 2026-07-28) is the same binary that serves an A2A face (`a2a-serve`) over loopback HTTP. The workspace also carries the core library (`qudit-core`), the terminal UI (`qudit-tui`), the GUI (`qudit-gui`), and the parity harness (`qudit-parity`).

## Licence

Apache-2.0 — see [LICENSE](./LICENSE).
