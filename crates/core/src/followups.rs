//! Follow-up tracking: threads where the user is waiting on someone, derived
//! from sent mail, plus locally drafted nudges.

use crate::models::FollowUp;
use crate::triage::first_name;

/// A thread with no reply for this many days is flagged prominently.
pub const HOT_AFTER_DAYS: i64 = 5;
/// Sent threads younger than this aren't follow-ups yet.
pub const MIN_AGE_DAYS: i64 = 2;

/// Sent-mail subjects that shouldn't become follow-ups (bulk / transactional).
const IGNORE_SUBJECT_CUES: &[&str] = &["out of office", "automatic reply", "unsubscribe"];

/// Decide whether a sent message with no reply after `age_days` should be
/// tracked as a follow-up.
pub fn should_track(subject: &str, age_days: i64, got_reply: bool) -> bool {
    if got_reply || age_days < MIN_AGE_DAYS {
        return false;
    }
    let s = subject.to_lowercase();
    !IGNORE_SUBJECT_CUES.iter().any(|c| s.contains(c))
}

/// Gentle nudge draft used when no language model is configured.
pub fn nudge_draft(f: &FollowUp) -> String {
    let to = first_name(&f.who);
    if f.age_days >= HOT_AFTER_DAYS {
        format!(
            "Hi {to} — just floating \u{201c}{}\u{201d} back to the top of your inbox. Happy to walk through it on a quick call this week if that's easier. No rush if you're still reviewing.",
            f.thread
        )
    } else {
        format!(
            "Hi {to} — checking in on \u{201c}{}\u{201d} from last week. Anything you need from me to move it along?",
            f.thread
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn tracks_quiet_threads_only() {
        assert!(should_track("Partnership proposal", 6, false));
        assert!(!should_track("Partnership proposal", 1, false));
        assert!(!should_track("Partnership proposal", 6, true));
        assert!(!should_track("Automatic reply: OOO", 6, false));
    }

    #[test]
    fn hot_threads_get_the_softer_persistent_nudge() {
        let f = FollowUp {
            id: "1".into(),
            who: "Priya Sharma".into(),
            email: "p@x.co".into(),
            thread: "Partnership proposal — Q3 terms".into(),
            sent_at: Utc::now(),
            age_days: 6,
            hot: true,
            resolved: false,
        };
        let d = nudge_draft(&f);
        assert!(d.contains("Hi Priya"));
        assert!(d.contains("Partnership proposal"));
        assert!(d.contains("floating"));

        let cooler = FollowUp { age_days: 3, hot: false, ..f };
        assert!(nudge_draft(&cooler).contains("checking in"));
    }
}
