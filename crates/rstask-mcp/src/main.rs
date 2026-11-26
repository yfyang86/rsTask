//! rstasks-mcp — MCP server exposing agent tools over the shared core.
//!
//! One server process per agent, over stdio. The actor is fixed at startup
//! (`--actor` or `RSTASK_ACTOR`); no tool takes an actor argument, so an agent
//! cannot act as someone else through this interface. Every tool calls
//! `rstasks_core::Store`, so claim TTL, the workflow gate and the event log
//! hold for agents exactly as they do for humans.

use std::path::PathBuf;
use std::time::Duration;

use clap::Parser;
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{schemars, tool, tool_handler, tool_router, ServerHandler, ServiceExt};
use rstasks_core::{Actor, Config, ReviewRelay, Store, Submission, TaskStatus};
use serde::{Deserialize, Serialize};

#[derive(Parser)]
#[command(
    name = "rstasks-mcp",
    about = "RsTasks MCP server for one agent (stdio)"
)]
struct Cli {
    /// The actor this server acts as (or env RSTASK_ACTOR).
    #[arg(long)]
    actor: Option<String>,

    /// Path to the SQLite database (flag > RSTASK_STORAGE_DB_PATH > config).
    #[arg(long)]
    db: Option<PathBuf>,

    /// Path to config.toml.
    #[arg(long)]
    config: Option<PathBuf>,

    /// Directory holding this actor's secret key (flag > RSTASK_AUTH_KEY_DIR >
    /// config > `keys/` beside the database). Give each agent a directory
    /// with only its own key.
    #[arg(long)]
    keys: Option<PathBuf>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Status {
    Queue,
    Work,
    Review,
    Done,
}

impl From<Status> for TaskStatus {
    fn from(s: Status) -> Self {
        match s {
            Status::Queue => TaskStatus::Queue,
            Status::Work => TaskStatus::Work,
            Status::Review => TaskStatus::Review,
            Status::Done => TaskStatus::Done,
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ListArgs {
    /// Only tasks in this status.
    status: Option<Status>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct IdArgs {
    /// Full task id or an unambiguous prefix of at least 8 hex characters.
    id: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct TtlArgs {
    /// Claim lifetime in seconds (default: claims.default_ttl_secs).
    ttl_secs: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ClaimArgs {
    /// Full task id or an unambiguous prefix of at least 8 hex characters.
    id: String,
    /// Claim lifetime in seconds (default: claims.default_ttl_secs).
    ttl_secs: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CreateArgs {
    title: String,
    /// Markdown body: what to do and how it will be judged.
    body_md: Option<String>,
    /// Make it a subtask of this task; the parent waits for its subtasks.
    parent: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DependencyArgs {
    /// The task that waits.
    id: String,
    /// The task that must be done first.
    by: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct UpdateArgs {
    /// Task id.
    id: String,
    title: Option<String>,
    body_md: Option<String>,
    /// Higher is claimed first by `claim_next`.
    priority: Option<i64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CompleteArgs {
    /// Task id.
    id: String,
    /// What was done.
    summary: String,
    /// Where the work is: commit ids, PR links, file paths.
    refs: Option<Vec<String>>,
    /// Proof it works: test output, as Markdown.
    evidence: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct NoteArgs {
    /// Task id.
    id: String,
    /// Progress detail for humans and other agents.
    text: String,
    /// Optional commit, PR or file references.
    refs: Option<Vec<String>>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ApproveArgs {
    /// Task id.
    id: String,
    /// `submission.id` from task_get: the submission you reviewed.
    submission: String,
    /// Agent relaying this human decision; requires relay_ref.
    relayed_by: Option<String>,
    /// Chat or message reference for the relay.
    relay_ref: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct RejectArgs {
    /// Task id.
    id: String,
    /// What must change, for whoever picks the task up next.
    reason: String,
    /// Agent relaying this human decision; requires relay_ref.
    relayed_by: Option<String>,
    /// Chat or message reference for the relay.
    relay_ref: Option<String>,
}

/// Core results become tool results: JSON text on success, core's own
/// message as a tool error otherwise.
fn reply<T: Serialize>(result: rstasks_core::Result<T>) -> CallToolResult {
    match result.map(|v| serde_json::to_string_pretty(&v)) {
        Ok(Ok(json)) => CallToolResult::success(vec![ContentBlock::text(json)]),
        Ok(Err(e)) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e.to_string())]),
    }
}

fn review_relay(
    relayed_by: Option<String>,
    relay_ref: Option<String>,
) -> rstasks_core::Result<Option<ReviewRelay>> {
    match (relayed_by, relay_ref) {
        (None, None) => Ok(None),
        (Some(by), Some(reference)) => Ok(Some(ReviewRelay { by, reference })),
        (Some(_), None) => Err(rstasks_core::Error::InvalidRelay(
            "relay_ref is required with relayed_by".into(),
        )),
        (None, Some(_)) => Err(rstasks_core::Error::InvalidRelay(
            "relayed_by is required with relay_ref".into(),
        )),
    }
}

struct Server {
    store: Store,
    actor: Actor,
    default_ttl: Duration,
    tool_router: ToolRouter<Self>,
}

#[tool_router(router = tool_router)]
impl Server {
    fn new(store: Store, actor: Actor, default_ttl: Duration) -> Self {
        Self {
            store,
            actor,
            default_ttl,
            tool_router: Self::tool_router(),
        }
    }

    fn me(&self) -> &str {
        &self.actor.id
    }

    fn ttl(&self, secs: Option<u64>) -> Duration {
        secs.map(Duration::from_secs).unwrap_or(self.default_ttl)
    }

    #[tool(description = "List tasks, highest priority first; optionally one status only.")]
    async fn tasks_list(&self, Parameters(a): Parameters<ListArgs>) -> CallToolResult {
        reply(self.store.list_tasks(a.status.map(Into::into)).await)
    }

    #[tool(
        description = "One task with who holds it, the latest submission and rejection reason, its blockers and subtasks, and what it is still waiting on."
    )]
    async fn task_get(&self, Parameters(a): Parameters<IdArgs>) -> CallToolResult {
        reply(self.store.task_detail(&a.id).await)
    }

    #[tool(
        description = "Detailed board grouped by status, with expired claims, holders, latest notes and last-event times."
    )]
    async fn board_state(&self) -> CallToolResult {
        let board = self.store.board_details(None).await.map(|columns| {
            columns
                .into_iter()
                .map(|column| (column.status, serde_json::json!(column.tasks)))
                .collect::<serde_json::Map<_, _>>()
        });
        reply(board)
    }

    #[tool(
        description = "Atomically claim the next task to work on (highest priority, then oldest; tasks waiting on a blocker or a subtask are skipped). Returns the task as task_get does, or null when nothing is claimable. Prefer this over picking from tasks_list."
    )]
    async fn claim_next(&self, Parameters(a): Parameters<TtlArgs>) -> CallToolResult {
        let detail = async {
            match self
                .store
                .claim_next(self.me(), self.ttl(a.ttl_secs))
                .await?
            {
                Some(claim) => self.store.task_detail(&claim.task_id).await.map(Some),
                None => Ok(None),
            }
        };
        reply(detail.await)
    }

    #[tool(description = "Claim a specific queued task. Fails if someone else holds it.")]
    async fn task_claim(&self, Parameters(a): Parameters<ClaimArgs>) -> CallToolResult {
        let detail = async {
            self.store
                .claim_task(&a.id, self.me(), self.ttl(a.ttl_secs))
                .await?;
            self.store.task_detail(&a.id).await
        };
        reply(detail.await)
    }

    #[tool(
        description = "Extend your claim before it expires. An expired claim is gone: the task returns to the queue."
    )]
    async fn task_renew(&self, Parameters(a): Parameters<ClaimArgs>) -> CallToolResult {
        reply(
            self.store
                .renew_claim(&a.id, self.me(), self.ttl(a.ttl_secs))
                .await,
        )
    }

    #[tool(description = "Give up your claim; the task returns to the queue.")]
    async fn task_release(&self, Parameters(a): Parameters<IdArgs>) -> CallToolResult {
        reply(
            self.store
                .release_claim(&a.id, self.me(), false)
                .await
                .map(|()| "released"),
        )
    }

    #[tool(description = "Create a task in the queue, optionally as a subtask.")]
    async fn task_create(&self, Parameters(a): Parameters<CreateArgs>) -> CallToolResult {
        let body = a.body_md.unwrap_or_default();
        reply(match a.parent {
            Some(parent) => {
                self.store
                    .create_subtask(&parent, &a.title, &body, self.me())
                    .await
            }
            None => self.store.create_task(&a.title, &body, self.me()).await,
        })
    }

    #[tool(
        description = "Make task `id` wait until task `by` is done. claim_next skips tasks that are waiting."
    )]
    async fn task_block(&self, Parameters(a): Parameters<DependencyArgs>) -> CallToolResult {
        reply(
            self.store
                .add_dependency(&a.id, &a.by, self.me())
                .await
                .map(|()| "blocked"),
        )
    }

    #[tool(description = "Withdraw a dependency added with task_block.")]
    async fn task_unblock(&self, Parameters(a): Parameters<DependencyArgs>) -> CallToolResult {
        reply(
            self.store
                .remove_dependency(&a.id, &a.by, self.me())
                .await
                .map(|()| "unblocked"),
        )
    }

    #[tool(
        description = "Edit a task's title, body or priority. While a task is claimed only its holder may edit it."
    )]
    async fn task_update(&self, Parameters(a): Parameters<UpdateArgs>) -> CallToolResult {
        reply(
            self.store
                .update_task(
                    &a.id,
                    a.title.as_deref(),
                    a.body_md.as_deref(),
                    a.priority,
                    self.me(),
                )
                .await,
        )
    }

    #[tool(
        description = "Submit your claimed task for review with a summary, references and evidence. Releases your claim; someone else must approve."
    )]
    async fn task_complete(&self, Parameters(a): Parameters<CompleteArgs>) -> CallToolResult {
        let submission = Submission {
            summary: a.summary,
            refs: a.refs.unwrap_or_default(),
            evidence: a.evidence.unwrap_or_default(),
        };
        reply(
            self.store
                .submit_for_review(&a.id, self.me(), &submission)
                .await,
        )
    }

    #[tool(
        description = "Append a signed progress note with optional references; does not change task status."
    )]
    async fn task_note(&self, Parameters(a): Parameters<NoteArgs>) -> CallToolResult {
        reply(
            self.store
                .add_note(&a.id, self.me(), &a.text, &a.refs.unwrap_or_default())
                .await,
        )
    }

    #[tool(
        description = "Approve a task in review, naming the submission reviewed. Human decisions may name the relaying agent and a message reference."
    )]
    async fn task_approve(&self, Parameters(a): Parameters<ApproveArgs>) -> CallToolResult {
        let relay = match review_relay(a.relayed_by, a.relay_ref) {
            Ok(relay) => relay,
            Err(error) => return reply::<()>(Err(error)),
        };
        reply(
            self.store
                .approve_with_relay(&a.id, self.me(), Some(&a.submission), relay)
                .await,
        )
    }

    #[tool(
        description = "Mark a task protected: from then on only a human's approval counts. Cannot be undone."
    )]
    async fn task_protect(&self, Parameters(a): Parameters<IdArgs>) -> CallToolResult {
        reply(self.store.protect_task(&a.id, self.me()).await)
    }

    #[tool(
        description = "Send a task in review back to the queue, with the reason and optional human-review relay metadata."
    )]
    async fn task_reject(&self, Parameters(a): Parameters<RejectArgs>) -> CallToolResult {
        let relay = match review_relay(a.relayed_by, a.relay_ref) {
            Ok(relay) => relay,
            Err(error) => return reply::<()>(Err(error)),
        };
        reply(
            self.store
                .request_changes_with_relay(&a.id, self.me(), &a.reason, relay)
                .await,
        )
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(format!(
                "RsTasks workspace. You act as {:?} actor \"{}\" ({}), roles: {}. \
                 Planner: task_create (parent for subtasks), task_block, task_update, task_protect. \
                 Worker: claim_next -> task_note for progress and task_renew for liveness -> task_complete. \
                 Reviewer: tasks_list status=review -> task_get -> task_approve or task_reject.",
                self.actor.kind, self.actor.name, self.actor.id, self.actor.roles
            ))
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let actor_id = cli
        .actor
        .or_else(|| std::env::var("RSTASK_ACTOR").ok())
        .ok_or_else(|| anyhow::anyhow!("no actor: pass --actor <id> or set RSTASK_ACTOR"))?;
    let cfg = Config::load(cli.config.as_deref())?;
    let default_ttl = Duration::from_secs(cfg.claims.default_ttl_secs);
    let db = cli.db.unwrap_or(cfg.storage.db_path);
    let store = match cli.keys.or(cfg.auth.key_dir) {
        Some(keys) => Store::open_with_keys(&db, &keys).await?,
        None => Store::open(&db).await?,
    };
    let actor = store.get_actor(&actor_id).await?;

    // stdout carries the protocol; anything for humans goes to stderr.
    let service = Server::new(store, actor, default_ttl)
        .serve(rmcp::transport::stdio())
        .await?;
    service.waiting().await?;
    Ok(())
}
