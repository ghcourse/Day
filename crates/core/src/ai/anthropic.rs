//! Anthropic-compatible `/v1/messages` client for private gateways.

use super::{base_url, ChatTurn};
use crate::error::{Error, Result};
use serde_json::{json, Value};
use std::time::Duration;

const MAX_TOKENS: u32 = 1024;
const ANTHROPIC_VERSION: &str = "2023-06-01";

pub struct AnthropicProvider {
    http: reqwest::Client,
    url: String,
    api_key: String,
    model: String,
}

impl AnthropicProvider {
    pub fn new(url: &str, api_key: &str, model: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .expect("reqwest client"),
            url: base_url(url),
            api_key: api_key.to_string(),
            model: if model.is_empty() { "claude-sonnet-4-5".into() } else { model.to_string() },
        }
    }

    pub fn request_body(&self, system: &str, turns: &[ChatTurn]) -> Value {
        json!({
            "model": self.model,
            "max_tokens": MAX_TOKENS,
            "system": system,
            "messages": turns.iter().map(|t| json!({
                "role": if t.role == "assistant" { "assistant" } else { "user" },
                "content": t.content,
            })).collect::<Vec<_>>(),
        })
    }

    pub async fn complete(&self, system: &str, turns: &[ChatTurn]) -> Result<String> {
        let resp = self
            .http
            .post(format!("{}/v1/messages", self.url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&self.request_body(system, turns))
            .send()
            .await?;

        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            let msg = body["error"]["message"].as_str().unwrap_or("request failed");
            return Err(Error::Provider(format!("{status}: {msg}")));
        }
        let text = body["content"]
            .as_array()
            .and_then(|blocks| {
                blocks
                    .iter()
                    .find(|b| b["type"] == "text")
                    .and_then(|b| b["text"].as_str())
            })
            .ok_or_else(|| Error::Provider("no text block in response".into()))?;
        Ok(text.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_body_shape_matches_messages_api() {
        let p = AnthropicProvider::new("https://gw.internal/v1/messages", "sk-x", "claude-sonnet-4-5");
        let body = p.request_body(
            "sys",
            &[ChatTurn { role: "user".into(), content: "hi".into() }],
        );
        assert_eq!(body["model"], "claude-sonnet-4-5");
        assert_eq!(body["system"], "sys");
        assert_eq!(body["messages"][0]["role"], "user");
        assert_eq!(body["messages"][0]["content"], "hi");
        assert_eq!(p.url, "https://gw.internal");
    }
}
