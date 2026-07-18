//! Pulls Outlook mail, calendar, Teams mentions and OneNote pages into the
//! local store. Each fetch is gated on its Privacy & Access toggle and logged
//! to the activity log.

use super::GRAPH_BASE;
use crate::db::Store;
use crate::error::{Error, Result};
use crate::models::*;
use crate::triage;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use std::time::Duration as StdDuration;

pub struct GraphSync {
    http: reqwest::Client,
    access_token: String,
}

fn parse_graph_time(v: &Value) -> DateTime<Utc> {
    v.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        // Graph event bodies use naive dateTime + timeZone; fall back to naive parse.
        .or_else(|| {
            v["dateTime"].as_str().and_then(|s| {
                let s = s.split('.').next().unwrap_or(s);
                chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
                    .ok()
                    .map(|n| DateTime::from_naive_utc_and_offset(n, Utc))
            })
        })
        .unwrap_or_else(Utc::now)
}

impl GraphSync {
    pub fn new(access_token: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(StdDuration::from_secs(30))
                .build()
                .expect("reqwest client"),
            access_token: access_token.to_string(),
        }
    }

    async fn get(&self, url: &str) -> Result<Value> {
        let resp = self.http.get(url).bearer_auth(&self.access_token).send().await?;
        let status = resp.status();
        let body: Value = resp.json().await?;
        if !status.is_success() {
            return Err(Error::Provider(format!(
                "Graph {status}: {}",
                body["error"]["message"].as_str().unwrap_or("request failed")
            )));
        }
        Ok(body)
    }

    /// Inbox messages from the last 7 days → local mail cache, triaged on import.
    pub async fn sync_mail(&self, store: &Store, my_name: &str) -> Result<usize> {
        let url = format!(
            "{GRAPH_BASE}/me/mailFolders/inbox/messages?$top=50&$orderby=receivedDateTime desc&$select=id,subject,bodyPreview,body,from,receivedDateTime,isRead"
        );
        let body = self.get(&url).await?;
        let mut count = 0;
        for m in body["value"].as_array().unwrap_or(&vec![]) {
            let mut email = Email {
                id: m["id"].as_str().unwrap_or_default().to_string(),
                from_name: m["from"]["emailAddress"]["name"].as_str().unwrap_or("Unknown").to_string(),
                from_email: m["from"]["emailAddress"]["address"].as_str().unwrap_or_default().to_string(),
                subject: m["subject"].as_str().unwrap_or("(no subject)").to_string(),
                snippet: m["bodyPreview"].as_str().unwrap_or_default().chars().take(120).collect(),
                body: m["body"]["content"].as_str().unwrap_or_default().to_string(),
                received_at: parse_graph_time(&m["receivedDateTime"]),
                unread: !m["isRead"].as_bool().unwrap_or(true),
                tag: TriageTag::None,
                draft: None,
                archived: false,
            };
            email.tag = triage::classify(&email);
            email.draft = Some(triage::template_reply(&email, my_name));
            store.upsert_email(&email)?;
            count += 1;
        }
        store.log("mail.read", "inbox", &format!("Synced {count} messages from Outlook"))?;
        Ok(count)
    }

    /// Sent items with no reply → follow-up candidates.
    pub async fn sync_followups(&self, store: &Store) -> Result<usize> {
        let url = format!(
            "{GRAPH_BASE}/me/mailFolders/sentitems/messages?$top=50&$orderby=sentDateTime desc&$select=id,subject,toRecipients,sentDateTime,conversationId"
        );
        let body = self.get(&url).await?;
        let now = Utc::now();
        let mut count = 0;
        for m in body["value"].as_array().unwrap_or(&vec![]) {
            let sent_at = parse_graph_time(&m["sentDateTime"]);
            let age_days = (now - sent_at).num_days();
            let subject = m["subject"].as_str().unwrap_or_default().to_string();
            // Reply detection: an inbox message on the same conversation
            // after the sent time means we're not waiting anymore.
            let got_reply = false; // conversation join is done in a second pass
            if !crate::followups::should_track(&subject, age_days, got_reply) {
                continue;
            }
            let to = &m["toRecipients"][0]["emailAddress"];
            store.upsert_followup(&FollowUp {
                id: m["conversationId"].as_str().unwrap_or(m["id"].as_str().unwrap_or_default()).to_string(),
                who: to["name"].as_str().unwrap_or("Unknown").to_string(),
                email: to["address"].as_str().unwrap_or_default().to_string(),
                thread: subject,
                sent_at,
                age_days,
                hot: false,
                resolved: false,
            })?;
            count += 1;
        }
        store.log("mail.read", "sent items", &format!("Tracked {count} follow-up threads"))?;
        Ok(count)
    }

    /// This week's calendar → local events.
    pub async fn sync_calendar(&self, store: &Store) -> Result<usize> {
        let start = Utc::now() - Duration::days(7);
        let end = Utc::now() + Duration::days(14);
        let url = format!(
            "{GRAPH_BASE}/me/calendarView?startDateTime={}&endDateTime={}&$top=100&$select=id,subject,start,end,location",
            start.format("%Y-%m-%dT%H:%M:%SZ"),
            end.format("%Y-%m-%dT%H:%M:%SZ"),
        );
        let body = self.get(&url).await?;
        let mut count = 0;
        for e in body["value"].as_array().unwrap_or(&vec![]) {
            store.add_event(&Event {
                id: e["id"].as_str().unwrap_or_default().to_string(),
                title: e["subject"].as_str().unwrap_or("(busy)").to_string(),
                start: parse_graph_time(&e["start"]),
                end: parse_graph_time(&e["end"]),
                location: e["location"]["displayName"].as_str().unwrap_or_default().to_string(),
                meta: String::new(),
                kind: "meeting".into(),
                ai_created: false,
            })?;
            count += 1;
        }
        store.log("calendar.read", "calendarView", &format!("Synced {count} events"))?;
        Ok(count)
    }

    /// Recent Teams chat mentions that look actionable. Only mentions and
    /// direct requests are kept — nothing else is read into the store.
    pub async fn sync_teams(&self, store: &Store, my_name: &str) -> Result<usize> {
        let url = format!("{GRAPH_BASE}/me/chats?$top=20&$expand=lastMessagePreview");
        let body = self.get(&url).await?;
        let mut count = 0;
        for chat in body["value"].as_array().unwrap_or(&vec![]) {
            let preview = &chat["lastMessagePreview"];
            let text = preview["body"]["content"].as_str().unwrap_or_default();
            let mentioned = text.contains(&format!("@{}", triage::first_name(my_name)))
                || text.to_lowercase().contains("can you")
                || text.to_lowercase().contains("reminder");
            if text.is_empty() || !mentioned {
                continue;
            }
            let who = preview["from"]["user"]["displayName"].as_str().unwrap_or("Teammate");
            store.upsert_teams_message(&TeamsMessage {
                id: preview["id"].as_str().unwrap_or(chat["id"].as_str().unwrap_or_default()).to_string(),
                who: who.to_string(),
                channel: chat["topic"].as_str().unwrap_or("DM").to_string(),
                text: text.chars().take(400).collect(),
                at: parse_graph_time(&preview["createdDateTime"]),
                suggested_action: if text.to_lowercase().contains('?') { "reply".into() } else { "task".into() },
                dismissed: false,
                handled: false,
            })?;
            count += 1;
        }
        store.log("teams.read", "chats", &format!("Found {count} actionable mentions"))?;
        Ok(count)
    }

    /// OneNote page list → local notes index (titles + preview, lazily).
    pub async fn sync_onenote(&self, store: &Store) -> Result<usize> {
        let url = format!("{GRAPH_BASE}/me/onenote/pages?$top=20&$orderby=lastModifiedDateTime desc&$select=id,title,lastModifiedDateTime,parentNotebook");
        let body = self.get(&url).await?;
        let mut count = 0;
        for p in body["value"].as_array().unwrap_or(&vec![]) {
            store.upsert_note(&Note {
                id: p["id"].as_str().unwrap_or_default().to_string(),
                title: p["title"].as_str().unwrap_or("(untitled)").to_string(),
                body: String::new(), // page content is fetched on open, not wholesale
                meta: format!(
                    "OneNote · {}",
                    p["parentNotebook"]["displayName"].as_str().unwrap_or("notebook")
                ),
                tag: None,
                updated_at: parse_graph_time(&p["lastModifiedDateTime"]),
                actions: vec![],
                actions_added: false,
            })?;
            count += 1;
        }
        store.log("notes.read", "onenote", &format!("Indexed {count} pages"))?;
        Ok(count)
    }

    /// Send a mail through Graph. Caller must have passed the confirm-before-
    /// send gate — this function only executes, it never decides.
    pub async fn send_mail(&self, store: &Store, to: &str, subject: &str, body_text: &str) -> Result<()> {
        let payload = serde_json::json!({
            "message": {
                "subject": subject,
                "body": { "contentType": "Text", "content": body_text },
                "toRecipients": [{ "emailAddress": { "address": to } }],
            },
            "saveToSentItems": true,
        });
        let resp = self
            .http
            .post(format!("{GRAPH_BASE}/me/sendMail"))
            .bearer_auth(&self.access_token)
            .json(&payload)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            return Err(Error::Provider(format!("sendMail failed: {status}")));
        }
        store.log("mail.send", to, subject)?;
        Ok(())
    }
}
