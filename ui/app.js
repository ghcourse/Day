/* Daybreak frontend — vanilla JS single-page app over Tauri commands. */
"use strict";

// ── Bridge ─────────────────────────────────────────────────────────────────

const IS_TAURI = !!(window.__TAURI__ && window.__TAURI__.core);
const invoke = IS_TAURI
  ? (cmd, args) => window.__TAURI__.core.invoke(cmd, args)
  : (cmd, args) => window.__DAYBREAK_MOCK__.invoke(cmd, args);

const IS_MAC = /Mac/i.test(navigator.platform || navigator.userAgent);
const MOD_KEY = IS_MAC ? "⌘J" : "Ctrl+J";
const DEVICE = IS_MAC ? "Mac" : "PC";

// ── Tiny DOM helpers ───────────────────────────────────────────────────────

const $ = (sel) => document.querySelector(sel);
const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function h(html) {
  const t = document.createElement("template");
  t.innerHTML = html.trim();
  return t.content.firstElementChild;
}

let toastTimer = null;
function toast(msg) {
  const el = $("#toast");
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("show"), 3400);
}

// Timestamps from the engine encode local wall time; format with UTC getters.
function fmtClock(iso) {
  const d = new Date(iso);
  let hours = d.getUTCHours();
  const suffix = hours < 12 ? "AM" : "PM";
  hours = hours % 12 || 12;
  const m = d.getUTCMinutes();
  return m === 0 ? `${hours}:00 ${suffix}` : `${hours}:${String(m).padStart(2, "0")} ${suffix}`;
}
function fmtClockShort(iso) {
  const d = new Date(iso);
  const hours = d.getUTCHours() % 12 || 12;
  return `${hours}:${String(d.getUTCMinutes()).padStart(2, "0")}`;
}
function fmtWhen(iso, todayIso) {
  const d = new Date(iso);
  const now = todayIso ? new Date(todayIso) : new Date();
  const days = Math.floor((Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) -
    Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())) / 86400000);
  if (days <= 0) return fmtClock(iso);
  if (days === 1) return "Yesterday";
  if (days < 7) return ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][d.getUTCDay()];
  return `${d.getUTCMonth() + 1}/${d.getUTCDate()}`;
}

const AVATAR_PALETTE = [
  ["#7a5fd0", "#4d3d9e"], ["#3d8f7a", "#1f6152"], ["#c76a4a", "#94402a"],
  ["#4a7ac7", "#2a4e94"], ["#8a6ad0", "#5a3d9e"], ["#c74a8a", "#94245a"],
  ["#b98a2f", "#8a5f1a"], ["#666666", "#444444"],
];
function avatarStyle(name) {
  let hash = 0;
  for (const ch of String(name)) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0;
  const [a, b] = AVATAR_PALETTE[hash % AVATAR_PALETTE.length];
  return `background: linear-gradient(140deg, ${a}, ${b})`;
}
const initial = (name) => (String(name).trim()[0] || "?").toUpperCase();
const firstName = (name) => String(name).split(/\s+/)[0] || name;

// ── State ──────────────────────────────────────────────────────────────────

const state = {
  view: "today",
  settings: null,
  aiOpen: true,
  mailFilter: "all",
  inbox: null,
  selectedEmailId: null,
  notes: [],
  selectedNoteId: null,
  thinking: false,
  offerFocusBlock: false,
  counts: { inbox: 0, tasks: 0, followups: 0, teams: 0 },
};

// ── Modal ──────────────────────────────────────────────────────────────────

function openModal(title, bodyEl, buttons) {
  $("#modal-title").textContent = title;
  const body = $("#modal-body");
  body.replaceChildren(bodyEl);
  const foot = $("#modal-foot");
  foot.replaceChildren();
  for (const b of buttons) {
    const btn = h(`<button class="btn ${b.primary ? "btn-primary" : "btn-ghost"}">${esc(b.label)}</button>`);
    btn.addEventListener("click", () => b.onClick(btn));
    foot.appendChild(btn);
  }
  $("#modal-backdrop").classList.remove("hidden");
}
function closeModal() {
  $("#modal-backdrop").classList.add("hidden");
  if (state.connectPollTimer) {
    clearInterval(state.connectPollTimer);
    state.connectPollTimer = null;
  }
}
$("#modal-backdrop").addEventListener("click", (e) => {
  if (e.target === $("#modal-backdrop")) closeModal();
});

// ── Sidebar ────────────────────────────────────────────────────────────────

const NAV_ICONS = {
  today: "M8 1.5 v2 M8 12.5 v2 M1.5 8 h2 M12.5 8 h2 M3.4 3.4 l1.4 1.4 M11.2 11.2 l1.4 1.4 M12.6 3.4 l-1.4 1.4 M4.8 11.2 l-1.4 1.4 M8 5.2 a2.8 2.8 0 1 0 0 5.6 a2.8 2.8 0 1 0 0-5.6",
  inbox: "M2 3.5 h12 v9 h-12 Z M2 3.5 L8 8.5 L14 3.5",
  calendar: "M2.5 3.5 h11 v10 h-11 Z M2.5 6.5 h11 M5.5 1.5 v3 M10.5 1.5 v3",
  tasks: "M2.5 4 L4 5.5 L6.5 2.5 M2.5 9 L4 10.5 L6.5 7.5 M9 4 h5 M9 9 h5 M9 13 h5 M2.5 13.5 h4",
  followups: "M2 8 a6 6 0 1 1 1.8 4.3 M2 13 v-3 h3 M8 5 v3.5 l2.5 1.5",
  notes: "M3 1.5 h8 l2.5 2.5 v10.5 h-10.5 Z M11 1.5 v2.5 h2.5 M5 7 h6 M5 10 h6",
  teams: "M1.5 12 a4 4 0 0 1 7 0 M5 4.5 a2.2 2.2 0 1 0 0.01 0 M9.5 8.2 a3.6 3.6 0 0 1 5 3.3 M11 3.8 a2 2 0 1 0 0.01 0",
};
const NAV_ITEMS = [
  { id: "today", label: "Today" },
  { id: "inbox", label: "Inbox", count: () => state.counts.inbox },
  { id: "calendar", label: "Calendar" },
  { id: "tasks", label: "Tasks", count: () => state.counts.tasks },
  { id: "followups", label: "Follow-ups", count: () => state.counts.followups },
  { id: "notes", label: "Notes" },
  { id: "teams", label: "Teams", count: () => state.counts.teams },
];

function renderSidebar() {
  const nav = $("#nav");
  nav.replaceChildren();
  for (const item of NAV_ITEMS) {
    const count = item.count ? item.count() : 0;
    const el = h(`
      <div class="nav-item ${state.view === item.id ? "active" : ""}" data-nav="${item.id}">
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none"><path d="${NAV_ICONS[item.id]}" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>
        <span class="label">${esc(item.label)}</span>
        ${count ? `<span class="count">${count}</span>` : ""}
      </div>`);
    el.addEventListener("click", () => setView(item.id));
    nav.appendChild(el);
  }
  $("#btn-settings").classList.toggle("active", state.view === "settings");
  const s = state.settings;
  if (s) {
    $("#user-name").textContent = s.user_name;
    $("#user-avatar").textContent = initial(s.user_name);
    $("#user-sub").textContent = `All data on this ${DEVICE}`;
    const local = s.provider.kind === "local";
    $("#brand-status-text").textContent = local ? "Local AI · online" : `Private ${s.provider.kind === "claude" ? "Claude" : "OpenAI"} endpoint`;
  }
  $("#ai-toggle-label").textContent = state.aiOpen ? "Hide Assistant" : "Show Assistant";
  $("#ai-kbd").textContent = MOD_KEY;
  $("#theme-label").textContent = document.documentElement.classList.contains("rl-dark") ? "Light mode" : "Dark mode";
}

async function refreshCounts() {
  try {
    const [inbox, groups, fups, teams] = await Promise.all([
      invoke("get_inbox"), invoke("get_tasks"), invoke("get_followups"), invoke("get_teams"),
    ]);
    state.counts = {
      inbox: inbox.unread,
      tasks: groups.reduce((n, g) => n + g.items.filter((t) => !t.done).length, 0),
      followups: fups.length,
      teams: teams.filter((m) => !m.handled).length,
    };
  } catch (e) { /* counts are cosmetic */ }
  renderSidebar();
}

function setView(view) {
  state.view = view;
  for (const el of document.querySelectorAll(".view")) {
    el.classList.toggle("visible", el.dataset.view === view);
  }
  renderSidebar();
  renderView();
}

async function renderView() {
  try {
    switch (state.view) {
      case "today": return await renderToday();
      case "inbox": return await renderInbox();
      case "calendar": return await renderCalendar();
      case "tasks": return await renderTasks();
      case "followups": return await renderFollowups();
      case "notes": return await renderNotes();
      case "teams": return await renderTeams();
      case "settings": return await renderSettings();
    }
  } catch (e) {
    toast(`Something went wrong: ${e}`);
  }
}

// ── Today ──────────────────────────────────────────────────────────────────

async function renderToday() {
  const d = await invoke("get_dashboard");
  const root = $("#view-today");
  root.replaceChildren(
    h(`<div class="today-head">
        <div>
          <div class="today-greeting">${esc(d.greeting)}</div>
          <div class="today-date">${esc(d.date_line)}</div>
        </div>
        <div class="today-sync">${d.last_sync ? `Last sync ${esc(d.last_sync)}` : "Working locally · no account connected"}</div>
      </div>`),
    renderBriefing(d),
    h(`<div class="today-grid">
        <div class="card panel-card" id="today-agenda"></div>
        <div class="card panel-card" id="today-tasks"></div>
        <div class="card panel-card" id="today-nudges"></div>
      </div>`)
  );

  // Agenda
  const agendaCard = $("#today-agenda");
  agendaCard.appendChild(h(`<div class="panel-head"><span class="panel-title">Agenda</span><button class="link-btn" data-go="calendar">Calendar →</button></div>`));
  const list = h(`<div style="display:flex;flex-direction:column;"></div>`);
  for (const ev of d.agenda) {
    const hot = ev.ai_created || /design review|prep/i.test(ev.title);
    const color = ev.kind === "focus" ? "var(--green)" : hot ? "var(--accent)" : "var(--text3)";
    list.appendChild(h(`
      <div class="agenda-row">
        <div class="agenda-time" style="color:${ev.kind === "focus" ? "var(--green)" : hot ? "var(--accent)" : "var(--text3)"}">${esc(fmtClockShort(ev.start))}</div>
        <div class="agenda-bar" style="background:${color}"></div>
        <div style="min-width:0">
          <div class="agenda-title">${esc(ev.title)}</div>
          <div class="agenda-meta">${esc([ev.location, ev.meta].filter(Boolean).join(" · ") || (ev.kind === "meeting" ? "Meeting" : ""))}</div>
        </div>
      </div>`));
  }
  const blockedFocus = d.agenda.filter((e) => e.kind === "focus");
  for (const w of d.focus_windows) {
    if (w.minutes < 90) continue;
    // Skip windows already blocked on the calendar as focus events.
    if (blockedFocus.some((e) => new Date(e.start) < new Date(w.end) && new Date(e.end) > new Date(w.start))) continue;
    list.appendChild(h(`
      <div class="agenda-row">
        <div class="agenda-time" style="color:var(--green)">${esc(fmtClockShort(w.start))}–${esc(fmtClockShort(w.end))}</div>
        <div class="agenda-bar" style="background:var(--green)"></div>
        <div style="min-width:0">
          <div class="agenda-title">Focus window</div>
          <div class="agenda-meta">No meetings · protect it</div>
        </div>
      </div>`));
  }
  if (!d.agenda.length) list.appendChild(h(`<div class="empty-note">Nothing scheduled today.</div>`));
  agendaCard.appendChild(list);

  // Due today
  const tasksCard = $("#today-tasks");
  tasksCard.appendChild(h(`<div class="panel-head"><span class="panel-title">Due today</span><button class="link-btn" data-go="tasks">All tasks →</button></div>`));
  const tlist = h(`<div style="display:flex;flex-direction:column;gap:4px;"></div>`);
  for (const t of d.due_today) tlist.appendChild(taskRow(t, true));
  if (!d.due_today.length) tlist.appendChild(h(`<div class="empty-note">Nothing due today — enjoy the slack.</div>`));
  tasksCard.appendChild(tlist);

  // Waiting on replies
  const nudgeCard = $("#today-nudges");
  nudgeCard.appendChild(h(`<div class="panel-head"><span class="panel-title">Waiting on replies</span><button class="link-btn" data-go="followups">Follow-ups →</button></div>`));
  const nlist = h(`<div style="display:flex;flex-direction:column;gap:10px;"></div>`);
  for (const n of d.nudges) {
    const card = h(`
      <div class="nudge-card">
        <div class="nudge-top">
          <span class="nudge-who">${esc(n.who)}</span>
          <span class="nudge-age" style="color:${n.hot ? "var(--red)" : "var(--amber)"}">${n.age_days} days</span>
        </div>
        <div class="nudge-thread">${esc(n.thread)}</div>
        <button class="link-btn" style="align-self:flex-start;padding:0;">✦ Draft follow-up</button>
      </div>`);
    card.querySelector("button").addEventListener("click", () => askAssistant(`Draft a follow-up to ${firstName(n.who)}`));
    nlist.appendChild(card);
  }
  if (!d.nudges.length) nlist.appendChild(h(`<div class="empty-note">No one owes you a reply.</div>`));
  nudgeCard.appendChild(nlist);

  root.querySelectorAll("[data-go]").forEach((b) => b.addEventListener("click", () => setView(b.dataset.go)));
}

function renderBriefing(d) {
  const el = h(`
    <div class="card briefing">
      <div class="briefing-bar"></div>
      <div class="briefing-body">
        <div class="briefing-label">
          <svg width="14" height="14" viewBox="0 0 16 16" fill="none"><path d="M8 1.5 L9.6 6.4 L14.5 8 L9.6 9.6 L8 14.5 L6.4 9.6 L1.5 8 L6.4 6.4 Z" fill="var(--accent)"/></svg>
          Morning briefing
        </div>
        <div class="briefing-text">${esc(d.briefing)}</div>
        <div class="briefing-actions">
          <button class="btn btn-primary" id="brief-nudge">Draft the nudge</button>
          <button class="btn btn-ghost" id="brief-plan">Plan my afternoon</button>
        </div>
      </div>
    </div>`);
  el.querySelector("#brief-nudge").addEventListener("click", () => {
    const who = d.nudges[0] ? firstName(d.nudges[0].who) : "them";
    askAssistant(`Draft a follow-up to ${who}`);
  });
  el.querySelector("#brief-plan").addEventListener("click", () => askAssistant("Plan my afternoon"));
  return el;
}

function taskRow(t, compact) {
  const urgent = t.due && !t.done && t.due < todayIso();
  const el = h(`
    <div class="task-row ${t.done ? "done" : ""} ${urgent ? "urgent" : ""}">
      <div class="task-ring">${t.done ? checkSvg() : ""}</div>
      <div style="min-width:0">
        <div class="task-title">${esc(t.title)}</div>
        <div class="task-meta">${esc(taskMeta(t, urgent))}</div>
      </div>
    </div>`);
  el.addEventListener("click", async () => {
    await invoke("toggle_task", { id: t.id });
    renderView();
    refreshCounts();
  });
  return el;
}
const checkSvg = () => `<svg width="9" height="9" viewBox="0 0 10 10" fill="none"><path d="M1.5 5.5 L4 8 L8.5 2.5" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
function todayIso() {
  const n = new Date();
  return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, "0")}-${String(n.getDate()).padStart(2, "0")}`;
}
function taskMeta(t, urgent) {
  if (t.source_label) return t.source_label;
  if (!t.due) return "";
  if (urgent) {
    const d = new Date(t.due + "T00:00:00Z");
    return `Overdue · ${["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][d.getUTCDay()]}`;
  }
  return t.due === todayIso() ? "Today" : new Date(t.due + "T00:00:00Z").toLocaleDateString(undefined, { weekday: "short", timeZone: "UTC" });
}

// ── Inbox ──────────────────────────────────────────────────────────────────

async function renderInbox() {
  state.inbox = await invoke("get_inbox");
  const { emails } = state.inbox;
  $("#inbox-unread").textContent = `${state.inbox.unread} unread`;

  const filters = [
    { id: "all", label: "All" },
    { id: "today", label: "Today" },
    { id: "week", label: "Last 7 days" },
  ];
  const fwrap = $("#mail-filters");
  fwrap.replaceChildren();
  for (const f of filters) {
    const el = h(`<div class="chip-filter ${state.mailFilter === f.id ? "active" : ""}">${esc(f.label)}</div>`);
    el.addEventListener("click", () => { state.mailFilter = f.id; renderInbox(); });
    fwrap.appendChild(el);
  }

  const note = $("#triage-note");
  note.replaceChildren(
    h(`<div><strong>✦ Triage:</strong> ${state.inbox.needs_reply} need replies, ${state.inbox.turned_into_tasks} turned into tasks, ${state.inbox.fyi} filed as FYI.</div>`),
    h(`<button class="link-btn">✦ Analyze alerts &amp; notifications</button>`)
  );
  note.querySelector("button").addEventListener("click", () => askAssistant("Analyze my alert and notification emails"));

  const now = Date.now();
  const visible = emails.filter((e) => {
    const age = (now - new Date(e.received_at).getTime()) / 86400000;
    if (state.mailFilter === "today") return age <= 1;
    if (state.mailFilter === "week") return age <= 7;
    return true;
  });
  if (!visible.find((e) => e.id === state.selectedEmailId)) {
    state.selectedEmailId = visible[0] ? visible[0].id : null;
  }

  const list = $("#mail-list");
  list.replaceChildren();
  for (const e of visible) {
    const el = h(`
      <div class="mail-item ${e.unread ? "unread" : ""} ${e.id === state.selectedEmailId ? "selected" : ""}">
        <div class="mail-top">
          <span class="mail-from"><span class="mail-dot"></span>${esc(e.from_name)}</span>
          <span class="mail-time">${esc(fmtWhen(e.received_at))}</span>
        </div>
        <div class="mail-subject">${esc(e.subject)}</div>
        <div class="mail-snippet">${esc(e.snippet)}</div>
        ${e.tag !== "none" ? `<span class="tag tag-${e.tag}">${tagLabel(e.tag)}</span>` : ""}
      </div>`);
    el.addEventListener("click", async () => {
      state.selectedEmailId = e.id;
      await invoke("select_email", { id: e.id });
      renderInbox();
      refreshCounts();
    });
    list.appendChild(el);
  }
  if (!visible.length) list.appendChild(h(`<div class="empty-note" style="padding:16px;">No mail in this window.</div>`));

  renderReadingPane(visible.find((e) => e.id === state.selectedEmailId));
}
const tagLabel = (t) => ({ needs_reply: "Needs reply", turned_into_task: "Turned into task", fyi: "FYI" }[t] || "");

function renderReadingPane(email) {
  const pane = $("#reading-pane");
  pane.replaceChildren();
  if (!email) {
    pane.appendChild(h(`<div class="empty-note">Select a message.</div>`));
    return;
  }
  pane.append(
    h(`<div>
        <div class="reading-subject">${esc(email.subject)}</div>
        <div class="sender-row">
          <div class="avatar" style="${avatarStyle(email.from_name)}">${esc(initial(email.from_name))}</div>
          <div>
            <div class="sender-name">${esc(email.from_name)} <span>${esc(email.from_email)}</span></div>
            <div class="sender-sub">to me · ${esc(fmtWhen(email.received_at))}</div>
          </div>
        </div>
      </div>`),
    h(`<div class="mail-body">${esc(email.body)}</div>`)
  );
  if (email.draft) {
    const card = h(`
      <div class="card suggest-card">
        <div class="suggest-head">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none"><path d="M8 1.5 L9.6 6.4 L14.5 8 L9.6 9.6 L8 14.5 L6.4 9.6 L1.5 8 L6.4 6.4 Z" fill="var(--accent)"/></svg>
          <span class="suggest-label">Suggested reply</span>
          <span class="suggest-note">drafted locally · never sent without you</span>
        </div>
        <div class="suggest-body">${esc(email.draft)}</div>
        <div class="suggest-actions">
          <button class="btn btn-primary">Use draft</button>
          <button class="btn btn-ghost">Adjust tone…</button>
        </div>
      </div>`);
    const [useBtn, adjustBtn] = card.querySelectorAll("button");
    useBtn.addEventListener("click", () => confirmSend(email));
    adjustBtn.addEventListener("click", () => askAssistant("Adjust the tone of that draft"));
    pane.appendChild(card);
  }
}

function confirmSend(email) {
  const needsConfirm = state.settings?.security?.confirm_before_send !== false;
  const doSend = async (body) => {
    try {
      const msg = await invoke("send_reply", { id: email.id, body, confirmed: true });
      toast(msg);
      closeModal();
      renderInbox();
      refreshCounts();
    } catch (e) {
      toast(String(e));
    }
  };
  if (!needsConfirm) return doSend(email.draft);
  const body = h(`<div>
      <div style="font-size:12px;color:var(--text3);">To ${esc(email.from_name)} &lt;${esc(email.from_email)}&gt; — review before it leaves this ${esc(DEVICE)}.</div>
      <textarea></textarea>
    </div>`);
  body.querySelector("textarea").value = email.draft;
  openModal(`Re: ${email.subject}`, body, [
    { label: "Cancel", onClick: closeModal },
    { label: "Approve & send", primary: true, onClick: () => doSend(body.querySelector("textarea").value) },
  ]);
}

// ── Calendar ───────────────────────────────────────────────────────────────

async function renderCalendar() {
  const w = await invoke("get_week");
  const root = $("#view-calendar");
  root.replaceChildren(
    h(`<div class="view-head">
        <div class="view-title">${esc(w.label)}</div>
        <div class="insight-pill"><strong>✦</strong> Busiest day: ${esc(w.busiest_day)} · best focus window: ${esc(w.best_focus.trim())}</div>
      </div>`)
  );
  const grid = h(`<div class="week-grid"></div>`);
  for (const day of w.days) {
    const col = h(`
      <div class="day-col ${day.is_today ? "today" : ""}">
        <div class="day-head">
          <span class="day-name">${esc(day.name)}</span>
          <span class="day-date">${new Date(day.date + "T00:00:00Z").getUTCDate()}</span>
          ${day.is_today ? `<span class="today-badge">TODAY</span>` : ""}
        </div>
      </div>`);
    for (const ev of day.events) {
      const cls = ev.kind === "focus" ? "focus" : (ev.ai_created || (day.is_today && /review|prep/i.test(ev.title))) ? "hot" : "";
      col.appendChild(h(`
        <div class="cal-event ${cls}">
          <div class="cal-time">${esc(fmtClockShort(ev.start))}</div>
          <div class="cal-title">${esc(ev.title)}</div>
        </div>`));
    }
    grid.appendChild(col);
  }
  root.appendChild(grid);
}

// ── Tasks ──────────────────────────────────────────────────────────────────

async function renderTasks() {
  const [groups, stale] = await Promise.all([invoke("get_tasks"), invoke("get_stale_task_count")]);
  const root = $("#view-tasks");
  root.replaceChildren(
    h(`<div class="view-head">
        <div class="view-title">Tasks</div>
        ${stale > 0 ? `<div class="insight-pill"><strong>✦</strong> ${stale} task${stale === 1 ? " has" : "s have"} sat untouched for a week — reschedule or drop?</div>` : ""}
      </div>`)
  );
  const addRow = h(`
    <div class="add-task-row">
      <input placeholder="Add a task — press Enter (defaults to today)">
      <button class="btn btn-primary">Add</button>
    </div>`);
  const input = addRow.querySelector("input");
  const add = async () => {
    const title = input.value.trim();
    if (!title) return;
    await invoke("add_task", { title, due: todayIso() });
    input.value = "";
    renderTasks();
    refreshCounts();
  };
  input.addEventListener("keydown", (e) => e.key === "Enter" && add());
  addRow.querySelector("button").addEventListener("click", add);
  root.appendChild(addRow);

  for (const g of groups) {
    const wrap = h(`
      <div class="task-group">
        <div class="group-label ${g.bucket === "overdue" ? "overdue" : ""}">${esc(g.label)}</div>
        <div class="card task-list-card"></div>
      </div>`);
    const card = wrap.querySelector(".task-list-card");
    for (const t of g.items) {
      const urgent = g.bucket === "overdue";
      const line = h(`
        <div class="task-line task-row ${t.done ? "done" : ""} ${urgent ? "urgent" : ""}">
          <div class="task-ring">${t.done ? checkSvg() : ""}</div>
          <span class="task-title">${esc(t.title)}</span>
          <span class="task-meta">${esc(taskMeta(t, urgent))}</span>
        </div>`);
      line.addEventListener("click", async () => {
        await invoke("toggle_task", { id: t.id });
        renderTasks();
        refreshCounts();
      });
      card.appendChild(line);
    }
    root.appendChild(wrap);
  }
}

// ── Follow-ups ─────────────────────────────────────────────────────────────

async function renderFollowups() {
  const fups = await invoke("get_followups");
  const root = $("#view-followups");
  root.replaceChildren(
    h(`<div class="view-head">
        <div>
          <div class="view-title">Follow-ups</div>
          <div class="view-sub">Threads where you're waiting on someone — tracked automatically from sent mail.</div>
        </div>
      </div>`)
  );
  const table = h(`
    <div class="card fu-table">
      <div class="fu-head"><span>Waiting on</span><span>Thread</span><span>Sent</span><span></span></div>
    </div>`);
  for (const f of fups) {
    const row = h(`
      <div class="fu-row">
        <div class="fu-who"><div class="avatar sm" style="${avatarStyle(f.who)}">${esc(initial(f.who))}</div>${esc(f.who)}</div>
        <span class="fu-thread">${esc(f.thread)}</span>
        <span class="fu-age" style="color:${f.hot ? "var(--red)" : "var(--amber)"}">${f.age_days} days</span>
        <button class="fu-draft">✦ Draft nudge</button>
      </div>`);
    row.querySelector("button").addEventListener("click", () => askAssistant(`Draft a follow-up to ${firstName(f.who)}`));
    table.appendChild(row);
  }
  if (!fups.length) table.appendChild(h(`<div class="empty-note" style="padding:16px;">No open follow-ups — everyone has replied.</div>`));
  root.appendChild(table);
}

// ── Notes ──────────────────────────────────────────────────────────────────

async function renderNotes() {
  state.notes = await invoke("get_notes");
  if (!state.notes.find((n) => n.id === state.selectedNoteId)) {
    state.selectedNoteId = state.notes[0] ? state.notes[0].id : null;
  }
  const list = $("#note-list");
  list.replaceChildren();
  for (const n of state.notes) {
    const el = h(`
      <div class="note-item ${n.id === state.selectedNoteId ? "selected" : ""}">
        <div class="note-top">
          <span class="note-title">${esc(n.title)}</span>
          <span class="note-when">${esc(fmtWhen(n.updated_at))}</span>
        </div>
        <div class="note-snippet">${esc(n.body.replace(/\s+/g, " ").slice(0, 80))}</div>
        ${n.tag ? `<span class="note-tag">${esc(n.tag)}</span>` : ""}
      </div>`);
    el.addEventListener("click", () => { state.selectedNoteId = n.id; renderNotes(); });
    list.appendChild(el);
  }

  const pane = $("#note-pane");
  pane.replaceChildren();
  const note = state.notes.find((n) => n.id === state.selectedNoteId);
  if (!note) {
    pane.appendChild(h(`<div class="empty-note">Create a note to get started.</div>`));
    return;
  }
  pane.append(
    h(`<div>
        <div class="reading-subject">${esc(note.title)}</div>
        <div class="note-meta">${esc(note.meta)}</div>
      </div>`),
    h(`<div class="note-body">${esc(note.body || "(Empty page — content loads when opened in OneNote sync.)")}</div>`)
  );
  if (note.actions.length) {
    const card = h(`
      <div class="card suggest-card">
        <div class="suggest-head">
          <svg width="13" height="13" viewBox="0 0 16 16" fill="none"><path d="M8 1.5 L9.6 6.4 L14.5 8 L9.6 9.6 L8 14.5 L6.4 9.6 L1.5 8 L6.4 6.4 Z" fill="var(--accent)"/></svg>
          <span class="suggest-label">Action items found</span>
        </div>
      </div>`);
    for (const a of note.actions) {
      card.appendChild(h(`<div class="action-row"><span style="flex:1">${esc(a.text)}</span><span class="who">${esc(a.who)}</span></div>`));
    }
    const foot = h(`<div class="suggest-actions" style="padding-top:12px;"></div>`);
    if (note.actions_added) {
      foot.appendChild(h(`<span class="teams-done">✓ Added to Tasks</span>`));
    } else {
      const btn = h(`<button class="btn btn-primary">Add mine to Tasks</button>`);
      btn.addEventListener("click", async () => {
        const n = await invoke("note_actions_to_tasks", { id: note.id });
        toast(n ? `Added ${n} task${n === 1 ? "" : "s"} from this note.` : "Already added.");
        renderNotes();
        refreshCounts();
      });
      foot.appendChild(btn);
    }
    card.appendChild(foot);
    pane.appendChild(card);
  }
}

$("#btn-new-note").addEventListener("click", () => {
  const body = h(`<div>
      <div class="field"><label>Title</label><input id="nn-title" style="font-family:inherit;"></div>
      <textarea id="nn-body" placeholder="Write your note…"></textarea>
    </div>`);
  openModal("New note", body, [
    { label: "Cancel", onClick: closeModal },
    {
      label: "Create", primary: true,
      onClick: async () => {
        const note = await invoke("add_note", {
          title: body.querySelector("#nn-title").value,
          body: body.querySelector("#nn-body").value,
        });
        state.selectedNoteId = note.id;
        closeModal();
        renderNotes();
      },
    },
  ]);
});

// ── Teams ──────────────────────────────────────────────────────────────────

async function renderTeams() {
  const msgs = await invoke("get_teams");
  const root = $("#view-teams");
  const open = msgs.filter((m) => !m.handled).length;
  root.replaceChildren(
    h(`<div class="view-head">
        <div>
          <div class="view-title">Teams signals</div>
          <div class="view-sub">Mentions and requests from Microsoft Teams that look actionable — nothing else is read.</div>
        </div>
        <div class="insight-pill"><strong>✦</strong> ${open} of your recent messages need${open === 1 ? "s" : ""} you</div>
      </div>`)
  );
  const list = h(`<div class="teams-list"></div>`);
  for (const m of msgs) {
    const card = h(`
      <div class="card teams-card">
        <div class="avatar md" style="${avatarStyle(m.who)}">${esc(initial(m.who))}</div>
        <div class="teams-body">
          <div class="teams-top">
            <span class="teams-who">${esc(m.who)}</span>
            <span class="teams-chan">${esc(m.channel)} · ${esc(fmtWhen(m.at))}</span>
          </div>
          <div class="teams-text">${esc(m.text)}</div>
          <div class="teams-actions"></div>
        </div>
      </div>`);
    const actions = card.querySelector(".teams-actions");
    if (m.handled) {
      actions.replaceWith(h(`<div class="teams-done">✓ Handled</div>`));
    } else {
      const act = h(`<button class="teams-act">${m.suggested_action === "task" ? "+ Add as task" : "✦ Draft reply"}</button>`);
      act.addEventListener("click", async () => {
        const outcome = await invoke("teams_act", { id: m.id });
        assistantSay(outcome);
        renderTeams();
        refreshCounts();
      });
      const dis = h(`<button class="teams-dismiss">Dismiss</button>`);
      dis.addEventListener("click", async () => {
        await invoke("teams_dismiss", { id: m.id });
        renderTeams();
        refreshCounts();
      });
      actions.append(act, dis);
    }
    list.appendChild(card);
  }
  if (!msgs.length) list.appendChild(h(`<div class="empty-note">No actionable mentions right now.</div>`));
  root.appendChild(list);
}

// ── Settings ───────────────────────────────────────────────────────────────

const providerForm = { url: "", key: "", model: "", keyVisible: false, testStatus: null };

async function renderSettings() {
  const [settings, folders] = await Promise.all([invoke("get_settings"), invoke("get_folders")]);
  state.settings = settings;
  applyChrome();
  const root = $("#view-settings");
  root.replaceChildren(
    h(`<div>
        <div class="view-title">Privacy &amp; Access</div>
        <div class="view-sub">Control what Daybreak can connect to and read. Everything is processed on this ${esc(DEVICE)}.</div>
      </div>`)
  );

  root.appendChild(accountsSection(settings));
  root.appendChild(providerSection(settings));
  root.appendChild(integrationsSection(settings));
  root.appendChild(foldersSection(folders));
  root.appendChild(securitySection(settings));
}

function switchEl(on, disabled, onToggle) {
  const el = h(`<button class="switch ${on ? "on" : ""} ${disabled ? "disabled" : ""}" role="switch" aria-checked="${on}"></button>`);
  el.addEventListener("click", onToggle);
  return el;
}

async function saveSettings(mutate) {
  const s = structuredClone(state.settings);
  mutate(s);
  state.settings = await invoke("update_settings", { settings: s });
  renderSettings();
}

function accountsSection(s) {
  const wrap = h(`
    <div class="settings-section">
      <div class="section-label">Accounts</div>
      <div class="card settings-card" id="acct-card"></div>
    </div>`);
  const card = wrap.querySelector("#acct-card");
  const row = h(`
    <div class="settings-row">
      <div class="icon-tile" style="background:#0f6cbd">O</div>
      <div class="settings-main">
        <div class="settings-name">Outlook <span>${esc(s.user_email)}</span></div>
        <div class="settings-desc ${s.outlook_connected ? "ok" : "bad"}">${s.outlook_connected ? "Connected · syncing on demand" : "Disconnected — mail & calendar paused"}</div>
      </div>
    </div>`);
  const btn = h(`<button class="btn ${s.outlook_connected ? "btn-danger-ghost" : "btn-primary"}">${s.outlook_connected ? "Disconnect" : "Connect"}</button>`);
  btn.addEventListener("click", () => (s.outlook_connected ? disconnectOutlook() : connectOutlook()));
  row.appendChild(btn);
  card.appendChild(row);
  if (s.outlook_connected) {
    const syncBtn = h(`<div class="settings-row indent"><div class="settings-main"><div class="row-label">Sync now</div><div class="settings-desc">Pull mail, calendar and mentions immediately.</div></div><button class="btn btn-ghost">Sync</button></div>`);
    syncBtn.querySelector("button").addEventListener("click", async () => {
      try { toast(await invoke("sync_now")); renderView(); refreshCounts(); } catch (e) { toast(String(e)); }
    });
    card.appendChild(syncBtn);
  }
  const scopes = [
    { id: "mail", label: "Read mail", desc: "Inbox triage, follow-up tracking, suggested replies" },
    { id: "calendar", label: "Read & write calendar", desc: "Agenda, focus blocks, scheduling suggestions" },
    { id: "contacts", label: "Read contacts", desc: "Names and avatars only — never shared" },
  ];
  for (const sc of scopes) {
    const on = s.outlook_connected !== null && s.outlook_scopes[sc.id];
    const row = h(`
      <div class="settings-row indent">
        <div class="settings-main">
          <div class="row-label ${s.outlook_connected ? "" : "off"}">${esc(sc.label)}</div>
          <div class="settings-desc">${esc(sc.desc)}</div>
        </div>
      </div>`);
    row.appendChild(switchEl(on, false, () => saveSettings((x) => { x.outlook_scopes[sc.id] = !x.outlook_scopes[sc.id]; })));
    card.appendChild(row);
  }
  // Azure app id — required for the device-code sign-in.
  const idRow = h(`
    <div class="settings-row indent">
      <div class="settings-main">
        <div class="row-label">Azure app (client) ID</div>
        <div class="settings-desc">Your own Entra app registration — Daybreak talks to Microsoft directly, no middleman.</div>
        <div class="field" style="margin-top:6px;"><input placeholder="00000000-0000-0000-0000-000000000000" value="${esc(s.graph_client_id)}"></div>
      </div>
    </div>`);
  idRow.querySelector("input").addEventListener("change", (e) =>
    saveSettings((x) => { x.graph_client_id = e.target.value.trim(); }));
  card.appendChild(idRow);
  return wrap;
}

async function connectOutlook() {
  try {
    const start = await invoke("graph_connect_start");
    const body = h(`<div>
        <div>Enter this code at <a href="${esc(start.verification_uri)}" target="_blank" rel="noreferrer">${esc(start.verification_uri)}</a> to sign in with Microsoft:</div>
        <div class="device-code">${esc(start.user_code)}</div>
        <div style="font-size:11.5px;color:var(--text3);">Waiting for you to finish signing in… this window updates automatically.</div>
      </div>`);
    openModal("Connect Outlook", body, [{ label: "Cancel", onClick: closeModal }]);
    state.connectPollTimer = setInterval(async () => {
      try {
        const done = await invoke("graph_connect_poll");
        if (done) {
          closeModal();
          toast("Outlook connected — first sync complete.");
          renderSettings();
          refreshCounts();
        }
      } catch (e) {
        closeModal();
        toast(String(e));
      }
    }, 4000);
  } catch (e) {
    toast(String(e));
  }
}

async function disconnectOutlook() {
  await invoke("graph_disconnect");
  toast("Outlook disconnected — mail & calendar paused.");
  renderSettings();
}

function providerSection(s) {
  const wrap = h(`
    <div class="settings-section">
      <div class="section-label">AI model provider</div>
      <div class="card settings-card" id="prov-card"></div>
      <div class="section-note">Remote providers see only the text you send in a request — never your mailbox, calendar, or indexed files wholesale.</div>
    </div>`);
  const card = wrap.querySelector("#prov-card");
  const defs = [
    { id: "local", name: "Local model", desc: "llama.cpp on-device · fully offline" },
    { id: "claude", name: "Claude (private)", desc: "Your hosted Anthropic-compatible endpoint" },
    { id: "openai", name: "OpenAI (private)", desc: "Your hosted OpenAI-compatible endpoint" },
  ];
  const grid = h(`<div class="provider-grid"></div>`);
  for (const p of defs) {
    const el = h(`
      <button class="provider-card ${s.provider.kind === p.id ? "active" : ""}">
        <div class="provider-top"><span class="provider-dot"></span><span class="provider-name">${esc(p.name)}</span></div>
        <span class="provider-desc">${esc(p.desc)}</span>
      </button>`);
    el.addEventListener("click", () => saveSettings((x) => { x.provider.kind = p.id; }));
    grid.appendChild(el);
  }
  card.appendChild(grid);

  const remote = s.provider.kind !== "local";
  const hints = {
    claude: { url: "Anthropic-compatible /v1/messages endpoint on your private gateway.", model: "claude-sonnet-4-5" },
    openai: { url: "OpenAI-compatible /v1/chat/completions endpoint.", model: "gpt-4o" },
  };
  if (remote) {
    const hint = hints[s.provider.kind];
    const form = h(`
      <div class="provider-form">
        <div class="field">
          <label>Endpoint URL</label>
          <input id="mp-url" spellcheck="false" placeholder="https://your-gateway.internal/v1">
          <span class="hint">${esc(hint.url)}</span>
        </div>
        <div class="field-row">
          <div class="field" style="flex:1">
            <label>API key</label>
            <div class="key-wrap">
              <input id="mp-key" type="password" spellcheck="false" placeholder="sk-…">
              <button class="btn btn-ghost" id="mp-key-vis">Show</button>
            </div>
            <span class="hint">Stored in the system keychain — never in config files.</span>
          </div>
          <div class="field" style="width:200px">
            <label>Model name</label>
            <input id="mp-model" spellcheck="false" placeholder="${esc(hint.model)}">
          </div>
        </div>
      </div>`);
    form.querySelector("#mp-url").value = providerForm.url || s.provider.url;
    form.querySelector("#mp-model").value = providerForm.model || s.provider.model;
    form.querySelector("#mp-key").value = providerForm.key;
    form.querySelector("#mp-url").addEventListener("input", (e) => { providerForm.url = e.target.value; });
    form.querySelector("#mp-model").addEventListener("input", (e) => { providerForm.model = e.target.value; });
    form.querySelector("#mp-key").addEventListener("input", (e) => { providerForm.key = e.target.value; });
    form.querySelector("#mp-key-vis").addEventListener("click", () => {
      providerForm.keyVisible = !providerForm.keyVisible;
      const input = form.querySelector("#mp-key");
      input.type = providerForm.keyVisible ? "text" : "password";
      form.querySelector("#mp-key-vis").textContent = providerForm.keyVisible ? "Hide" : "Show";
    });
    card.appendChild(form);
  }

  const footer = h(`<div class="provider-footer"><div class="test-status" id="mp-status"></div></div>`);
  const status = footer.querySelector("#mp-status");
  if (providerForm.testStatus) {
    status.textContent = providerForm.testStatus.message;
    status.classList.add(providerForm.testStatus.ok ? "ok" : "bad");
  } else {
    status.textContent = remote ? "Not tested yet" : "Local model active · no network required";
  }
  if (remote) {
    const testBtn = h(`<button class="btn btn-ghost">Test connection</button>`);
    testBtn.addEventListener("click", async () => {
      status.textContent = "Testing…";
      status.className = "test-status";
      const cfg = { ...state.settings.provider, url: providerForm.url || state.settings.provider.url, model: providerForm.model || state.settings.provider.model };
      const res = await invoke("test_provider", { config: cfg, apiKey: providerForm.key || null });
      providerForm.testStatus = res;
      status.textContent = res.message;
      status.classList.add(res.ok ? "ok" : "bad");
    });
    footer.appendChild(testBtn);
  }
  const saveBtn = h(`<button class="btn btn-primary">Save</button>`);
  saveBtn.addEventListener("click", async () => {
    const cfg = {
      ...state.settings.provider,
      url: remote ? (providerForm.url || state.settings.provider.url) : state.settings.provider.url,
      model: remote ? (providerForm.model || state.settings.provider.model) : state.settings.provider.model,
    };
    const msg = await invoke("save_provider", { config: cfg, apiKey: providerForm.key || null });
    providerForm.key = "";
    assistantSay(msg);
    renderSettings();
  });
  footer.appendChild(saveBtn);
  card.appendChild(footer);
  return wrap;
}

function integrationsSection(s) {
  const wrap = h(`
    <div class="settings-section">
      <div class="section-label">Integrations</div>
      <div class="card settings-card"></div>
    </div>`);
  const card = wrap.querySelector(".settings-card");
  const defs = [
    { id: "teams", name: "Microsoft Teams", initial: "T", bg: "#4b53bc", on: "Connected · mentions & DMs only", off: "Disconnected — no messages read" },
    { id: "onenote", name: "Microsoft OneNote", initial: "N", bg: "#7719aa", on: "Connected · notebooks indexed locally", off: "Disconnected — notebooks not synced" },
  ];
  for (const d of defs) {
    const on = s.integrations[d.id];
    const row = h(`
      <div class="settings-row">
        <div class="icon-tile" style="background:${d.bg}">${d.initial}</div>
        <div class="settings-main">
          <div class="settings-name">${esc(d.name)}</div>
          <div class="settings-desc ${on ? "ok" : "bad"}">${on ? d.on : d.off}</div>
        </div>
      </div>`);
    const btn = h(`<button class="btn ${on ? "btn-danger-ghost" : "btn-primary"}">${on ? "Disconnect" : "Connect"}</button>`);
    btn.addEventListener("click", () => saveSettings((x) => { x.integrations[d.id] = !x.integrations[d.id]; }));
    row.appendChild(btn);
    card.appendChild(row);
  }
  return wrap;
}

function foldersSection(folders) {
  const wrap = h(`
    <div class="settings-section">
      <div class="section-label-row">
        <div class="section-label">Local file access</div>
        <button class="link-btn">+ Add folder…</button>
      </div>
      <div class="card settings-card"></div>
      <div class="section-note">Denied folders are never read, indexed, or mentioned by the assistant.</div>
    </div>`);
  wrap.querySelector(".link-btn").addEventListener("click", async () => {
    try {
      const rule = await invoke("pick_and_add_folder");
      if (rule) {
        toast(`Indexed ${rule.file_count} files in ${rule.path}`);
        renderSettings();
      }
    } catch (e) {
      toast(String(e));
    }
  });
  const card = wrap.querySelector(".settings-card");
  for (const f of folders) {
    const allowed = f.mode === "allow";
    const desc = allowed
      ? (f.indexed_at ? `Indexed · ${f.file_count.toLocaleString()} files` : "Allowed · indexing on next pass")
      : "Blocked — invisible to the assistant";
    const row = h(`
      <div class="settings-row">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" style="color:${allowed ? "var(--accent)" : "var(--text3)"};flex-shrink:0;"><path d="M1.5 3 h4.5 l1.5 2 h7 v8 h-13 Z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>
        <div class="settings-main">
          <div class="folder-path ${allowed ? "" : "off"}">${esc(f.path)}</div>
          <div class="settings-desc">${esc(desc)}</div>
        </div>
        <div class="seg">
          <button class="allow ${allowed ? "on" : ""}">Allow</button>
          <button class="deny ${allowed ? "" : "on"}">Deny</button>
        </div>
      </div>`);
    row.querySelector(".allow").addEventListener("click", async () => {
      await invoke("set_folder_mode", { id: f.id, mode: "allow" });
      renderSettings();
    });
    row.querySelector(".deny").addEventListener("click", async () => {
      await invoke("set_folder_mode", { id: f.id, mode: "deny" });
      renderSettings();
    });
    card.appendChild(row);
  }
  return wrap;
}

function securitySection(s) {
  const wrap = h(`
    <div class="settings-section">
      <div class="section-label">Security</div>
      <div class="card settings-card"></div>
    </div>`);
  const card = wrap.querySelector(".settings-card");
  const defs = [
    { id: "confirm_before_send", label: "Confirm before sending", desc: "Drafts always need your explicit approval before any email leaves" },
    { id: "offline_only", label: "Offline-only model", desc: "Block all network calls from the assistant, even for web lookups" },
    { id: "idle_lock", label: "Lock after 10 min idle", desc: `Require unlocking to reopen Daybreak on this ${DEVICE}` },
  ];
  for (const d of defs) {
    const row = h(`
      <div class="settings-row">
        <div class="settings-main">
          <div class="row-label">${esc(d.label)}</div>
          <div class="settings-desc">${esc(d.desc)}</div>
        </div>
      </div>`);
    row.appendChild(switchEl(s.security[d.id], false, () =>
      saveSettings((x) => { x.security[d.id] = !x.security[d.id]; })));
    card.appendChild(row);
  }
  const logRow = h(`
    <div class="settings-row">
      <div class="settings-main">
        <div class="row-label">Activity log</div>
        <div class="settings-desc">Every read Daybreak performed — mail, calendar, files — with timestamps.</div>
      </div>
      <button class="btn btn-ghost">View log</button>
    </div>`);
  logRow.querySelector("button").addEventListener("click", showActivityLog);
  card.appendChild(logRow);
  return wrap;
}

async function showActivityLog() {
  const entries = await invoke("get_activity");
  const body = h(`<div></div>`);
  if (!entries.length) body.appendChild(h(`<div class="empty-note">No activity recorded yet.</div>`));
  for (const e of entries) {
    const d = new Date(e.at);
    body.appendChild(h(`
      <div class="log-row">
        <span class="log-time">${d.toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })}</span>
        <span class="log-action">${esc(e.action)}</span>
        <span class="log-detail">${esc([e.target, e.detail].filter(Boolean).join(" — "))}</span>
      </div>`));
  }
  openModal("Activity log", body, [{ label: "Close", primary: true, onClick: closeModal }]);
}

// ── Assistant ──────────────────────────────────────────────────────────────

function setAiOpen(open) {
  state.aiOpen = open;
  $("#assistant").classList.toggle("hidden", !open);
  renderSidebar();
}

function renderChatMessage(m) {
  return h(`<div class="msg ${m.role === "me" ? "me" : "ai"}">${esc(m.text)}</div>`);
}

async function loadChat() {
  const history = await invoke("get_chat_history");
  const scroll = $("#chat-scroll");
  scroll.replaceChildren(...history.map(renderChatMessage));
  scroll.scrollTop = scroll.scrollHeight;
}

function assistantSay(text) {
  // Local UI echo for action outcomes (also persisted server-side as chat when relevant).
  setAiOpen(true);
  const scroll = $("#chat-scroll");
  scroll.appendChild(renderChatMessage({ role: "ai", text }));
  scroll.scrollTop = scroll.scrollHeight;
}

function setThinking(on) {
  state.thinking = on;
  const scroll = $("#chat-scroll");
  let el = scroll.querySelector(".thinking");
  if (on && !el) {
    scroll.appendChild(h(`<div class="thinking"><span></span><span></span><span></span></div>`));
    scroll.scrollTop = scroll.scrollHeight;
  } else if (!on && el) {
    el.remove();
  }
}

async function askAssistant(message) {
  setAiOpen(true);
  const scroll = $("#chat-scroll");
  scroll.appendChild(renderChatMessage({ role: "me", text: message }));
  setThinking(true);
  scroll.scrollTop = scroll.scrollHeight;
  try {
    const ex = await invoke("chat", { message });
    setThinking(false);
    const reply = ex.messages[ex.messages.length - 1];
    scroll.appendChild(renderChatMessage(reply));
    scroll.scrollTop = scroll.scrollHeight;
    state.offerFocusBlock = /block these on your calendar/i.test(reply.text);
    renderChips();
  } catch (e) {
    setThinking(false);
    assistantSay(`I hit an error: ${e}`);
  }
}

function renderChips() {
  const chips = $("#chips");
  chips.replaceChildren();
  const items = [];
  if (state.offerFocusBlock) {
    items.push({
      label: "✓ Yes — block the focus time",
      run: async () => {
        state.offerFocusBlock = false;
        const created = await invoke("block_focus_time");
        assistantSay(created.length
          ? `Done — blocked ${created.length} focus window${created.length === 1 ? "" : "s"} on today's calendar.`
          : "Today has no free hour-long stretch left to block.");
        renderChips();
        if (state.view === "calendar" || state.view === "today") renderView();
      },
    });
  }
  items.push(
    { label: "✦ Draft nudge", run: () => askAssistant("Draft a nudge to whoever has waited longest") },
    { label: "Plan my afternoon", run: () => askAssistant("Plan my afternoon") },
    { label: "Summarize inbox", run: () => askAssistant("Summarize my inbox") },
  );
  for (const c of items) {
    const el = h(`<button class="chip">${esc(c.label)}</button>`);
    el.addEventListener("click", c.run);
    chips.appendChild(el);
  }
}

$("#btn-send").addEventListener("click", sendFromInput);
$("#chat-input").addEventListener("keydown", (e) => e.key === "Enter" && sendFromInput());
function sendFromInput() {
  const input = $("#chat-input");
  const q = input.value.trim();
  if (!q) return;
  input.value = "";
  askAssistant(q);
}

// ── Chrome: theme, accent, badges ──────────────────────────────────────────

function applyChrome() {
  const s = state.settings;
  if (!s) return;
  document.documentElement.classList.toggle("rl-dark", s.theme === "dark");
  document.body.classList.toggle("rl-dark", s.theme === "dark");
  document.documentElement.style.setProperty("--accent", s.accent || "#4f6df5");
  const badge = $("#ai-badge");
  const local = s.provider.kind === "local";
  badge.textContent = local ? "on-device" : "private endpoint";
  badge.classList.toggle("remote", !local);
  $("#ai-foot").textContent = local
    ? `Runs entirely on this ${DEVICE}. Nothing leaves your device.`
    : "Your words go only to your private endpoint — nothing else is shared.";
  renderSidebar();
}

$("#btn-theme").addEventListener("click", () =>
  saveChromeSetting((s) => { s.theme = s.theme === "dark" ? "light" : "dark"; }));
$("#btn-settings").addEventListener("click", () => setView("settings"));
$("#btn-toggle-ai").addEventListener("click", () => setAiOpen(!state.aiOpen));
$("#btn-close-ai").addEventListener("click", () => setAiOpen(false));

async function saveChromeSetting(mutate) {
  const s = structuredClone(state.settings);
  mutate(s);
  state.settings = await invoke("update_settings", { settings: s });
  applyChrome();
  if (state.view === "settings") renderSettings();
}

window.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "j") {
    e.preventDefault();
    setAiOpen(!state.aiOpen);
  }
});

// ── Idle lock ──────────────────────────────────────────────────────────────

const IDLE_LIMIT_MS = 10 * 60 * 1000;
let idleTimer = null;
function armIdleLock() {
  clearTimeout(idleTimer);
  if (!state.settings?.security?.idle_lock) return;
  idleTimer = setTimeout(() => $("#lock-overlay").classList.remove("hidden"), IDLE_LIMIT_MS);
}
for (const evt of ["mousemove", "keydown", "mousedown", "wheel"]) {
  window.addEventListener(evt, () => {
    if ($("#lock-overlay").classList.contains("hidden")) armIdleLock();
  }, { passive: true });
}
$("#btn-unlock").addEventListener("click", () => {
  $("#lock-overlay").classList.add("hidden");
  armIdleLock();
});

// ── Boot ───────────────────────────────────────────────────────────────────

async function boot() {
  try {
    state.settings = await invoke("get_settings");
  } catch (e) {
    document.body.innerHTML = `<div style="padding:40px;font-size:14px;">Failed to start Daybreak: ${esc(String(e))}</div>`;
    return;
  }
  applyChrome();
  armIdleLock();
  renderChips();
  await loadChat();
  await refreshCounts();
  setView("today");
}

boot();
