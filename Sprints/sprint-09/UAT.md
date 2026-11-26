# Sprint 09 — UAT

Evidence is identified by regression test and real-command scenario. Temporary
databases, keys, install roots and servers are removed after each scenario.

## U1 — Expiry remains visible instead of looking silently idle

**Given** an agent claims a task with an immediately expiring TTL.
**When** the detailed board is read and the agent tries to submit.
**Then** the task is queued and claimable, but appears in `expired` with its
holder and expiry; the submit error names the holder, expiry and re-claim remedy.

Evidence: `expired_claim_is_visible_with_holder_and_remedy`; the CLI smoke
scenario checks `== expired (1) ==` and `gpu-worker`.

## U2 — Progress is signed, recent and status-preserving

**Given** a worker has a live claim.
**When** it records `Fold 3/10 done` with `runs/fold-3.json`.
**Then** a signed `task.note` event exists, status and `updated_at` are unchanged,
and task detail plus CLI/MCP/REST/TUI boards expose the note and activity time.
`board --since 1h` includes it; a future cutoff excludes it.

Evidence: `progress_notes_are_signed_and_do_not_change_status`; MCP stdio uses
an 8-character ID; the REST request verifies note text and `last_event_at`.

## U3 — Claims fit multi-hour work

**Given** an actor holds two live claims and the workspace default TTL is two hours.
**When** `actor heartbeat` runs once or periodically with a longer TTL.
**Then** every live claim is renewed with a signed event, the actor heartbeat is
stamped, and no unrelated task changes status. Periodic mode rejects an interval
that is zero or not below the TTL.

Evidence: `heartbeat_renews_every_live_claim`, configuration unit tests and the
CLI heartbeat smoke output.

## U4 — Human decisions relayed by agents remain attributable

**Given** a worker submits and a human decision arrives through an agent.
**When** approval or rejection names that agent and `chat:message-42`.
**Then** the signed verdict carries the relay and reference; task detail exposes
it, malformed or agent-signed relays are refused, and another replica derives the
same record after merge.

Evidence: `relayed_review_decisions_are_visible`,
`notes_and_review_relays_converge`, and the CLI approval smoke scenario.

## U5 — Scripts need less glue

**Given** a new task and an actor error involving another actor's claim.
**When** scripts use default task creation, concise verdicts and an 8-character
ID prefix; two tasks share a prefix.
**Then** creation emits only the ID, verdicts emit one line, unambiguous prefixes
work, ambiguous prefixes request more characters, and the conflict names the
holder's name, kind, ID and remedy.

Evidence: `task_id_prefixes_are_short_and_unambiguous`,
`claim_errors_name_the_holder`, and CLI output captured during the smoke run.

## U6 — Release gates

**Given** the Rust workspace at `0.2.0` and integration packages at `0.1.1`.
**When** standard checks and interface scenarios run.
**Then** 73 Rust tests pass, clippy reports zero warnings, formatting/diff checks
pass, all five Kimi integration tests pass, and real CLI and REST scenarios pass.

Evidence: `REPORT.md` verification section and successful command exit statuses.
