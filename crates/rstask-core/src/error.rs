//! Error type shared by all interfaces.

use chrono::{DateTime, Utc};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("task not found: {0}")]
    TaskNotFound(String),

    #[error("task id prefix must contain at least 8 hexadecimal characters: {0}")]
    TaskIdTooShort(String),

    #[error("task id prefix is ambiguous: {0}; use more characters")]
    AmbiguousTaskId(String),

    #[error("actor not found: {0}")]
    ActorNotFound(String),

    #[error(
        "task {task} is already claimed by {actor_name} ({actor_kind}, {actor}); retry with that actor if you intended that identity"
    )]
    ClaimConflict {
        task: String,
        actor: String,
        actor_name: String,
        actor_kind: String,
    },

    #[error("invalid workflow transition: {from} --{via}--> {to} (task {task})")]
    InvalidTransition {
        task: String,
        from: String,
        via: String,
        to: String,
    },

    #[error("actor {actor} is not permitted to {action}")]
    NotPermitted { actor: String, action: String },

    #[error("task {task} is blocked until these are done: {by}")]
    Blocked { task: String, by: String },

    #[error("task {task} cannot wait on {by}: that would be a cycle")]
    DependencyCycle { task: String, by: String },

    #[error(
        "claim for task {task} held by {actor_name} ({actor}) expired at {expired_at}; re-claim with that actor and retry the command"
    )]
    ClaimExpired {
        task: String,
        actor: String,
        actor_name: String,
        expired_at: DateTime<Utc>,
    },

    #[error("invalid relayed review: {0}")]
    InvalidRelay(String),

    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error(transparent)]
    Config(#[from] ConfigError),

    #[error("invalid event {id}: {reason}")]
    InvalidEvent { id: String, reason: String },

    #[error("no signing key for actor {0} in this key directory")]
    NoSigningKey(String),

    #[error("invalid actor request: {0}")]
    InvalidRequest(String),

    #[error("key does not belong to actor {0}")]
    KeyMismatch(String),

    #[error(
        "task {task} was resubmitted: you reviewed {reviewed}, the current submission is {current}"
    )]
    StaleApproval {
        task: String,
        reviewed: String,
        current: String,
    },

    #[error("network: {0}")]
    Net(String),

    #[error("invalid sync bundle: {0}")]
    InvalidBundle(String),
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },

    #[error("invalid config TOML: {0}")]
    Parse(#[from] toml::de::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
