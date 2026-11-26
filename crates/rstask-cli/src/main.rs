//! rstasks — scriptable human operations over the shared RsTasks core.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use clap::{Parser, Subcommand};
use rstasks_core::net::{load_or_create_node_key, NetConfig, Node, PeerSpec};
use rstasks_core::{
    ActorKind, BoardColumn, BoardTask, Config, Event, ReviewRelay, Role, Store, Submission, Task,
    TaskStatus,
};

#[derive(Parser)]
#[command(
    name = "rstasks",
    about = "Local-first, Markdown-native task workspace"
)]
struct Cli {
    /// Path to the SQLite database (CLI flag > RSTASK_STORAGE_DB_PATH > config).
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Path to config.toml.
    #[arg(long, global = true)]
    config: Option<PathBuf>,

    /// Directory of actor secret keys (flag > RSTASK_AUTH_KEY_DIR > config >
    /// `keys/` beside the database).
    #[arg(long, global = true)]
    keys: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize the workspace database (idempotent).
    Init,

    /// Register a human or agent actor; prints the new actor id.
    Actor {
        #[command(subcommand)]
        command: ActorCommand,
    },

    /// Create and move tasks along the workflow gate.
    Task {
        #[command(subcommand)]
        command: TaskCommand,
    },

    /// Kanban board with claims, progress notes and recent activity.
    Board {
        /// Only activity in this window, e.g. 3600, 15m, 1h or 2d.
        #[arg(long, value_parser = parse_duration, value_name = "DURATION")]
        since: Option<Duration>,
    },

    /// Sync the signed event DAG with another replica through file bundles.
    Sync {
        #[command(subcommand)]
        command: SyncCommand,
    },

    /// Sync with other replicas over the network (iroh QUIC). Needs the shared
    /// workspace token: RSTASK_P2P_TOKEN or `p2p.token`.
    P2p {
        #[command(subcommand)]
        command: P2pCommand,
    },
}

#[derive(Subcommand)]
enum P2pCommand {
    /// Serve this workspace to peers until interrupted; prints this node's
    /// spec (`ID@host:port`) for them to dial.
    Listen {
        /// UDP socket to bind, e.g. 0.0.0.0:7701 (default: RSTASK_P2P_BIND,
        /// `p2p.bind`, or a random port).
        #[arg(long)]
        bind: Option<std::net::SocketAddr>,
        /// Also dial every known peer every SECS seconds.
        #[arg(long, value_name = "SECS")]
        sync_every: Option<u64>,
    },
    /// Remember peers to sync with.
    Peer {
        #[command(subcommand)]
        command: PeerCommand,
    },
    /// Two-way sync with one peer (`ID` or `ID@host:port`), or with every
    /// known peer.
    Sync {
        peer: Option<String>,
        /// Keep syncing every SECS seconds until interrupted; prints a line
        /// only when something moved, a claim was lost, or a peer failed.
        #[arg(long, value_name = "SECS")]
        every: Option<u64>,
    },
    /// This node's id, relay mode and known peers.
    Status,
}

#[derive(Subcommand)]
enum PeerCommand {
    /// `ID` or `ID@host:port[,host:port…]`.
    Add {
        spec: String,
    },
    List,
}

#[derive(Subcommand)]
enum SyncCommand {
    /// Export the signed event DAG as a binary bundle (stdout).
    Export,
    /// Import a bundle from stdin; prints merge stats as JSON.
    Import,
    /// Show sync state: heads, DAG event count, pending count.
    Status,
}

#[derive(Subcommand)]
enum ActorCommand {
    New {
        name: String,
        #[arg(long, value_enum, default_value = "human")]
        kind: KindArg,
        /// Limit the actor to these roles (repeatable); none given means all.
        #[arg(long = "role", value_enum)]
        roles: Vec<RoleArg>,
        /// The human provisioning this actor (default: the workspace root).
        /// Their key must be in the key directory.
        #[arg(long)]
        by: Option<String>,
    },
    /// Renew every live claim held by this actor, optionally repeating.
    Heartbeat {
        id: String,
        #[arg(long)]
        ttl_secs: Option<u64>,
        /// Repeat every SECS until Ctrl-C/SIGTERM; use a value below the TTL.
        #[arg(long, value_name = "SECS")]
        every: Option<u64>,
    },
    /// Ask to join a workspace from this machine: creates the new actor's
    /// key in this key directory and prints a request (nothing secret in it)
    /// for a human to pass to `actor admit` where their key is.
    Request {
        name: String,
        #[arg(long, value_enum, default_value = "agent")]
        kind: KindArg,
        /// Roles asked for (repeatable); none given means all.
        #[arg(long = "role", value_enum)]
        roles: Vec<RoleArg>,
    },
    /// Admit a requested actor: sign its creation as a human. REQUEST is the
    /// JSON printed by `actor request`, or `-` to read it from stdin.
    Admit {
        request: String,
        /// The admitting human (default: the workspace root).
        #[arg(long)]
        by: Option<String>,
    },
}

#[derive(clap::ValueEnum, Clone)]
enum KindArg {
    Human,
    Agent,
}

#[derive(clap::ValueEnum, Clone)]
enum RoleArg {
    Planner,
    Worker,
    Reviewer,
}

#[derive(Subcommand)]
enum TaskCommand {
    New {
        title: String,
        #[arg(long, default_value = "")]
        body: String,
        /// Actor creating the task.
        #[arg(long)]
        actor: String,
        /// Make it a subtask: the parent waits until its subtasks are done.
        #[arg(long)]
        parent: Option<String>,
        /// Print only the new id (default) or the full JSON object.
        #[arg(long, value_enum, default_value = "id")]
        format: IdFormat,
    },
    /// Make a task wait until another is done.
    Block {
        id: String,
        /// The task that must be done first.
        #[arg(long)]
        by: String,
        #[arg(long)]
        actor: String,
    },
    /// Withdraw a dependency added with `block`.
    Unblock {
        id: String,
        #[arg(long)]
        by: String,
        #[arg(long)]
        actor: String,
    },
    List {
        #[arg(long, value_enum)]
        status: Option<StatusArg>,
    },
    Show {
        id: String,
    },
    /// Append a signed progress note without changing task status.
    Note {
        id: String,
        #[arg(long)]
        actor: String,
        text: String,
        /// Commit id, PR link or file path (repeatable).
        #[arg(long = "ref")]
        refs: Vec<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: ResultFormat,
    },
    /// Claim = atomic lock with TTL (default: claims.default_ttl_secs).
    Claim {
        id: String,
        #[arg(long)]
        actor: String,
        #[arg(long)]
        ttl_secs: Option<u64>,
    },
    /// Release a claim (human force-release when stale).
    Release {
        id: String,
        #[arg(long)]
        actor: String,
        #[arg(long)]
        force: bool,
    },
    /// Extend the holder's claim (default: claims.default_ttl_secs).
    Renew {
        id: String,
        #[arg(long)]
        actor: String,
        #[arg(long)]
        ttl_secs: Option<u64>,
    },
    /// Work → review. Releases the claim; the result goes to the reviewer.
    Submit {
        id: String,
        #[arg(long)]
        actor: String,
        /// What was done.
        #[arg(long, default_value = "")]
        summary: String,
        /// Where the work is: commit id, PR link, file path (repeatable).
        #[arg(long = "ref")]
        refs: Vec<String>,
        /// Proof it works: test output, as Markdown.
        #[arg(long, default_value = "")]
        evidence: String,
        #[arg(long, value_enum, default_value = "text")]
        format: ResultFormat,
    },
    /// Review → done (reviewer approval; agents can't self-approve).
    Approve {
        id: String,
        #[arg(long)]
        actor: String,
        /// The submission you reviewed (`submission.id` in `task show`).
        #[arg(long)]
        submission: Option<String>,
        /// Agent relaying a human's decision (human signer only).
        #[arg(long, requires = "relay_ref")]
        relayed_by: Option<String>,
        /// Chat/message reference for the relayed decision.
        #[arg(long, requires = "relayed_by")]
        relay_ref: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: ResultFormat,
    },
    /// From now on only a human's approval counts for this task. No way back.
    Protect {
        id: String,
        #[arg(long)]
        actor: String,
    },
    /// Review → queue (send back for rework).
    Reject {
        id: String,
        #[arg(long)]
        actor: String,
        /// What must change, for whoever picks the task up next.
        #[arg(long)]
        reason: String,
        /// Agent relaying a human's decision (human signer only).
        #[arg(long, requires = "relay_ref")]
        relayed_by: Option<String>,
        /// Chat/message reference for the relayed decision.
        #[arg(long, requires = "relayed_by")]
        relay_ref: Option<String>,
        #[arg(long, value_enum, default_value = "text")]
        format: ResultFormat,
    },
    /// Show the immutable event log of a task.
    Log {
        id: String,
    },
}

#[derive(clap::ValueEnum, Clone, Copy)]
enum IdFormat {
    Id,
    Json,
}

#[derive(clap::ValueEnum, Clone, Copy)]
enum ResultFormat {
    Text,
    Json,
}

#[derive(clap::ValueEnum, Clone)]
enum StatusArg {
    Queue,
    Work,
    Review,
    Done,
}

impl From<StatusArg> for TaskStatus {
    fn from(s: StatusArg) -> Self {
        match s {
            StatusArg::Queue => TaskStatus::Queue,
            StatusArg::Work => TaskStatus::Work,
            StatusArg::Review => TaskStatus::Review,
            StatusArg::Done => TaskStatus::Done,
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // stdout carries the command's output (JSON, bundles): logs go to stderr.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();

    let cli = Cli::parse();
    let cfg = Config::load(cli.config.as_deref())?;
    let default_ttl = cfg.claims.default_ttl_secs;
    let db = cli.db.unwrap_or(cfg.storage.db_path);
    let store = Arc::new(match cli.keys.or(cfg.auth.key_dir) {
        Some(keys) => Store::open_with_keys(&db, &keys).await?,
        None => Store::open(&db).await?,
    });
    // This replica's network identity lives beside the database.
    let node_key = db.with_file_name("node.key");

    match cli.command {
        Command::Init => {
            println!("initialized {}", db.display());
        }
        Command::Actor { command } => match command {
            ActorCommand::New {
                name,
                kind,
                roles,
                by,
            } => {
                let kind = to_kind(kind);
                let roles = to_roles(roles);
                let actor = store
                    .provision_actor(kind, &name, &roles, by.as_deref())
                    .await?;
                println!("{}", serde_json::to_string_pretty(&actor)?);
            }
            ActorCommand::Heartbeat {
                id,
                ttl_secs,
                every,
            } => {
                let ttl = Duration::from_secs(ttl_secs.unwrap_or(default_ttl));
                match every {
                    Some(secs) => {
                        anyhow::ensure!(
                            secs > 0 && secs < ttl.as_secs(),
                            "--every must be greater than zero and below the claim TTL"
                        );
                        heartbeat_until_stopped(&store, &id, ttl, secs).await?;
                    }
                    None => heartbeat_once(&store, &id, ttl).await?,
                }
            }
            ActorCommand::Request { name, kind, roles } => {
                let request = store.request_actor(to_kind(kind), &name, &to_roles(roles))?;
                println!("{}", serde_json::to_string(&request)?);
            }
            ActorCommand::Admit { request, by } => {
                let request = if request == "-" {
                    std::io::read_to_string(std::io::stdin())?
                } else {
                    request
                };
                let request = serde_json::from_str(&request)
                    .map_err(|e| anyhow::anyhow!("not an actor request: {e}"))?;
                let actor = store.admit_actor(&request, by.as_deref()).await?;
                println!("{}", serde_json::to_string_pretty(&actor)?);
            }
        },
        Command::Task { command } => match command {
            TaskCommand::New {
                title,
                body,
                actor,
                parent,
                format,
            } => {
                let task = match parent {
                    Some(parent) => store.create_subtask(&parent, &title, &body, &actor).await?,
                    None => store.create_task(&title, &body, &actor).await?,
                };
                match format {
                    IdFormat::Id => println!("{}", task.id),
                    IdFormat::Json => println!("{}", serde_json::to_string_pretty(&task)?),
                }
            }
            TaskCommand::Block { id, by, actor } => {
                store.add_dependency(&id, &by, &actor).await?;
            }
            TaskCommand::Unblock { id, by, actor } => {
                store.remove_dependency(&id, &by, &actor).await?;
            }
            TaskCommand::List { status } => {
                let tasks = store.list_tasks(status.map(Into::into)).await?;
                print_task_table(&tasks);
            }
            TaskCommand::Show { id } => {
                let task = store.task_detail(&id).await?;
                println!("{}", serde_json::to_string_pretty(&task)?);
            }
            TaskCommand::Note {
                id,
                actor,
                text,
                refs,
                format,
            } => {
                let note = store.add_note(&id, &actor, &text, &refs).await?;
                match format {
                    ResultFormat::Json => println!("{}", serde_json::to_string_pretty(&note)?),
                    ResultFormat::Text => println!(
                        "note added to {} by {}: {}",
                        short_id(&id),
                        note.by_name,
                        note.text
                    ),
                }
            }
            TaskCommand::Claim {
                id,
                actor,
                ttl_secs,
            } => {
                let claim = store
                    .claim_task(
                        &id,
                        &actor,
                        Duration::from_secs(ttl_secs.unwrap_or(default_ttl)),
                    )
                    .await?;
                println!("{}", serde_json::to_string_pretty(&claim)?);
            }
            TaskCommand::Release { id, actor, force } => {
                store.release_claim(&id, &actor, force).await?;
            }
            TaskCommand::Renew {
                id,
                actor,
                ttl_secs,
            } => {
                let claim = store
                    .renew_claim(
                        &id,
                        &actor,
                        Duration::from_secs(ttl_secs.unwrap_or(default_ttl)),
                    )
                    .await?;
                println!("{}", serde_json::to_string_pretty(&claim)?);
            }
            TaskCommand::Submit {
                id,
                actor,
                summary,
                refs,
                evidence,
                format,
            } => {
                let submission = Submission {
                    summary,
                    refs,
                    evidence,
                };
                let task = store.submit_for_review(&id, &actor, &submission).await?;
                print_task_result(&task, "submitted", format);
            }
            TaskCommand::Approve {
                id,
                actor,
                submission,
                relayed_by,
                relay_ref,
                format,
            } => {
                let relay = review_relay(relayed_by, relay_ref);
                let task = store
                    .approve_with_relay(&id, &actor, submission.as_deref(), relay.clone())
                    .await?;
                print_task_result(&task, "approved", format);
                print_relay(relay, format);
            }
            TaskCommand::Protect { id, actor } => {
                let task = store.protect_task(&id, &actor).await?;
                println!("{}", serde_json::to_string_pretty(&task)?);
            }
            TaskCommand::Reject {
                id,
                actor,
                reason,
                relayed_by,
                relay_ref,
                format,
            } => {
                let relay = review_relay(relayed_by, relay_ref);
                let task = store
                    .request_changes_with_relay(&id, &actor, &reason, relay.clone())
                    .await?;
                print_task_result(&task, "changes requested", format);
                print_relay(relay, format);
            }
            TaskCommand::Log { id } => {
                let events = store.list_events(&id).await?;
                let rendered: Vec<serde_json::Value> = events.iter().map(pretty_event).collect();
                println!("{}", serde_json::to_string_pretty(&rendered)?);
            }
        },
        Command::Board { since } => {
            let since = since.map(|duration| {
                Utc::now() - chrono::Duration::from_std(duration).unwrap_or(chrono::Duration::MAX)
            });
            let board = store.board_details(since).await?;
            print_board(&board);
        }
        Command::Sync { command } => match command {
            SyncCommand::Export => {
                let bundle = store.export_bundle().await?;
                let bytes = rstasks_core::sync::encode_bundle(&bundle);
                std::io::Write::write_all(&mut std::io::stdout(), &bytes)?;
            }
            SyncCommand::Import => {
                let mut buf = Vec::new();
                std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf)?;
                let bundle = rstasks_core::sync::decode_bundle(&buf)?;
                let merge = store.receive_bundle(&bundle).await?;
                println!("{}", serde_json::to_string_pretty(&merge)?);
            }
            SyncCommand::Status => {
                let heads = store.heads().await?;
                let status = serde_json::json!({
                    "heads": heads.iter().map(hex::encode).collect::<Vec<_>>(),
                    "events": store.dag_event_count().await?,
                    "pending": store.pending_count().await?,
                });
                println!("{}", serde_json::to_string_pretty(&status)?);
            }
        },
        Command::P2p { command } => match command {
            P2pCommand::Listen { bind, sync_every } => {
                let node = start_node(&cfg.p2p, &node_key, store.clone(), bind).await?;
                let spec = serde_json::json!({
                    "node": node.id().to_string(),
                    "spec": node.peer_spec().to_string(),
                    "relay": cfg.p2p.relay,
                });
                println!("{spec}");
                match sync_every {
                    Some(secs) => sync_until_stopped(&node, &store, None, secs).await?,
                    None => stop_signal().await?,
                }
                node.shutdown().await;
            }
            P2pCommand::Peer { command } => match command {
                PeerCommand::Add { spec } => {
                    let peer: PeerSpec = spec.parse()?;
                    store
                        .add_peer(&peer.id.to_string(), &peer.addrs_string())
                        .await?;
                }
                PeerCommand::List => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&store.list_peers().await?)?
                    );
                }
            },
            P2pCommand::Sync { peer, every } => {
                let peer: Option<PeerSpec> = peer.map(|spec| spec.parse()).transpose()?;
                anyhow::ensure!(
                    peer.is_some() || !store.list_peers().await?.is_empty(),
                    "no peers: `rstasks p2p peer add ID@HOST:PORT`"
                );
                let node = start_node(&cfg.p2p, &node_key, store.clone(), None).await?;
                let failed = match every {
                    Some(secs) => {
                        sync_until_stopped(&node, &store, peer.as_ref(), secs).await?;
                        0
                    }
                    None => sync_round(&node, &store, peer.as_ref(), false).await?,
                };
                node.shutdown().await;
                anyhow::ensure!(failed == 0, "{failed} peer(s) failed");
            }
            P2pCommand::Status => {
                let status = serde_json::json!({
                    "node": load_or_create_node_key(&node_key)?.public().to_string(),
                    "relay": cfg.p2p.relay,
                    "token": if cfg.p2p.token.is_empty() { "unset" } else { "set" },
                    "peers": store.list_peers().await?,
                });
                println!("{}", serde_json::to_string_pretty(&status)?);
            }
        },
    }
    Ok(())
}

fn to_kind(kind: KindArg) -> ActorKind {
    match kind {
        KindArg::Human => ActorKind::Human,
        KindArg::Agent => ActorKind::Agent,
    }
}

fn to_roles(roles: Vec<RoleArg>) -> Vec<Role> {
    roles
        .into_iter()
        .map(|r| match r {
            RoleArg::Planner => Role::Planner,
            RoleArg::Worker => Role::Worker,
            RoleArg::Reviewer => Role::Reviewer,
        })
        .collect()
}

/// Sync with `peer`, or with every known peer, one after another. Prints one
/// JSON line per peer — with `quiet`, only when something moved, a claim was
/// lost or the peer failed. Returns how many peers failed.
async fn sync_round(
    node: &Node,
    store: &Store,
    peer: Option<&PeerSpec>,
    quiet: bool,
) -> anyhow::Result<usize> {
    let peers: Vec<PeerSpec> = match peer {
        Some(peer) => vec![peer.clone()],
        None => {
            let mut known = Vec::new();
            for p in store.list_peers().await? {
                known.push(format!("{}@{}", p.id, p.addrs).parse()?);
            }
            known
        }
    };
    let mut failed = 0;
    for peer in &peers {
        match node.sync_with(peer).await {
            Ok(stats) => {
                let moved = stats.received.added > 0
                    || stats.sent > 0
                    || !stats.received.lost_claims.is_empty();
                if moved || !quiet {
                    println!(
                        "{}",
                        serde_json::json!({ "peer": peer.to_string(), "ok": stats })
                    );
                }
            }
            Err(e) => {
                failed += 1;
                println!(
                    "{}",
                    serde_json::json!({ "peer": peer.to_string(), "error": e.to_string() })
                );
            }
        }
    }
    Ok(failed)
}

/// `sync_round` every `secs` seconds until Ctrl-C / SIGTERM. A peer that is
/// down is reported and tried again next round.
async fn sync_until_stopped(
    node: &Node,
    store: &Store,
    peer: Option<&PeerSpec>,
    secs: u64,
) -> anyhow::Result<()> {
    let stop = stop_signal();
    tokio::pin!(stop);
    let rounds = async {
        loop {
            sync_round(node, store, peer, true).await?;
            tokio::time::sleep(Duration::from_secs(secs.max(1))).await;
        }
    };
    tokio::select! {
        stopped = &mut stop => stopped,
        failed = rounds => failed,
    }
}

/// Wait for Ctrl-C or, on Unix, SIGTERM — a listener started in the
/// background by a script or a service manager never sees Ctrl-C.
async fn stop_signal() -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate())?;
        tokio::select! {
            r = tokio::signal::ctrl_c() => r?,
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await?;
    Ok(())
}

/// Bring up this replica's network node.
async fn start_node(
    p2p: &rstasks_core::config::P2pConfig,
    node_key: &Path,
    store: Arc<Store>,
    bind: Option<std::net::SocketAddr>,
) -> anyhow::Result<Node> {
    let bind = match (bind, &p2p.bind) {
        (Some(addr), _) => Some(addr),
        (None, Some(addr)) => Some(addr.parse()?),
        (None, None) => None,
    };
    let cfg = NetConfig {
        relay: p2p.relay.parse()?,
        bind,
        token: p2p.token.clone(),
    };
    Ok(Node::spawn(load_or_create_node_key(node_key)?, cfg, store).await?)
}

/// Byte-array DAG fields render as hex for humans (WT-1); `null`s on pre-DAG
/// rows are left untouched.
fn pretty_event(ev: &Event) -> serde_json::Value {
    let mut v = serde_json::to_value(ev).unwrap_or_default();
    for key in ["event_id", "signature", "pubkey"] {
        let bytes = v.get(key).and_then(|b| b.as_array()).and_then(|arr| {
            arr.iter()
                .map(|n| n.as_u64().map(|x| x as u8))
                .collect::<Option<Vec<u8>>>()
        });
        if let Some(bytes) = bytes.filter(|b| !b.is_empty()) {
            v[key] = serde_json::json!(hex::encode(bytes));
        }
    }
    v
}

fn print_task_table(tasks: &[Task]) {
    if tasks.is_empty() {
        println!("(no tasks)");
        return;
    }
    println!("{:<8}  {:<8}  {:<5}  title", "id", "status", "prio");
    for t in tasks {
        println!(
            "{:<8}  {:<8}  {:<5}  {}",
            short_id(&t.id),
            t.status,
            t.priority,
            t.title
        );
    }
}

fn short_id(id: &str) -> &str {
    &id[..8.min(id.len())]
}

fn print_task_result(task: &Task, action: &str, format: ResultFormat) {
    match format {
        ResultFormat::Text => println!("{action} {} -> {}", short_id(&task.id), task.status),
        ResultFormat::Json => println!("{}", serde_json::to_string_pretty(task).unwrap()),
    }
}

fn review_relay(relayed_by: Option<String>, relay_ref: Option<String>) -> Option<ReviewRelay> {
    relayed_by.map(|by| ReviewRelay {
        by,
        reference: relay_ref.unwrap_or_default(),
    })
}

fn print_relay(relay: Option<ReviewRelay>, format: ResultFormat) {
    if let (Some(relay), ResultFormat::Text) = (relay, format) {
        println!("relayed by {}: {}", relay.by, relay.reference);
    }
}

async fn heartbeat_once(store: &Store, actor_id: &str, ttl: Duration) -> anyhow::Result<()> {
    let claims = store.heartbeat_claims(actor_id, ttl).await?;
    if claims.is_empty() {
        println!("no live claims for {}", short_id(actor_id));
    }
    for claim in claims {
        println!(
            "renewed {} until {}",
            short_id(&claim.task_id),
            claim.expires_at
        );
    }
    Ok(())
}

async fn heartbeat_until_stopped(
    store: &Store,
    actor_id: &str,
    ttl: Duration,
    secs: u64,
) -> anyhow::Result<()> {
    let stop = stop_signal();
    tokio::pin!(stop);
    let rounds = async {
        loop {
            heartbeat_once(store, actor_id, ttl).await?;
            tokio::time::sleep(Duration::from_secs(secs)).await;
        }
    };
    tokio::select! {
        stopped = &mut stop => stopped,
        failed = rounds => failed,
    }
}

fn parse_duration(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    let suffix_at = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, suffix) = text.split_at(suffix_at);
    let value = number
        .parse::<u64>()
        .map_err(|_| format!("invalid duration: {text}"))?;
    let multiplier = match suffix {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86400,
        _ => {
            return Err(format!(
                "invalid duration suffix in {text}; use s, m, h or d"
            ))
        }
    };
    value
        .checked_mul(multiplier)
        .map(Duration::from_secs)
        .ok_or_else(|| format!("duration is too large: {text}"))
}

fn print_board(board: &[BoardColumn]) {
    for column in board {
        println!("\n== {} ({}) ==", column.status, column.tasks.len());
        if column.tasks.is_empty() {
            println!("(no tasks)");
        }
        for task in &column.tasks {
            print_board_task(task);
        }
    }
}

fn print_board_task(row: &BoardTask) {
    println!(
        "{:<8}  {:<8}  {:<5}  {}",
        short_id(&row.task.id),
        row.task.status,
        row.task.priority,
        row.task.title
    );
    if let (Some(claim), Some(holder)) = (&row.claim, &row.claim_holder) {
        println!(
            "  holder {} ({:?}, {}) · expires {}",
            holder.name,
            holder.kind,
            short_id(&holder.id),
            claim.expires_at
        );
    }
    if let (Some(claim), Some(holder)) = (&row.expired_claim, &row.expired_holder) {
        println!(
            "  expired at {} · holder {} ({:?}, {})",
            claim.expires_at,
            holder.name,
            holder.kind,
            short_id(&holder.id)
        );
    }
    println!("  last event {} ago", format_age(row.last_event_at));
    if let Some(note) = &row.note {
        println!(
            "  note {} ago by {}: {}",
            format_age(note.at),
            note.by_name,
            note.text
        );
        if !note.refs.is_empty() {
            println!("    refs: {}", note.refs.join(", "));
        }
    }
}

fn format_age(at: DateTime<Utc>) -> String {
    let seconds = Utc::now().signed_duration_since(at).num_seconds().max(0);
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86400 {
        format!("{:.1}h", seconds as f64 / 3600.0)
    } else {
        format!("{:.1}d", seconds as f64 / 86400.0)
    }
}
