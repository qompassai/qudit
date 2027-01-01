# Qudit — live census of record, 2026-12-19 (GQ-15 first skill)

## Artefacts read

1. **primo `/opt/qudit/specs/agent-card.json`** — name
   Qudit, version 0.1.0; the full purpose description
   (parts catalog with per-record source citations,
   repairability facts, compatibility-engine validation:
   socket / memory generation / PCIe lane budget / PSU
   headroom; build-sheet generation; A2A face running
   build-sheet generation as tasks); interface url
   `/opt/qudit/bin/qudit-mcp`; surface entry lists the
   6 tools verbatim.
2. **primo `/opt/qudit/specs/server.json`** — name
   `ai.qompass/qudit`, version 0.1.0, cargo package
   `qudit-mcp`, stdio.
3. **primo `/opt/qudit/bin/`** — `qudit-mcp` installed
   with four `.bak-*` predecessors (20261211 ×2,
   20261215-xdg, 20261216-pre-xdg-t2).
4. **primo mirror `~/.GH/Qompass/qudit/README.md`** —
   mcp-name `ai.qompass/qudit`, the five-crate workspace
   (core, mcp, tui, gui, parity), Apache-2.0.
5. **primo mirror git** — main HEAD
   `dd457df45d998abb…` 2026-12-16 ("add paths doctor
   verb"); working tree carries modified
   `.well-known/agent-card.json` + `server.json`.
6. **primo mirror `catalog/`** — the 13 TOML files
   (cases, coolers, cpus, gpus, laptops, memory,
   modules, motherboards, network, peripherals, psus,
   rules, storage); primo `/opt/qudit/config/` carries
   the installed `catalog` config file.
7. **Binary probes (bounded, read-only)** —
   `qudit-mcp paths` printed the XDG resolution
   (install_mode user; config
   `/home/phaedrus/.config/qudit/qudit.toml`; data
   catalog `/home/phaedrus/.local/share/qudit/catalog`
   from the config file's catalog_dir).
8. **Lane record** hatch
   `~/workspace/fleet-grill-evaluation-20261219/L13-vongola-maglia-qudit-qxet.md`
   — the ADD-CANDIDATE evidence, the usage line
   (`qudit-mcp [serve | a2a-serve | paths] [--catalog
   <dir>] [--a2a-port <n>]`, version 0.1.0), the card
   stamp lag (330edff, 2026-12-15), and the RECORD.md
   vendor census (Best Buy keyed adapter, eBay stub,
   Amazon PA-API retired 2026-05-15, Newegg stub).

## Not done in this census

- No MCP tools/list handshake and no tool call was made.
- RECORD.md's vendor census was cited through the lane
  record, not re-read in full in this act.
- The tui/gui/parity build state was not censused
  (SKILL.md residual #3).
- No primo file was written; no service was started.
