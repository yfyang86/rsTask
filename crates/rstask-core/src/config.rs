//! Layered configuration: defaults → config.toml → environment → CLI overrides.
//!
//! Environment variables use the `RSTASK_` prefix, e.g. `RSTASK_SERVER_PORT`,
//! `RSTASK_STORAGE_DB_PATH`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{ConfigError, Result};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub server: ServerConfig,
    pub auth: AuthConfig,
    pub storage: StorageConfig,
    pub claims: ClaimConfig,
    pub p2p: P2pConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerConfig {
    pub port: u16,
    pub cors_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    /// `offline` (default) or `oidc`.
    pub mode: String,
    /// `ed25519` (default); RSA only for legacy consumers.
    pub key_algorithm: String,
    /// Directory of actor secret keys, one `<actor id>.key` each (PRD-v3 R1).
    /// Default: `keys/` beside the database. Point each agent at a directory
    /// holding only its own key.
    pub key_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageConfig {
    pub db_path: PathBuf,
    pub markdown_root: PathBuf,
    pub attachment_root: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaimConfig {
    /// Default claim/renewal lifetime in seconds for CLI and MCP operations.
    pub default_ttl_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct P2pConfig {
    /// Reserved: the `rstasks p2p` commands are the switch.
    pub enabled: bool,
    pub transport: String,
    /// `default` (n0 public relays), `disabled` (direct only), or a relay URL.
    pub relay: String,
    /// Shared workspace token; prefer env `RSTASK_P2P_TOKEN`. Never logged.
    pub token: String,
    /// Fixed UDP socket for `p2p listen`, e.g. `0.0.0.0:7701`.
    pub bind: Option<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 7700,
            cors_origins: vec!["http://localhost:3000".into()],
        }
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            mode: "offline".into(),
            key_algorithm: "ed25519".into(),
            key_dir: None,
        }
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            db_path: PathBuf::from(".rstask/rstask.sqlite"),
            markdown_root: PathBuf::from(".rstask/content"),
            attachment_root: PathBuf::from(".rstask/attachments"),
        }
    }
}

impl Default for ClaimConfig {
    fn default() -> Self {
        Self {
            default_ttl_secs: 900,
        }
    }
}

impl Default for P2pConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            transport: "quic".into(),
            relay: "default".into(),
            token: String::new(),
            bind: None,
        }
    }
}

impl Config {
    /// Load configuration with the layering `defaults → file → env`.
    ///
    /// `path` defaults to `./config.toml`; a missing file is not an error.
    /// CLI flags should be applied by callers after this returns.
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let mut cfg = Config::default();

        let path = path
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("config.toml"));
        if path.exists() {
            let text = std::fs::read_to_string(&path).map_err(|source| ConfigError::Io {
                path: path.display().to_string(),
                source,
            })?;
            cfg = toml::from_str(&text).map_err(ConfigError::Parse)?;
        }

        cfg.apply_env();
        Ok(cfg)
    }

    fn apply_env(&mut self) {
        if let Ok(v) = std::env::var("RSTASK_SERVER_PORT") {
            if let Ok(port) = v.parse() {
                self.server.port = port;
            }
        }
        if let Ok(v) = std::env::var("RSTASK_P2P_TOKEN") {
            self.p2p.token = v;
        }
        if let Ok(v) = std::env::var("RSTASK_P2P_RELAY") {
            self.p2p.relay = v;
        }
        if let Ok(v) = std::env::var("RSTASK_P2P_BIND") {
            self.p2p.bind = Some(v);
        }
        if let Ok(v) = std::env::var("RSTASK_AUTH_KEY_DIR") {
            self.auth.key_dir = Some(PathBuf::from(v));
        }
        if let Ok(v) = std::env::var("RSTASK_SERVER_CORS_ORIGINS") {
            self.server.cors_origins = v.split(',').map(str::trim).map(String::from).collect();
        }
        if let Ok(v) = std::env::var("RSTASK_AUTH_MODE") {
            self.auth.mode = v;
        }
        if let Ok(v) = std::env::var("RSTASK_STORAGE_DB_PATH") {
            self.storage.db_path = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("RSTASK_STORAGE_MARKDOWN_ROOT") {
            self.storage.markdown_root = PathBuf::from(v);
        }
        if let Ok(v) = std::env::var("RSTASK_CLAIM_TTL_SECS") {
            if let Ok(ttl) = v.parse() {
                self.claims.default_ttl_secs = ttl;
            }
        }
        if let Ok(v) = std::env::var("RSTASK_P2P_ENABLED") {
            self.p2p.enabled = matches!(v.as_str(), "1" | "true" | "yes");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The env-layer tests mutate process env; serialize them so parallel
    /// tests never observe each other's `RSTASK_*` variables.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn defaults_match_spec() {
        let _g = ENV_LOCK.lock().unwrap();
        let cfg = Config::default();
        assert_eq!(cfg.server.port, 7700);
        assert_eq!(cfg.auth.mode, "offline");
        assert_eq!(cfg.auth.key_algorithm, "ed25519");
        assert_eq!(cfg.storage.db_path, PathBuf::from(".rstask/rstask.sqlite"));
        assert_eq!(cfg.claims.default_ttl_secs, 900);
        assert!(!cfg.p2p.enabled);
        assert_eq!(cfg.p2p.transport, "quic");
    }

    #[test]
    fn file_layer_overrides_defaults() {
        let _g = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("rstask-cfg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            "[server]\nport = 8800\n[claims]\ndefault_ttl_secs = 7200\n",
        )
        .unwrap();

        let cfg = Config::load(Some(&path)).unwrap();
        assert_eq!(cfg.server.port, 8800);
        assert_eq!(cfg.claims.default_ttl_secs, 7200);
        assert_eq!(cfg.auth.mode, "offline");
    }

    #[test]
    fn env_beats_file() {
        let _g = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("rstask-cfg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "[server]\nport = 8800\n").unwrap();

        // SAFETY: access is serialized by ENV_LOCK; env is unset at the end.
        unsafe {
            std::env::set_var("RSTASK_SERVER_PORT", "9900");
            std::env::set_var("RSTASK_CLAIM_TTL_SECS", "10800");
        }
        let cfg = Config::load(Some(&path)).unwrap();
        unsafe {
            std::env::remove_var("RSTASK_SERVER_PORT");
            std::env::remove_var("RSTASK_CLAIM_TTL_SECS");
        }
        assert_eq!(cfg.server.port, 9900);
        assert_eq!(cfg.claims.default_ttl_secs, 10800);
    }
}
