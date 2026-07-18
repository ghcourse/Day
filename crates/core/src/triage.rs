//! Inbox triage: classify incoming mail into "needs reply", "turned into
//! task" or "FYI", and detect notification/alert mail. Deterministic and
//! fully local; a configured language model only ever refines wording, never
//! the classification a user's data depends on.

use crate::models::{Email, TriageTag};

const NOTIFICATION_SENDERS: &[&str] = &[
    "no-reply", "noreply", "notifications@", "hello@", "billing@", "alerts@",
    "digest@", "newsletter@", "updates@", "info@",
];

const NEEDS_REPLY_CUES: &[&str] = &[
    "can we", "can you", "could you", "would you", "any chance", "let me know",
    "did the", "are you free", "thoughts on", "what do you think", "?",
];

const TASK_CUES: &[&str] = &[
    "reminder", "following up", "follow up", "overdue", "invoice", "approve",
    "deadline", "due ", "expires", "action required",
];

const FYI_CUES: &[&str] = &[
    "trial expires", "trial ends", "upgrade now", "unsubscribe", "receipt",
    "your order", "auto-renew", "renewal notice", "digest", "newsletter",
    "security alert",
];

pub fn is_notification(e: &Email) -> bool {
    let from = e.from_email.to_lowercase();
    let text = format!("{} {}", e.subject, e.body).to_lowercase();
    NOTIFICATION_SENDERS.iter().any(|s| from.contains(s))
        || FYI_CUES.iter().any(|c| text.contains(c))
}

pub fn classify(e: &Email) -> TriageTag {
    let text = format!("{} {}", e.subject, e.body).to_lowercase();
    if is_notification(e) {
        return TriageTag::Fyi;
    }
    if TASK_CUES.iter().any(|c| text.contains(c)) {
        return TriageTag::TurnedIntoTask;
    }
    if NEEDS_REPLY_CUES.iter().any(|c| text.contains(c)) {
        return TriageTag::NeedsReply;
    }
    TriageTag::None
}

pub struct TriageSummary {
    pub needs_reply: usize,
    pub turned_into_tasks: usize,
    pub fyi: usize,
    pub unread: usize,
}

pub fn summarize(emails: &[Email]) -> TriageSummary {
    TriageSummary {
        needs_reply: emails.iter().filter(|e| e.tag == TriageTag::NeedsReply).count(),
        turned_into_tasks: emails.iter().filter(|e| e.tag == TriageTag::TurnedIntoTask).count(),
        fyi: emails.iter().filter(|e| e.tag == TriageTag::Fyi).count(),
        unread: emails.iter().filter(|e| e.unread).count(),
    }
}

/// First name from a "First Last" display name.
pub fn first_name(full: &str) -> &str {
    full.split_whitespace().next().unwrap_or(full)
}

/// Template reply used when no language model is configured. Grounded in the
/// message itself so it reads specific rather than canned.
pub fn template_reply(e: &Email, my_name: &str) -> String {
    let to = first_name(&e.from_name);
    let me = first_name(my_name);
    match e.tag {
        TriageTag::Fyi => format!(
            "(No reply needed — this is a notification. I can turn \u{201c}{}\u{201d} into a task if you'd like to act on it.)",
            e.subject
        ),
        TriageTag::TurnedIntoTask => format!(
            "Hi {to},\n\nThanks for the nudge — this is on my list and I've flagged it this morning. I'll confirm as soon as it's moved.\n\n{me}"
        ),
        _ => format!(
            "Hi {to},\n\nThanks for your note on \u{201c}{}\u{201d} — I've read it and will come back to you with specifics shortly. If it's time-sensitive, grab any slot on my calendar.\n\n{me}",
            e.subject
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn mail(from_email: &str, subject: &str, body: &str) -> Email {
        Email {
            id: "1".into(),
            from_name: "Test Person".into(),
            from_email: from_email.into(),
            subject: subject.into(),
            snippet: String::new(),
            body: body.into(),
            received_at: Utc::now(),
            unread: true,
            tag: TriageTag::None,
            draft: None,
            archived: false,
        }
    }

    #[test]
    fn classifies_notifications_as_fyi() {
        let e = mail("hello@kitelabs.dev", "Your workspace trial ends soon", "Your team trial expires in 3 days. Upgrade now.");
        assert_eq!(classify(&e), TriageTag::Fyi);
        assert!(is_notification(&e));
    }

    #[test]
    fn classifies_reminders_as_tasks() {
        let e = mail("marcus@webbdesign.io", "Invoice #2214 — gentle reminder", "Following up on the March invoice.");
        assert_eq!(classify(&e), TriageTag::TurnedIntoTask);
    }

    #[test]
    fn classifies_questions_as_needs_reply() {
        let e = mail("priya@northbeam.co", "Re: Design review agenda", "Can we add 10 minutes for the mobile flows?");
        assert_eq!(classify(&e), TriageTag::NeedsReply);
    }

    #[test]
    fn plain_mail_is_untagged() {
        let e = mail("lena@northbeam.co", "V2 attached", "Incorporated most of your notes. No rush.");
        assert_eq!(classify(&e), TriageTag::None);
    }

    #[test]
    fn template_reply_is_personalized() {
        let mut e = mail("priya@northbeam.co", "Design review", "Can we talk?");
        e.from_name = "Priya Sharma".into();
        e.tag = TriageTag::NeedsReply;
        let r = template_reply(&e, "Maya Chen");
        assert!(r.starts_with("Hi Priya"));
        assert!(r.ends_with("Maya"));
    }
}
