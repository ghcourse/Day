//! Microsoft Graph integration: Outlook mail & calendar, Teams mentions and
//! OneNote notebooks. Sign-in uses the OAuth 2.0 device-code flow against the
//! user's own Azure AD app registration; tokens are kept in the OS keychain.
//!
//! Every scope maps 1:1 to a toggle in Privacy & Access — a disabled toggle
//! means the corresponding scope is never requested and the corresponding
//! data is never fetched.

mod auth;
mod sync;

pub use auth::{DeviceCodeSession, GraphAuth, TokenSet};
pub use sync::GraphSync;

use crate::models::{Integrations, OutlookScopes};

pub const GRAPH_BASE: &str = "https://graph.microsoft.com/v1.0";

/// Compute the OAuth scopes implied by the user's Privacy & Access toggles.
pub fn scopes_for(scopes: &OutlookScopes, integrations: &Integrations) -> Vec<&'static str> {
    let mut out = vec!["offline_access", "User.Read"];
    if scopes.mail {
        out.push("Mail.Read");
        out.push("Mail.Send");
    }
    if scopes.calendar {
        out.push("Calendars.ReadWrite");
    }
    if scopes.contacts {
        out.push("Contacts.Read");
    }
    if integrations.teams {
        out.push("Chat.Read");
        out.push("ChannelMessage.Read.All");
    }
    if integrations.onenote {
        out.push("Notes.Read");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_follow_privacy_toggles() {
        let s = OutlookScopes { mail: true, calendar: false, contacts: false };
        let i = Integrations { teams: false, onenote: false };
        let scopes = scopes_for(&s, &i);
        assert!(scopes.contains(&"Mail.Read"));
        assert!(!scopes.contains(&"Calendars.ReadWrite"));
        assert!(!scopes.contains(&"Chat.Read"));
        assert!(!scopes.contains(&"Notes.Read"));
        // Baseline scopes are always present.
        assert!(scopes.contains(&"offline_access"));
    }
}
