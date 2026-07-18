//! Client for a local llama.cpp / Ollama-compatible server (OpenAI wire
//! format on localhost, no API key). Everything stays on the machine.

use super::{base_url, ChatTurn};
use crate::error::{Error, Result};
use serde_json::{json, Value};
use std::time::Duration;

pub struct LocalProvider {
    http: reqwest::Client,
    url: String,
    model: String,
}

impl LocalProvider {
    pub fn new(url: &str, model: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(120))
                .build()
                .expect("reqwest client"),
            url: base_url(url),
            model: if model.is_empty() { "default".into() } else { model.to_string() },
        }
    }

    pub async fn complete(&self, system: &str, turns: &[ChatTurn]) -> Result<String> {
        let mut messages = vec![json!({ "role": "system", "content": system })];
        messages.extend(turns.iter().map(|t| {
            json!({
                "role": if t.role == "assistant" { "assistant" } else { "user" },
                "content": t.content,
            })
        }));
        let resp = self
            .http
            .post(format!("{}/v1/chat/completions", self.url))
            .json(&json!({ "model": self.model, "messages": messages }))
            .send()
            .await?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            return Err(Error::Provider(format!("local model server returned {status}")));
        }
        let text = body["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| Error::Provider("no message content from local model".into()))?;
        Ok(text.to_string())
    }
}
