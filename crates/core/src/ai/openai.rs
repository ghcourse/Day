//! OpenAI-compatible `/v1/chat/completions` client for private gateways.

use super::{base_url, ChatTurn};
use crate::error::{Error, Result};
use serde_json::{json, Value};
use std::time::Duration;

pub struct OpenAiProvider {
    http: reqwest::Client,
    url: String,
    api_key: String,
    model: String,
}

impl OpenAiProvider {
    pub fn new(url: &str, api_key: &str, model: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .expect("reqwest client"),
            url: base_url(url),
            api_key: api_key.to_string(),
            model: if model.is_empty() { "gpt-4o".into() } else { model.to_string() },
        }
    }

    pub fn request_body(&self, system: &str, turns: &[ChatTurn]) -> Value {
        let mut messages = vec![json!({ "role": "system", "content": system })];
        messages.extend(turns.iter().map(|t| {
            json!({
                "role": if t.role == "assistant" { "assistant" } else { "user" },
                "content": t.content,
            })
        }));
        json!({ "model": self.model, "messages": messages })
    }

    pub async fn complete(&self, system: &str, turns: &[ChatTurn]) -> Result<String> {
        let resp = self
            .http
            .post(format!("{}/v1/chat/completions", self.url))
            .bearer_auth(&self.api_key)
            .json(&self.request_body(system, turns))
            .send()
            .await?;

        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            let msg = body["error"]["message"].as_str().unwrap_or("request failed");
            return Err(Error::Provider(format!("{status}: {msg}")));
        }
        let text = body["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| Error::Provider("no message content in response".into()))?;
        Ok(text.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_body_shape_matches_chat_completions() {
        let p = OpenAiProvider::new("https://gw.internal/v1", "sk-x", "");
        let body = p.request_body(
            "sys",
            &[ChatTurn { role: "assistant".into(), content: "prev".into() }],
        );
        assert_eq!(body["model"], "gpt-4o");
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(p.url, "https://gw.internal");
    }
}
