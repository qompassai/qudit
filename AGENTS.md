# AGENTS.md — qudit

## What this repo is

**Qudit** — the Qompass AI PC/laptop builder for SMB on-prem
workstations, microservers, and AI rigs: a parts catalog and laptop
repairability lookup, build-script validation against the
compatibility engine, and build-sheet generation.

The MCP server (`qudit-mcp`, rmcp, modern protocol era only,
2026-07-28) is the same binary that serves an A2A face (`a2a-serve`)
over loopback HTTP. MCP name: `ai.qompass/qudit` (see `server.json`
and `.well-known/agent-card.json`). Licensed Apache-2.0.

## Layout

Cargo workspace (resolver 2, edition 2024) with members under
`crates/`:

- `crates/qudit-core` — the core library
- `crates/qudit-mcp` — the MCP server / A2A binary
- `crates/qudit-tui` — the terminal UI
- `crates/qudit-gui` — the GUI
- `crates/qudit-parity` — the parity harness

Other top-level entries in the evidence: `catalog/`, `examples/`,
`fixtures/`, `eyeball-20261208/`, `CHANGELOG.md`, `RECORD.md`,
`server.json`, `.well-known/agent-card.json`.

The agent card adds detail the README summarises: the parts catalog
carries per-record source citations, the laptop selector carries
repairability facts, and build-script validation checks the
compatibility engine (socket, memory generation, PCIe lanes, among
the checks named there).

## Build / verification

- `flake.nix` is devShell-only: it provides a pinned devShell with the
  toolchain the build needs, and a flake check that builds that shell.
  In the flake's own words: "`nix flake check` is the gate; cargo on
  the host remains the build path."
- Estate pin: nixpkgs is pinned to the same revision across the estate
  (proven by phlow's flake.lock, 2026-12-02).
- Workspace dev profile note in `Cargo.toml`: codegen units are kept
  low (`codegen-units = 16`) because the seat is core- and RAM-limited,
  so the Slint tree builds inside the memory budget. Keep that budget
  in mind for build work.
- Toolchain config present: `rust-toolchain.toml`.

The evidence pack shows no explicit cargo build/test command lines for
this repo; use the flake gate above and the workspace's Cargo layout,
and do not invent other entry points.

## Memory and skills

- Repo memory, if present, belongs under `.agents/memory/`; check
  there for current state before starting work. `RECORD.md` at the
  repo root is part of the evidence — read it for the repo's own
  record.
- Skills slots: `.agents/skills/` for agent skills in this repo's
  layout; the evidence pack shows no repo-local skills directory, so
  look before relying on one.
