//! AI provider abstraction. Three providers, one contract:
//!
//! * **Local** — a llama.cpp / Ollama-compatible server on localhost (or the
//!   built-in deterministic assistant when none is configured). Fully offline.
//! * **Claude** — a private Anthropic-compatible `/v1/messages` gateway.
//! * **OpenAI** — a private OpenAI-compatible `/v1/chat/completions` gateway.
//!
//! Remote providers only ever see the text of a single request — never the
//! mailbox, calendar or file index wholesale — and are hard-blocked when the
//! "offline only" security option is on.

mod anthropic;
mod local;
mod openai;

pub use anthropic::AnthropicProvider;
pub use local::LocalProvider;
pub use openai::OpenAiProvider;

use crate::error::{Error, Result};
use crate::models::{ProviderConfig, ProviderKind, SecurityOptions};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatTurn {
    /// "user" | "assistant"
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionTest {
    pub ok: bool,
    pub message: String,
    pub latency_ms: u128,
}

pub enum Provider {
    /// No model server at all — the deterministic assistant answers.
    Builtin,
    Local(LocalProvider),
    Anthropic(AnthropicProvider),
    OpenAi(OpenAiProvider),
}

impl Provider {
    /// Build the active provider from settings. `api_key` comes from the
    /// keychain and is only needed for remote providers.
    pub fn from_config(
        cfg: &ProviderConfig,
        security: &SecurityOptions,
        api_key: Option<String>,
    ) -> Result<Self> {
        match cfg.kind {
            ProviderKind::Local => {
                if cfg.local_url.trim().is_empty() {
                    Ok(Provider::Builtin)
                } else {
                    Ok(Provider::Local(LocalProvider::new(&cfg.local_url, &cfg.model)))
                }
            }
            ProviderKind::Claude => {
                if security.offline_only {
                    return Err(Error::OfflineOnly);
                }
                let key = api_key.ok_or_else(|| Error::Provider("API key not set".into()))?;
                Ok(Provider::Anthropic(AnthropicProvider::new(&cfg.url, &key, &cfg.model)))
            }
            ProviderKind::Openai => {
                if security.offline_only {
                    return Err(Error::OfflineOnly);
                }
                let key = api_key.ok_or_else(|| Error::Provider("API key not set".into()))?;
                Ok(Provider::OpenAi(OpenAiProvider::new(&cfg.url, &key, &cfg.model)))
            }
        }
    }

    pub fn is_builtin(&self) -> bool {
        matches!(self, Provider::Builtin)
    }

    pub async fn complete(&self, system: &str, turns: &[ChatTurn]) -> Result<String> {
        match self {
            Provider::Builtin => Err(Error::Provider(
                "builtin assistant answers without a model call".into(),
            )),
            Provider::Local(p) => p.complete(system, turns).await,
            Provider::Anthropic(p) => p.complete(system, turns).await,
            Provider::OpenAi(p) => p.complete(system, turns).await,
        }
    }

    pub async fn test_connection(&self) -> ConnectionTest {
        let started = std::time::Instant::now();
        let probe = [ChatTurn { role: "user".into(), content: "Reply with the single word: ok".into() }];
        let result = match self {
            Provider::Builtin => {
                return ConnectionTest {
                    ok: true,
                    message: "Local model active · no network required".into(),
                    latency_ms: 0,
                }
            }
            _ => self.complete("You are a connectivity probe.", &probe).await,
        };
        let latency_ms = started.elapsed().as_millis();
        match result {
            Ok(_) => ConnectionTest {
                ok: true,
                message: format!("✓ Connected — model responded in {latency_ms} ms"),
                latency_ms,
            },
            Err(e) => ConnectionTest {
                ok: false,
                message: format!("✕ Could not reach endpoint — {e}"),
                latency_ms,
            },
        }
    }
}

/// Normalize a user-supplied base URL: trim trailing slashes and any
/// accidentally pasted full path.
pub(crate) fn base_url(url: &str) -> String {
    let mut u = url.trim().trim_end_matches('/').to_string();
    for suffix in ["/v1/messages", "/v1/chat/completions", "/v1"] {
        if let Some(stripped) = u.strip_suffix(suffix) {
            u = stripped.to_string();
            break;
        }
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_normalizes_pasted_paths() {
        assert_eq!(base_url("https://gw.internal/v1/messages"), "https://gw.internal");
        assert_eq!(base_url("https://gw.internal/v1/chat/completions/"), "https://gw.internal");
        assert_eq!(base_url("https://gw.internal/"), "https://gw.internal");
        assert_eq!(base_url("https://gw.internal"), "https://gw.internal");
    }

    #[test]
    fn offline_only_blocks_remote_providers() {
        let cfg = ProviderConfig {
            kind: ProviderKind::Claude,
            url: "https://gw.internal".into(),
            model: "claude-sonnet-4-5".into(),
            local_url: String::new(),
        };
        let sec = SecurityOptions { offline_only: true, ..Default::default() };
        match Provider::from_config(&cfg, &sec, Some("sk-test".into())) {
            Err(Error::OfflineOnly) => {}
            other => panic!("expected OfflineOnly, got {:?}", other.map(|_| ()).err()),
        }
    }

    #[test]
    fn local_without_server_is_builtin() {
        let cfg = ProviderConfig::default();
        let sec = SecurityOptions::default();
        let p = Provider::from_config(&cfg, &sec, None).unwrap();
        assert!(p.is_builtin());
    }
}
