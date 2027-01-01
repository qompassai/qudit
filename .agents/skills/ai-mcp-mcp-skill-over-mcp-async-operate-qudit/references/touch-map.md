# Touch map — ai-mcp-mcp-skill-over-mcp-async-operate-qudit

What this skill touches across the estate, extracted from the
bundle's own text. Paths use $-variable form wherever a variable
form exists (path-variable convention, 2026-12-20) and are
machine-named (hatch / primo) where a concrete path remains.

mcp_servers:
  - qudit
mcp_tools:
  - build_quote
  - build_validate
  - catalog_get_part
  - catalog_list_laptops
  - catalog_list_parts
  - qudit_status
binaries:
  - qudit-mcp
paths_read:
  - $HOME/.GH/Qompass/qudit/README.md (machine: hatch or primo (mirror trees exist on both))
  - $HOME/workspace/fleet-grill-evaluation-20261219/L13-vongola-maglia-qudit-qxet.md (machine: hatch or primo (mirror trees exist on both))
  - $XDG_CONFIG_HOME/qudit/qudit.toml (machine: per-machine binding)
  - $XDG_CONFIG_HOME/qudit/qudit.toml (machine: primo)
  - $XDG_DATA_HOME/qudit/catalog (machine: per-machine binding)
  - $XDG_DATA_HOME/qudit/catalog (machine: primo)
  - /opt/qudit/specs/agent-card.json (machine: primo)
  - /opt/qudit/specs/server.json (machine: primo)
paths_written:
  - $HOME/.GH/Qompass/qudit (machine: hatch or primo (mirror trees exist on both))
  - /opt/qudit/bin (machine: primo)
  - /opt/qudit/bin/ (machine: primo)
  - /opt/qudit/bin/qudit-mcp (machine: primo)
  - /opt/qudit/config/ (machine: primo)
  - /opt/qudit/specs/ (machine: primo)
processes_services:
  - none named in the bundle text
sibling_skills:
  - none named in the bundle text
external_services:
  - none named in the bundle text

provenance:
  generated_from: bundle text (text-extracted)
  sources: SKILL.md, references/live-census-20261219.md, skill-card.md
  date: 2026-12-20
  verification: pending batch spot-verification

provisioning:
  generated: 2026-12-20, skill-flakes tranche, from this map's binaries field
  rows:
    - binary: qudit-mcp
      provisioned_by: mcp-server
