# DAYBREAK — Build Spec

*Derived from the shared interactive design prototype (`Daybreak.html`); this
document records the product behavior the implementation in this repository
targets.*

## Product

Daybreak is a **privacy-first personal day planner** with a local AI
assistant, for macOS and Windows. The pitch on every screen: *your data stays
on your machine*; integrations and model access are opt-in and inspectable.

Persona used in seed data: **Maya Chen**, `maya.chen@northbeam.co`.

## Application shell

- Left sidebar (220 px): brand mark + "Local AI · online" status; nav —
  Today, Inbox (unread badge), Calendar, Tasks (badge), Follow-ups (badge),
  Notes, Teams (badge); footer — Show/Hide Assistant (⌘J / Ctrl+J),
  Privacy & Access, light/dark toggle, user card ("All data on this Mac/PC").
- Main content area; right Assistant panel (302 px), collapsible.
- Light and dark themes; configurable accent color (default `#4f6df5`).

## Views

### Today
- Greeting ("Good morning, Maya"), date line with meeting/task counts, last
  sync time.
- **Morning briefing** card (accent left bar): natural-language summary
  grounded in real data — next meeting, prep blocked by Daybreak, best focus
  window, overdue task count, stalest follow-up — with actions **Draft the
  nudge** and **Plan my afternoon** (both route into the assistant).
- Three columns: **Agenda** (time, color bar; ✦ marks Daybreak-created
  blocks; green focus window rows), **Due today** (toggleable tasks; overdue
  ones red), **Waiting on replies** (top follow-ups with age and ✦ Draft
  follow-up).

### Inbox
- List pane: filters All / Today / Last 7 days; **✦ Triage** summary ("4 need
  replies, 2 turned into tasks, 6 filed as FYI") plus **✦ Analyze alerts &
  notifications**; rows show unread dot, sender, time, subject, snippet and a
  triage tag (Needs reply / Turned into task / FYI).
- Reading pane: subject, sender avatar/address, body, and a **Suggested
  reply** card labeled *drafted locally · never sent without you* with
  **Use draft** and **Adjust tone…**.

### Calendar
- Mon–Fri week columns; today highlighted with accent border + TODAY badge.
- Insight pill: busiest day + best focus window.
- Event blocks color-coded (accent = important/AI, green = focus).

### Tasks
- Groups: Overdue (red header) / Today / This week (+ Later/Someday).
- Insight pill: stale tasks ("2 tasks have sat untouched for a week").
- Tasks carry provenance ("✦ Added by Daybreak from email").
- Quick-add row (implementation addition).

### Follow-ups
- "Threads where you're waiting on someone — tracked automatically from sent
  mail." Table: avatar + name, thread, age (red when ≥5 days, amber
  otherwise), **✦ Draft nudge**.

### Notes
- List + detail; notes can be OneNote-synced and tagged "✦ Drafted by
  Daybreak"; meta shows notebook and linked meeting.
- **Action items found** card: per-item owner; **Add mine to Tasks** adds
  only the user's items, once (idempotent).

### Teams
- "Mentions and requests from Microsoft Teams that look actionable — nothing
  else is read." Cards with avatar, channel, time, text; actions **+ Add as
  task** or **✦ Draft reply**, plus **Dismiss**; insight pill with
  actionable/total counts.

### Privacy & Access (Settings)
- **Accounts**: Outlook connect/disconnect (device-code sign-in against the
  user's own Azure app); per-scope toggles — Read mail, Read & write
  calendar, Read contacts — each mapping 1:1 to OAuth scopes.
- **AI model provider**: Local model (llama.cpp on-device · fully offline) /
  Claude (private Anthropic-compatible endpoint) / OpenAI (private
  OpenAI-compatible endpoint). Remote form: endpoint URL, API key
  (show/hide; "stored in the system keychain — never in config files"),
  model name; **Test connection** ("✓ Connected — model responded in N ms" /
  "✕ Could not reach endpoint"); **Save** confirms via assistant. Footnote:
  remote providers see only per-request text.
- **Integrations**: Microsoft Teams, Microsoft OneNote connect/disconnect.
- **Local file access**: per-folder Allow/Deny; allowed folders are indexed
  (file counts shown); "Denied folders are never read, indexed, or mentioned
  by the assistant." **+ Add folder…** opens the native picker.
- **Security**: Confirm before sending (default on) · Offline-only model
  (default on) · Lock after 10 min idle. **Activity log** — every read the
  app performed, with timestamps.

### Assistant panel
- Header: ✦ Assistant + "on-device" badge (or private-endpoint badge).
- Chat bubbles (user right/accent, AI left/card), thinking dots animation.
- Suggestion chips (Draft nudge / Plan my afternoon / Summarize inbox,
  plus contextual "block the focus time" after a plan).
- Input with send; footer "Runs entirely on this device."
- Canonical flows: nudge drafting, afternoon planning (offers to block focus
  time on the calendar — accepting writes real events), inbox summary,
  alert/notification analysis, agenda and task queries.

## Engine requirements (implementation)

- All state in local SQLite; WAL; no network in the storage layer.
- Deterministic triage classifier + template drafts; an optional LLM only
  refines wording and answers chat, grounded by an explicit context snapshot.
- Follow-up detection from sent mail (age ≥ 2 days, no reply, non-bulk).
- Focus-window detection: ≥60-minute gaps between meetings, 9:00–17:00,
  overlapping events merged.
- Confirm-before-send enforced in the engine (`ConfirmationRequired` error),
  not just the UI; unconnected sends land in a logged outbox, never dropped.
- Offline-only enforced in the provider factory (`OfflineOnly` error).
- Secrets via OS keychain (`keyring`: apple-native / windows-native).
- Microsoft Graph: device-code OAuth, refresh-token rotation, scope set
  derived from privacy toggles; mail/calendar/Teams/OneNote sync gated per
  toggle; every sync and send recorded in the activity log.
- Folder indexer: metadata only, skips dot/`node_modules`-style dirs, caps
  per-folder file count, purges the index the moment a folder is denied.

## Platform targets

- macOS 10.15+ (`.app`, `.dmg`) and Windows 10+ x64 (`.msi`, NSIS `.exe`),
  built from one Rust/Tauri codebase; CI bundles for Apple Silicon, Intel
  macOS and Windows.
