# Daybreak

**Your day, planned privately.** Daybreak is a local-first AI day planner for
macOS and Windows: inbox triage, calendar focus windows, tasks, follow-up
tracking, notes and Teams signals — all processed on your machine, with every
integration gated behind explicit privacy controls.

Built with **Rust** (Tauri 2 shell + a pure-Rust core engine) and a
dependency-free HTML/CSS/JS frontend.

![CI](../../actions/workflows/ci.yml/badge.svg)

## Features

- **Today** — greeting, morning briefing generated from your real data,
  agenda with AI-blocked prep time, focus-window detection, due tasks, and
  "waiting on replies" nudge cards.
- **Inbox** — local mail cache with automatic triage (*needs reply*,
  *turned into task*, *FYI*), time filters, alert/notification analysis, and
  locally drafted suggested replies that are **never sent without you**.
- **Calendar** — Mon–Fri week view, busiest-day and best-focus-window
  insights, one-click focus blocking.
- **Tasks** — Overdue / Today / This week buckets, stale-task nudges, quick
  add, tasks sourced from email, Teams and notes are labeled with provenance.
- **Follow-ups** — threads where you're waiting on someone, tracked from sent
  mail, with age-aware nudge drafts.
- **Notes** — OneNote-linked notes with detected action items; add *your*
  items to Tasks in one click.
- **Teams signals** — only actionable mentions/requests surface; turn them
  into tasks or reply drafts, dismiss the rest.
- **Assistant** — a chat panel (⌘J / Ctrl+J) that answers from your local
  mail, calendar, tasks and follow-ups. Works fully offline out of the box;
  optionally backed by a local llama.cpp/Ollama server or your **private**
  Anthropic-/OpenAI-compatible gateway.
- **Privacy & Access** — per-scope Outlook toggles, per-folder allow/deny
  file indexing, confirm-before-send, offline-only enforcement, idle lock,
  and a full activity log of every read the app performed.

## Privacy model

- Everything lives in one local SQLite database under your OS app-data dir.
- API keys and OAuth tokens go to the **system keychain** (macOS Keychain /
  Windows Credential Manager) — never config files.
- Remote AI providers receive only the text of a single request (a compact,
  explicit context snapshot) — never your mailbox or file index wholesale.
- The **offline-only** toggle hard-blocks remote model calls in the engine,
  not just the UI.
- Denied folders are never read, indexed, or mentioned by the assistant.
- Outgoing mail requires explicit approval when *confirm before sending* is
  on (default).

## Repository layout

```
crates/core/     daybreak-core — storage, planner, triage, follow-ups,
                 assistant, AI providers, Microsoft Graph, file indexer.
                 Pure Rust, fully unit-tested, no GUI dependencies.
src-tauri/       Tauri 2 desktop shell: typed commands bridging the webview
                 to the core engine; bundling config for dmg/msi/nsis.
ui/              Frontend (no framework, no build step). mock.js provides a
                 browser-only mock of the command surface for UI development.
.github/         CI (tests + clippy on 3 OSes, desktop check) and release
                 bundling workflows for macOS and Windows.
```

## Building

Prerequisites: [Rust](https://rustup.rs) stable and the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your
platform (Xcode CLT on macOS; WebView2 + MSVC Build Tools on Windows).

```sh
# Core engine tests (any OS, no GUI deps needed)
cargo test -p daybreak-core

# Run the desktop app in dev mode
cargo install tauri-cli --version "^2"
cargo tauri dev

# Produce installers (.app/.dmg on macOS, .msi/.exe on Windows)
cargo tauri build
```

Frontend-only development without Rust:

```sh
cd ui && python3 -m http.server 8080   # mock.js supplies sample data
```

CI release builds (`.github/workflows/release.yml`) produce signed-ready
bundles for Apple Silicon, Intel macOS and Windows x64 on every `v*` tag or
manual dispatch.

## Connecting Microsoft 365 (optional)

Daybreak talks to Microsoft Graph directly — there is no middleman service.

1. Register an app in Entra ID (Azure AD): *mobile & desktop* platform,
   public client flows **enabled**.
2. Paste its client ID into **Privacy & Access → Accounts → Azure app ID**.
3. Click **Connect** and enter the shown code at microsoft.com/devicelogin.

Requested OAuth scopes follow your Privacy & Access toggles exactly: turn
off *Read mail* and `Mail.Read` is never requested; turn off Teams and no
chat message is ever fetched.

## Configuring the AI provider (optional)

| Provider | What it needs | Wire format |
|---|---|---|
| Local model (default) | nothing — built-in assistant; or a llama.cpp/Ollama server URL | OpenAI-compatible, localhost |
| Claude (private) | your gateway URL + API key + model | Anthropic `/v1/messages` |
| OpenAI (private) | your gateway URL + API key + model | `/v1/chat/completions` |

Keys are stored in the OS keychain. *Test connection* performs a one-round-
trip probe. If the model endpoint is unreachable mid-conversation, the
built-in local assistant answers instead — the app never dead-ends.

## License

MIT
