//! The assistant. Two modes share one grounding snapshot of local data:
//!
//! * **Built-in (default)** — deterministic intent routing that answers
//!   entirely from the snapshot. No model, no network, useful out of the box.
//! * **Model-backed** — when a provider is configured, the snapshot becomes
//!   the system prompt and the model writes the reply. Only the snapshot text
//!   ever leaves the process; classification and actions stay local.

use crate::followups;
use crate::models::*;
use crate::planner::{self, bucket_for, fmt_time};
use crate::triage;
use chrono::NaiveDate;

/// Everything the assistant is allowed to know for one request.
pub struct Snapshot {
    pub user_name: String,
    pub today: NaiveDate,
    pub events_today: Vec<Event>,
    pub tasks: Vec<Task>,
    pub followups: Vec<FollowUp>,
    pub emails: Vec<Email>,
    pub teams_open: usize,
}

impl Snapshot {
    fn first_name(&self) -> &str {
        triage::first_name(&self.user_name)
    }
}

/// A reply plus any side-effect the UI should surface (e.g. a draft to open).
pub struct Reply {
    pub text: String,
    /// "none" | "draft" — lets the UI offer one-click follow-through.
    pub kind: String,
}

impl Reply {
    fn plain(text: String) -> Self {
        Self { text, kind: "none".into() }
    }
    fn draft(text: String) -> Self {
        Self { text, kind: "draft".into() }
    }
}

// ── Intent routing ───────────────────────────────────────────────────────────

pub fn respond(snap: &Snapshot, message: &str) -> Reply {
    let m = message.to_lowercase();

    if (m.contains("nudge") || m.contains("follow"))
        && (m.contains("draft") || m.contains("write") || m.contains("send"))
    {
        return draft_followup(snap, &m);
    }
    if m.contains("plan") && (m.contains("afternoon") || m.contains("day") || m.contains("morning")) {
        return plan_day(snap);
    }
    if m.contains("inbox") || (m.contains("summar") && m.contains("mail")) {
        return summarize_inbox(snap);
    }
    if m.contains("alert") || m.contains("notification") {
        return analyze_alerts(snap);
    }
    if m.contains("agenda") || m.contains("meeting") || m.contains("calendar") || m.contains("schedule") {
        return agenda_reply(snap);
    }
    if m.contains("task") || m.contains("todo") || m.contains("to-do") || m.contains("overdue") {
        return tasks_reply(snap);
    }
    if m.contains("waiting") || m.contains("follow-up") || m.contains("followup") || m.contains("follow up") {
        return followups_reply(snap);
    }
    if m.contains("brief") || m.contains("morning") || m.contains("my day") || m.contains("today") {
        return Reply::plain(planner::briefing(
            snap.first_name(),
            snap.today,
            &snap.events_today,
            &snap.tasks,
            &snap.followups,
        ));
    }
    fallback(snap)
}

fn find_followup<'a>(snap: &'a Snapshot, m: &str) -> Option<&'a FollowUp> {
    snap.followups
        .iter()
        .find(|f| {
            let first = triage::first_name(&f.who).to_lowercase();
            m.contains(&first) || m.contains(&f.who.to_lowercase())
        })
        .or_else(|| snap.followups.iter().filter(|f| f.hot).max_by_key(|f| f.age_days))
        .or_else(|| snap.followups.iter().max_by_key(|f| f.age_days))
}

fn draft_followup(snap: &Snapshot, m: &str) -> Reply {
    match find_followup(snap, m) {
        Some(f) => {
            let body = followups::nudge_draft(f);
            Reply::draft(format!(
                "Here's a draft for {}:\n\n\u{201c}{}\u{201d}\n\nWarm but light. Want it firmer, or shall I open it in a reply?",
                triage::first_name(&f.who),
                body
            ))
        }
        None => Reply::plain("Nothing is waiting on a reply right now — no follow-ups to nudge.".into()),
    }
}

fn plan_day(snap: &Snapshot) -> Reply {
    let windows = planner::focus_windows(&snap.events_today, snap.today);
    use chrono::Timelike;
    let afternoon: Vec<_> = windows.iter().filter(|w| w.start.hour() >= 12).collect();
    let meetings: Vec<_> = snap.events_today.iter().filter(|e| e.kind == "meeting").collect();
    let overdue: Vec<_> = snap
        .tasks
        .iter()
        .filter(|t| !t.done && bucket_for(t, snap.today) == TaskBucket::Overdue)
        .collect();

    let mut text = String::new();
    let noon = chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap();
    if let Some(next) = meetings.iter().find(|e| e.start.time() >= noon) {
        text.push_str(&format!("Your afternoon: {} at {}, ", next.title, fmt_time(&next.start)));
    } else {
        text.push_str("Your afternoon: ");
    }
    match afternoon.first() {
        Some(w) => text.push_str(&format!("otherwise clear {}–{}.\n\n", fmt_time(&w.start), fmt_time(&w.end))),
        None => text.push_str("fairly packed — no hour-long gaps left.\n\n"),
    }
    text.push_str("Suggestion — ");
    if let Some(w) = afternoon.first() {
        text.push_str(&format!("{}–{} deep work", fmt_time(&w.start), fmt_time(&w.end)));
        if let Some(t) = snap.tasks.iter().find(|t| !t.done && t.title.to_lowercase().contains("roadmap")) {
            text.push_str(&format!(" on \u{201c}{}\u{201d}", t.title));
        }
        text.push_str(", ");
    }
    if !overdue.is_empty() {
        text.push_str(&format!(
            "then clear the {} overdue task{}, ",
            overdue.len(),
            if overdue.len() == 1 { "" } else { "s" }
        ));
    }
    text.push_str("and finish with a 30-minute inbox sweep. Shall I block these on your calendar?");
    Reply::plain(text)
}

fn summarize_inbox(snap: &Snapshot) -> Reply {
    let s = triage::summarize(&snap.emails);
    let repliers: Vec<&str> = snap
        .emails
        .iter()
        .filter(|e| e.tag == TriageTag::NeedsReply)
        .map(|e| triage::first_name(&e.from_name))
        .collect();
    Reply::plain(format!(
        "Quick sweep: {} unread. {} need replies{}{} — drafts ready on each. {} became tasks. The rest is FYI/newsletters — archive them all?",
        s.unread,
        s.needs_reply,
        if repliers.is_empty() { String::new() } else { format!(" ({})", repliers.join(", ")) },
        "",
        s.turned_into_tasks,
    ))
}

fn analyze_alerts(snap: &Snapshot) -> Reply {
    let alerts: Vec<&Email> = snap.emails.iter().filter(|e| triage::is_notification(e)).collect();
    if alerts.is_empty() {
        return Reply::plain("No alert or notification mail in the current window — nothing to act on.".into());
    }
    let mut lines = vec![format!(
        "Scanned {} notification/alert email{} from the past week. Actions needed:\n",
        alerts.len(),
        if alerts.len() == 1 { "" } else { "s" }
    )];
    for (i, e) in alerts.iter().take(5).enumerate() {
        lines.push(format!("{}. {} — \u{201c}{}\u{201d}", i + 1, e.from_name, e.subject));
    }
    lines.push("\nAnything routine I can archive for you?".into());
    Reply::plain(lines.join("\n"))
}

fn agenda_reply(snap: &Snapshot) -> Reply {
    if snap.events_today.is_empty() {
        return Reply::plain("Nothing on the calendar today — a clean day for deep work.".into());
    }
    let mut lines = vec!["Today's agenda:".to_string()];
    for e in &snap.events_today {
        lines.push(format!("· {} — {}{}", fmt_time(&e.start), e.title, if e.ai_created { " ✦" } else { "" }));
    }
    if let Some(w) = planner::focus_windows(&snap.events_today, snap.today).iter().max_by_key(|w| w.minutes) {
        lines.push(format!("Best focus window: {}–{} ({} min).", fmt_time(&w.start), fmt_time(&w.end), w.minutes));
    }
    Reply::plain(lines.join("\n"))
}

fn tasks_reply(snap: &Snapshot) -> Reply {
    let open: Vec<_> = snap.tasks.iter().filter(|t| !t.done).collect();
    let overdue: Vec<_> = open.iter().filter(|t| bucket_for(t, snap.today) == TaskBucket::Overdue).collect();
    let today: Vec<_> = open.iter().filter(|t| bucket_for(t, snap.today) == TaskBucket::Today).collect();
    let mut lines = vec![format!(
        "{} open task{} — {} overdue, {} due today.",
        open.len(),
        if open.len() == 1 { "" } else { "s" },
        overdue.len(),
        today.len()
    )];
    for t in overdue.iter().take(3) {
        lines.push(format!("· Overdue: {}", t.title));
    }
    for t in today.iter().take(4) {
        lines.push(format!("· Today: {}", t.title));
    }
    if !overdue.is_empty() {
        lines.push("Want me to reschedule the overdue ones or block time for them this afternoon?".into());
    }
    Reply::plain(lines.join("\n"))
}

fn followups_reply(snap: &Snapshot) -> Reply {
    if snap.followups.is_empty() {
        return Reply::plain("You're not waiting on anyone right now.".into());
    }
    let mut lines = vec![format!("You're waiting on {} repl{}:", snap.followups.len(), if snap.followups.len() == 1 { "y" } else { "ies" })];
    for f in &snap.followups {
        lines.push(format!(
            "· {} — \u{201c}{}\u{201d} ({} days{})",
            f.who,
            f.thread,
            f.age_days,
            if f.hot { " · needs a nudge" } else { "" }
        ));
    }
    lines.push("Say \u{201c}draft a nudge to <name>\u{201d} and I'll write it.".into());
    Reply::plain(lines.join("\n"))
}

fn fallback(snap: &Snapshot) -> Reply {
    Reply::plain(format!(
        "I can answer from your mail, calendar, tasks and follow-ups — all on this device. Try \u{201c}plan my afternoon\u{201d}, \u{201c}summarize my inbox\u{201d}, or \u{201c}draft a nudge to {}\u{201d}.",
        snap.followups
            .first()
            .map(|f| triage::first_name(&f.who).to_string())
            .unwrap_or_else(|| "Priya".into())
    ))
}

// ── Model grounding ──────────────────────────────────────────────────────────

/// System prompt for a configured model: persona, guardrails, and the same
/// snapshot the built-in assistant uses, serialized as plain text.
pub fn system_prompt(snap: &Snapshot) -> String {
    let mut s = String::from(
        "You are Daybreak, a private day-planning assistant running on the user's own computer. \
         Be concise, specific and warm. Never invent meetings, mail or tasks that are not in the \
         context below. Drafts are suggestions — the user always sends mail themselves.\n\n",
    );
    s.push_str(&format!("User: {}\nDate: {}\n\n", snap.user_name, snap.today));
    s.push_str("Today's calendar:\n");
    for e in &snap.events_today {
        s.push_str(&format!("- {} {} ({})\n", fmt_time(&e.start), e.title, e.kind));
    }
    s.push_str("\nOpen tasks:\n");
    for t in snap.tasks.iter().filter(|t| !t.done) {
        s.push_str(&format!(
            "- {}{}\n",
            t.title,
            t.due.map(|d| format!(" (due {d})")).unwrap_or_default()
        ));
    }
    s.push_str("\nWaiting on replies:\n");
    for f in &snap.followups {
        s.push_str(&format!("- {} · {} · {} days\n", f.who, f.thread, f.age_days));
    }
    s.push_str("\nRecent inbox:\n");
    for e in snap.emails.iter().take(8) {
        s.push_str(&format!(
            "- {} · {} · {}{}\n",
            e.from_name,
            e.subject,
            if e.unread { "unread" } else { "read" },
            match e.tag {
                TriageTag::NeedsReply => " · needs reply",
                TriageTag::TurnedIntoTask => " · turned into task",
                TriageTag::Fyi => " · FYI",
                TriageTag::None => "",
            }
        ));
    }
    s.push_str(&format!("\nActionable Teams mentions: {}\n", snap.teams_open));
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone, Utc};

    fn snap() -> Snapshot {
        let today = NaiveDate::from_ymd_opt(2026, 7, 17).unwrap();
        let dt = |h: u32, m: u32| Utc.from_utc_datetime(&today.and_hms_opt(h, m, 0).unwrap());
        Snapshot {
            user_name: "Maya Chen".into(),
            today,
            events_today: vec![
                Event { id: "1".into(), title: "Team standup".into(), start: dt(9, 30), end: dt(9, 45), location: String::new(), meta: String::new(), kind: "meeting".into(), ai_created: false },
                Event { id: "2".into(), title: "Design review — Priya".into(), start: dt(11, 0), end: dt(11, 40), location: String::new(), meta: String::new(), kind: "meeting".into(), ai_created: false },
                Event { id: "3".into(), title: "1:1 with Sam".into(), start: dt(15, 0), end: dt(15, 30), location: String::new(), meta: String::new(), kind: "meeting".into(), ai_created: false },
            ],
            tasks: vec![Task {
                id: "t1".into(), title: "Draft roadmap update for Monday".into(), notes: String::new(),
                due: Some(today), done: false, source: "user".into(), source_label: String::new(),
                created_at: Utc::now(), completed_at: None,
            }],
            followups: vec![FollowUp {
                id: "f1".into(), who: "Priya Sharma".into(), email: "p@x.co".into(),
                thread: "Partnership proposal — Q3 terms".into(),
                sent_at: Utc::now() - Duration::days(6), age_days: 6, hot: true, resolved: false,
            }],
            emails: vec![],
            teams_open: 2,
        }
    }

    #[test]
    fn routes_nudge_requests_to_a_draft() {
        let r = respond(&snap(), "Draft a follow-up to Priya");
        assert_eq!(r.kind, "draft");
        assert!(r.text.contains("Priya"));
        assert!(r.text.contains("Partnership proposal"));
    }

    #[test]
    fn nudge_without_name_picks_hottest_thread() {
        let r = respond(&snap(), "draft a nudge");
        assert!(r.text.contains("Priya"));
    }

    #[test]
    fn plans_the_afternoon_around_meetings() {
        let r = respond(&snap(), "Plan my afternoon");
        assert!(r.text.contains("1:1 with Sam"));
        assert!(r.text.contains("block these on your calendar"));
    }

    #[test]
    fn agenda_lists_events_and_focus_window() {
        let r = respond(&snap(), "what's on my agenda?");
        assert!(r.text.contains("Team standup"));
        assert!(r.text.contains("Best focus window"));
    }

    #[test]
    fn system_prompt_grounds_the_model() {
        let p = system_prompt(&snap());
        assert!(p.contains("Design review — Priya"));
        assert!(p.contains("Partnership proposal"));
        assert!(p.contains("never invent") || p.contains("Never invent"));
    }
}
