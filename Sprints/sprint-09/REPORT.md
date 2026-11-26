# RsTasks 0.2.0 — Release report

**Release candidate:** `0.2.0`
**Date:** 2026-11-26
**Theme:** truthful, auditable long-running research work

This release applies the operational lessons from a multi-day, multi-agent RSI
run. The private source review is intentionally excluded from Git; its public
requirements are recorded in `PRD/PRD-v3.md` §Field review.

## Shipped

- **Claims stay understandable.** Detailed boards show active holders, expiry,
  last-event age and a separate `expired` section with the previous holder.
  Expired tasks remain queued and claimable; expiry is not a fifth workflow state.
- **Heartbeat works.** `actor heartbeat` renews every live claim once or on an
  interval. `[claims] default_ttl_secs` / `RSTASK_CLAIM_TTL_SECS` controls the
  default for CLI and MCP. Expiry errors give a concrete re-claim remedy.
- **Progress is auditable.** `task note` appends signed text and references
  without changing status or `updated_at`. Notes appear in task detail and
  detailed CLI/MCP/REST/TUI boards, with `board --since` for recent activity.
- **Human relays are explicit.** Approval and rejection accept `relayed_by` and
  `relay_ref`. Core validates them locally and on merge; replicas retain the same
  review audit trail. This is a human-signed declaration, not an agent
  countersignature or proof of the referenced chat.
- **Errors and scripts are clearer.** Claim conflicts include holder name, kind,
  ID and remedy. Commands accept unambiguous 8-character task-ID prefixes.
  `task new` defaults to ID-only output, and verdicts default to one line;
  `--format json` retains machine-readable alternatives.

## Compatibility

- `queue`, `work`, `review` and `done` are unchanged. `expired` is board-only.
- The signed event DAG carries notes and relays without a database schema migration.
- Existing `Store::approve` and `Store::request_changes` remain as wrappers;
  relay-aware methods are additive.
- `task new` and verdict output defaults intentionally change; use `--format json`
  where the previous object output is needed.
- `/api/board` gains activity fields and the `expired` column.
- All five Rust packages are `0.2.0`. Claude Code and Kimi integration packages
  remain `0.1.1` and their identifiers/storage names are unchanged.

## Verification

- `cargo test --workspace`: **73/73 passed** — 9 core unit, 13 authority, 3 net,
  30 store, 16 sync and 2 MCP stdio tests.
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `cargo fmt --all -- --check` and `git diff --check`: passed.
- Real CLI scenario passed: short IDs, progress note, heartbeat, concise submit,
  relayed approval, `board --since`, and expired-holder visibility.
- Real REST `/api/board` request returned progress and `last_event_at` correctly.
- Kimi integration tests: **5/5 passed**.
- Cargo metadata confirms all five Rust packages at `0.2.0`.

Detailed acceptance scenarios and evidence pointers are in `UAT.md`.

## Deferred

- F6: signed budget/spend fields and parent rollups.
- F7: sprint templates and automatic sequential blockers.
- Human aliases/slugs and approval passphrase/second-factor hardening.

## Release checklist

- [x] Private review asset ignored exactly by `.gitignore`.
- [x] Workspace and internal dependency versions set to `0.2.0`.
- [x] `Cargo.lock` refreshed.
- [x] `CHANGELOG.md`, plan, UAT and this report prepared.
- [x] Automated and real-command verification passed.
- [ ] Review and commit the release.
- [ ] Create and push tag `v0.2.0`.
- [ ] Publish Rust `0.2.0` packages to official crates.io when requested.
