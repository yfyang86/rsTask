# Changelog

All notable changes to RsTasks are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-11-26

All five Rust packages are version `0.2.0`. Claude Code and Kimi integration
packages remain at `0.1.1`.

### Added

- Detailed boards with active claim holders, expiry times, latest progress
  notes and last-event timestamps. Expired tasks have a distinct board-only
  section while remaining queued and claimable.
- Signed `task note` events with optional references, exposed through CLI,
  MCP (`task_note`), task details, REST and TUI.
- `actor heartbeat` for renewing every live claim once or periodically.
- Workspace claim TTL configuration through `[claims] default_ttl_secs` and
  `RSTASK_CLAIM_TTL_SECS`.
- Explicit review relay metadata on approvals and rejections, validated both
  locally and during replica merge.
- `board --since` activity filtering and 8-character task-ID prefixes.
- Regression coverage for long-running claims, notes, relays, heartbeat,
  prefixes and synchronization.

### Changed

- `task new` prints only the new task ID by default; use `--format json` for
  the full object. Submit, approve and reject default to one-line output, with
  `--format json` available.
- Claim conflicts name the holder by name, kind and ID. Expired-claim errors
  include the expiry and re-claim remedy.
- `/api/board` returns detailed board rows and an `expired` column. Existing
  workflow statuses are unchanged.
- Rust core APIs for detailed activity and relay-aware review are available;
  existing `approve` and `request_changes` methods remain as wrappers.

### Fixed

- Long-running work no longer appears silently idle after claim expiry:
  operators can see expired ownership, receive progress notes and keep claims
  alive with signed heartbeat events.
- Relayed human review decisions are distinguishable from direct human
  operation in the audit trail.

### Deferred

- Budget/spend accounting and parent rollups (F6).
- Sprint templates and automatic sequential blockers (F7).
- Human aliases/slugs, approval passphrases or second factors.

## [0.1.1] - 2026-11-17

### Changed

- Renamed Claude Code and Kimi integration-facing text to RsTasks while
  preserving plugin identifiers, commands and `.rstask` storage compatibility.
- Bumped integration package metadata to `0.1.1`.

## [0.1.0] - 2026-11-17

### Added

- Initial official crates.io release of `rstasks`, `rstasks-core`,
  `rstasks-mcp`, `rstasks-server` and `rstasks-tui`.
- Signed event DAG, claims and renewals, protected human-only review,
  dependencies, actor roles, MCP, offline and network synchronization.
