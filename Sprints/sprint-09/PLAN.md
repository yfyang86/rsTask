# Sprint 09 — Truthful long-running work (release plan)

> PRD refs: `PRD/PRD-v3.md` §Field review · Depends on: sprint-08
> Release: Rust workspace `0.2.0`; integration packages remain `0.1.1`.

## Goal (one sentence)

A multi-hour research run remains visibly owned and understandable, with signed
progress and honest human-relay audit records, without weakening the review gate.

## Scope

**In:**
- F1: expired-claim visibility, real actor heartbeats, configurable TTL and remedies.
- F2: signed progress notes with references and board activity.
- F3(b): explicit relay metadata for human approvals and rejections.
- F4/F5: actor-aware errors, ID prefixes and script-friendly output.
- F8: detailed boards and recent-activity filtering.
- Regression, replica, MCP, CLI and REST verification; release documentation.

**Out (explicitly):** budgets/spend, sprint templates, aliases, approval second
factors, integration schema changes, crates.io publication, Git tagging/pushing.

---

## Loop

### 1. Investigate
- [x] Map real-trace findings F1–F8 to claims, event, board, CLI and MCP code.
- [x] Preserve the signed DAG, four-state workflow and protected human approval.
- [x] Keep the private source review out of Git through an exact `.gitignore` rule.

### 2. Setup UAT → `UAT.md`
- [x] Define scenarios for expiry, notes, heartbeat, relay, scripting and interfaces.
- [x] Add regression tests alongside each core behavior.

### 3. Development
- [x] Core models/events and merge validation.
- [x] Detailed board projection and activity filtering.
- [x] CLI, MCP, REST and TUI surfaces.
- [x] Workspace version `0.2.0`, changelog and release report.

### 4. Test
- [x] `cargo test --workspace`: 73 tests.
- [x] `cargo clippy --workspace --all-targets -- -D warnings`.
- [x] `cargo fmt --all -- --check` and `git diff --check`.
- [x] Real CLI long-running-work scenario and REST `/api/board` request.
- [x] Kimi integration suite: 5 tests.

### 5. Fix / investigate
- [x] Restore a direct CLI `chrono` dependency and explicit MCP error types found
  during workspace compilation.
- [x] Correct stale heartbeat documentation found during the final audit.

### 6. Plan next
- [ ] Review, commit and tag the release when approved.
- [ ] Publish Rust `0.2.0` packages only when requested.
- [ ] Carry F6/F7, aliases and approval second-factor hardening to the backlog.

---

## Deliverables

- Core activity and review-relay models, storage methods and merge checks.
- `task note`, actor heartbeat, short-ID and concise-output CLI workflows.
- Detailed CLI/MCP/REST/TUI boards.
- `CHANGELOG.md`, this plan, `UAT.md` and `REPORT.md`.

## Definition of Done

- [x] Expired work is visible and re-claimable.
- [x] Progress and relay metadata are signed and converge across replicas.
- [x] Existing approval APIs and four workflow statuses remain compatible.
- [x] All automated gates and real CLI/REST scenarios pass.
- [x] Package versions and release documents agree.
- [ ] Release commit/tag/publication completed (separate operator action).

## Risks touched

- Expiry is a board projection, not a fifth workflow state, so expired tasks do
  not disappear from `claim_next` eligibility.
- Relay metadata is a declaration signed by the human reviewer, not proof of the
  referenced chat or an agent countersignature; human keys still require isolation.
