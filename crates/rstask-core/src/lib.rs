//! rstasks-core — the single writer behind every RsTasks interface.
//!
//! One core, one SQLite database. CLI/TUI/Web/MCP are thin shells over
//! [`Store`]; no interface owns data.

pub mod config;
pub mod error;
pub mod event;
mod keys;
pub mod models;
#[cfg(feature = "net")]
pub mod net;
pub mod store;
pub mod sync;

pub use config::Config;
pub use error::{ConfigError, Error, Result};
pub use event::{EventId, Signable, StoredEvent};
pub use models::{
    Actor, ActorKind, ActorRequest, Approved, BoardColumn, BoardTask, Claim, Event, Module, Peer,
    ProgressNote, Rejected, ReleaseReason, ReviewRelay, Role, Roles, Submission, Submitted, Task,
    TaskDetail, TaskStatus,
};
pub use store::Store;
pub use sync::{Bucket, LostClaim, Merge, SyncBundle};
