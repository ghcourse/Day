//! Day planning: task bucketing, agenda assembly, focus-window detection and
//! the morning briefing. All computations run over local data.

use crate::models::*;
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};

/// Work-day bounds used when looking for focus windows (local wall clock,
/// stored as naive UTC in the database).
const WORKDAY_START_HOUR: u32 = 9;
const WORKDAY_END_HOUR: u32 = 17;
/// A gap must be at least this long to count as a focus window.
const MIN_FOCUS_MINUTES: i64 = 60;

pub fn day_bounds(date: NaiveDate) -> (DateTime<Utc>, DateTime<Utc>) {
    let start = Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).unwrap());
    (start, start + Duration::days(1))
}

pub fn bucket_for(task: &Task, today: NaiveDate) -> TaskBucket {
    match task.due {
        None => TaskBucket::NoDate,
        Some(due) => {
            if due < today && !task.done {
                TaskBucket::Overdue
            } else if due <= today {
                TaskBucket::Today
            } else if due < crate::db::week_monday(today) + Duration::days(7) {
                TaskBucket::ThisWeek
            } else {
                TaskBucket::Later
            }
        }
    }
}

pub fn group_tasks(tasks: &[Task], today: NaiveDate) -> Vec<TaskGroup> {
    let mut groups: Vec<TaskGroup> = [
        (TaskBucket::Overdue, "Overdue"),
        (TaskBucket::Today, "Today"),
        (TaskBucket::ThisWeek, "This week"),
        (TaskBucket::Later, "Later"),
        (TaskBucket::NoDate, "Someday"),
    ]
    .into_iter()
    .map(|(bucket, label)| TaskGroup { bucket, label: label.into(), items: vec![] })
    .collect();

    for t in tasks {
        let b = bucket_for(t, today);
        if let Some(g) = groups.iter_mut().find(|g| g.bucket == b) {
            g.items.push(t.clone());
        }
    }
    groups.retain(|g| !g.items.is_empty());
    groups
}

/// Free stretches of at least an hour between meetings inside working hours.
pub fn focus_windows(events: &[Event], date: NaiveDate) -> Vec<FocusWindow> {
    let day_start = Utc.from_utc_datetime(&date.and_hms_opt(WORKDAY_START_HOUR, 0, 0).unwrap());
    let day_end = Utc.from_utc_datetime(&date.and_hms_opt(WORKDAY_END_HOUR, 0, 0).unwrap());

    let mut busy: Vec<(DateTime<Utc>, DateTime<Utc>)> = events
        .iter()
        .filter(|e| e.kind != "focus" && e.end > day_start && e.start < day_end)
        .map(|e| (e.start.max(day_start), e.end.min(day_end)))
        .collect();
    busy.sort_by_key(|(s, _)| *s);

    let mut merged: Vec<(DateTime<Utc>, DateTime<Utc>)> = vec![];
    for (s, e) in busy {
        match merged.last_mut() {
            Some((_, le)) if s <= *le => *le = (*le).max(e),
            _ => merged.push((s, e)),
        }
    }

    let mut windows = vec![];
    let mut cursor = day_start;
    for (s, e) in &merged {
        let gap = (*s - cursor).num_minutes();
        if gap >= MIN_FOCUS_MINUTES {
            windows.push(FocusWindow { start: cursor, end: *s, minutes: gap });
        }
        cursor = cursor.max(*e);
    }
    let tail = (day_end - cursor).num_minutes();
    if tail >= MIN_FOCUS_MINUTES {
        windows.push(FocusWindow { start: cursor, end: day_end, minutes: tail });
    }
    windows
}

pub fn fmt_time(dt: &DateTime<Utc>) -> String {
    let h24 = dt.hour();
    let h = match h24 % 12 {
        0 => 12,
        v => v,
    };
    if dt.minute() == 0 {
        format!("{h}:00")
    } else {
        format!("{}:{:02}", h, dt.minute())
    }
}
use chrono::Timelike;

pub fn fmt_time_ampm(dt: &DateTime<Utc>) -> String {
    let suffix = if dt.hour() < 12 { "AM" } else { "PM" };
    format!("{} {}", fmt_time(dt), suffix)
}

pub fn weekday_short(d: NaiveDate) -> &'static str {
    match d.weekday() {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

pub struct WeekInsight {
    pub busiest_day: String,
    pub best_focus: String,
}

pub fn week_insight(week: &[DayColumn], today: NaiveDate) -> WeekInsight {
    let busiest = week
        .iter()
        .max_by_key(|d| d.events.iter().filter(|e| e.kind != "focus").count())
        .map(|d| d.name.clone())
        .unwrap_or_default();
    let today_col = week.iter().find(|d| d.is_today);
    let best_focus = today_col
        .map(|d| focus_windows(&d.events, today))
        .unwrap_or_default()
        .into_iter()
        .max_by_key(|w| w.minutes)
        .map(|w| format!("today {}–{} ", fmt_time(&w.start), fmt_time(&w.end)))
        .unwrap_or_else(|| "none today".into());
    WeekInsight { busiest_day: busiest, best_focus }
}

/// Deterministic morning-briefing text assembled from local data. When a
/// language model is configured this serves as the grounding summary it
/// rewrites; standalone it is already useful.
pub fn briefing(
    user_first_name: &str,
    today: NaiveDate,
    events_today: &[Event],
    tasks: &[Task],
    followups: &[FollowUp],
) -> String {
    let meetings: Vec<&Event> = events_today.iter().filter(|e| e.kind == "meeting").collect();
    let next_meeting = meetings.first();
    let windows = focus_windows(events_today, today);
    let best = windows.iter().max_by_key(|w| w.minutes);
    let overdue: Vec<&Task> = tasks
        .iter()
        .filter(|t| !t.done && bucket_for(t, today) == TaskBucket::Overdue)
        .collect();
    let hottest = followups.iter().filter(|f| f.hot).max_by_key(|f| f.age_days);

    let mut parts: Vec<String> = vec![];
    match next_meeting {
        Some(m) => parts.push(format!(
            "{} meeting{} today — first up: {} at {}.",
            meetings.len(),
            if meetings.len() == 1 { "" } else { "s" },
            m.title,
            fmt_time(&m.start)
        )),
        None => parts.push("No meetings on the calendar today.".into()),
    }
    if let Some(w) = best {
        parts.push(format!(
            "You have a clean {}-minute focus window {}–{} — worth protecting.",
            w.minutes,
            fmt_time(&w.start),
            fmt_time(&w.end)
        ));
    }
    if !overdue.is_empty() {
        parts.push(format!(
            "{} task{} overdue, starting with \u{201c}{}\u{201d}.",
            overdue.len(),
            if overdue.len() == 1 { " is" } else { "s are" },
            overdue[0].title
        ));
    }
    if let Some(f) = hottest {
        parts.push(format!(
            "{} hasn't replied to \u{201c}{}\u{201d} in {} days — want me to draft a nudge?",
            f.who, f.thread, f.age_days
        ));
    }
    format!("Good morning, {}. {}", user_first_name, parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn ev(date: NaiveDate, sh: u32, eh: u32, kind: &str) -> Event {
        Event {
            id: Uuid::new_v4().to_string(),
            title: "x".into(),
            start: Utc.from_utc_datetime(&date.and_hms_opt(sh, 0, 0).unwrap()),
            end: Utc.from_utc_datetime(&date.and_hms_opt(eh, 0, 0).unwrap()),
            location: String::new(),
            meta: String::new(),
            kind: kind.into(),
            ai_created: false,
        }
    }

    #[test]
    fn focus_windows_finds_gaps() {
        let d = NaiveDate::from_ymd_opt(2026, 7, 17).unwrap();
        // Meetings 9:30–10 and 11–12 → gaps 10–11 (60m) and 12–17 (300m).
        let events = vec![
            Event { start: Utc.from_utc_datetime(&d.and_hms_opt(9, 30, 0).unwrap()), end: Utc.from_utc_datetime(&d.and_hms_opt(10, 0, 0).unwrap()), ..ev(d, 9, 10, "meeting") },
            ev(d, 11, 12, "meeting"),
        ];
        let w = focus_windows(&events, d);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].minutes, 60);
        assert_eq!(w[1].minutes, 300);
    }

    #[test]
    fn focus_windows_merges_overlaps() {
        let d = NaiveDate::from_ymd_opt(2026, 7, 17).unwrap();
        let events = vec![ev(d, 9, 12, "meeting"), ev(d, 11, 13, "meeting")];
        let w = focus_windows(&events, d);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].minutes, 240); // 13:00–17:00
    }

    #[test]
    fn empty_day_is_one_big_window() {
        let d = NaiveDate::from_ymd_opt(2026, 7, 17).unwrap();
        let w = focus_windows(&[], d);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].minutes, 480);
    }

    #[test]
    fn buckets_are_correct() {
        let today = NaiveDate::from_ymd_opt(2026, 7, 17).unwrap(); // a Friday
        let t = |due: Option<NaiveDate>, done: bool| Task {
            id: "t".into(),
            title: "t".into(),
            notes: String::new(),
            due,
            done,
            source: "user".into(),
            source_label: String::new(),
            created_at: Utc::now(),
            completed_at: None,
        };
        assert_eq!(bucket_for(&t(Some(today - Duration::days(2)), false), today), TaskBucket::Overdue);
        assert_eq!(bucket_for(&t(Some(today), false), today), TaskBucket::Today);
        // Next Monday belongs to next week → Later.
        assert_eq!(bucket_for(&t(Some(today + Duration::days(3)), false), today), TaskBucket::Later);
        assert_eq!(bucket_for(&t(None, false), today), TaskBucket::NoDate);
        // Completed tasks with a past due date stop counting as overdue.
        assert_eq!(bucket_for(&t(Some(today - Duration::days(2)), true), today), TaskBucket::Today);
    }

    #[test]
    fn briefing_mentions_key_facts() {
        let today = NaiveDate::from_ymd_opt(2026, 7, 17).unwrap();
        let events = vec![Event { title: "Design review".into(), ..ev(today, 11, 12, "meeting") }];
        let tasks = vec![Task {
            id: "1".into(),
            title: "Send Q3 budget draft".into(),
            notes: String::new(),
            due: Some(today - Duration::days(2)),
            done: false,
            source: "user".into(),
            source_label: String::new(),
            created_at: Utc::now(),
            completed_at: None,
        }];
        let fups = vec![FollowUp {
            id: "f".into(),
            who: "Priya Sharma".into(),
            email: "p@x.co".into(),
            thread: "Partnership proposal".into(),
            sent_at: Utc::now() - Duration::days(6),
            age_days: 6,
            hot: true,
            resolved: false,
        }];
        let text = briefing("Maya", today, &events, &tasks, &fups);
        assert!(text.contains("Good morning, Maya"));
        assert!(text.contains("Design review"));
        assert!(text.contains("Q3 budget"));
        assert!(text.contains("Priya Sharma"));
        assert!(text.contains("6 days"));
    }
}
