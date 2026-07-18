//! OAuth 2.0 device-code flow for Microsoft identity platform.

use crate::error::{Error, Result};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;

const AUTH_BASE: &str = "https://login.microsoftonline.com/common/oauth2/v2.0";

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCodeSession {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default = "default_interval")]
    pub interval: u64,
    #[serde(default)]
    pub message: String,
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Clone)]
pub struct TokenSet {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: u64,
}

pub struct GraphAuth {
    http: reqwest::Client,
    client_id: String,
}

impl GraphAuth {
    pub fn new(client_id: &str) -> Result<Self> {
        if client_id.trim().is_empty() {
            return Err(Error::NotConnected(
                "Set your Azure AD application (client) ID in Privacy & Access first".into(),
            ));
        }
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("reqwest client"),
            client_id: client_id.trim().to_string(),
        })
    }

    /// Step 1: obtain a user code the person enters at microsoft.com/devicelogin.
    pub async fn start_device_code(&self, scopes: &[&str]) -> Result<DeviceCodeSession> {
        let resp = self
            .http
            .post(format!("{AUTH_BASE}/devicecode"))
            .form(&[("client_id", self.client_id.as_str()), ("scope", &scopes.join(" "))])
            .send()
            .await?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            return Err(Error::Provider(
                body["error_description"].as_str().unwrap_or("device code request failed").into(),
            ));
        }
        Ok(serde_json::from_value(body)?)
    }

    /// Step 2: poll once. Returns Ok(None) while the user hasn't finished
    /// signing in, Ok(Some(tokens)) on success.
    pub async fn poll_device_code(&self, session: &DeviceCodeSession) -> Result<Option<TokenSet>> {
        let resp = self
            .http
            .post(format!("{AUTH_BASE}/token"))
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", self.client_id.as_str()),
                ("device_code", session.device_code.as_str()),
            ])
            .send()
            .await?;
        let body: Value = resp.json().await?;
        if let Some(err) = body["error"].as_str() {
            return match err {
                "authorization_pending" | "slow_down" => Ok(None),
                _ => Err(Error::Provider(
                    body["error_description"].as_str().unwrap_or(err).into(),
                )),
            };
        }
        Ok(Some(Self::parse_tokens(&body)?))
    }

    /// Exchange a refresh token for a fresh access token.
    pub async fn refresh(&self, refresh_token: &str, scopes: &[&str]) -> Result<TokenSet> {
        let resp = self
            .http
            .post(format!("{AUTH_BASE}/token"))
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", self.client_id.as_str()),
                ("refresh_token", refresh_token),
                ("scope", &scopes.join(" ")),
            ])
            .send()
            .await?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            return Err(Error::NotConnected(
                body["error_description"].as_str().unwrap_or("token refresh failed").into(),
            ));
        }
        Self::parse_tokens(&body)
    }

    fn parse_tokens(body: &Value) -> Result<TokenSet> {
        Ok(TokenSet {
            access_token: body["access_token"]
                .as_str()
                .ok_or_else(|| Error::Provider("no access_token in response".into()))?
                .to_string(),
            refresh_token: body["refresh_token"].as_str().map(String::from),
            expires_in: body["expires_in"].as_u64().unwrap_or(3600),
        })
    }
}
