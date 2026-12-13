# CLAUDE.md — qudit

Read `AGENTS.md` first: it is the primary instruction file for this
repo. Do not assume another instruction file was auto-loaded. If
anything here conflicts with `AGENTS.md`, surface the conflict instead
of silently weakening the repo rules in `AGENTS.md`.

## Claude Code notes

- Skills discovery: Claude Code skills, if added for this repo, live
  under `.claude/skills/`. The evidence pack shows no such directory
  today, so do not assume repo-local skills exist.
- Memory: repo memory belongs under `.agents/memory/` (see
  `AGENTS.md`); `RECORD.md` at the repo root is also part of the
  repo's record.
- Preferred verification route, per the evidence: `nix flake check`
  is the gate named by `flake.nix`; cargo on the host remains the
  build path for the workspace under `crates/`.
