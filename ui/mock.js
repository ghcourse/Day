/* Browser-only development mock of the Tauri command surface.
   Loaded before app.js; inert inside the real desktop app. Lets the UI be
   developed and visually tested with `python -m http.server` — no Rust needed. */
(function () {
  if (window.__TAURI__ && window.__TAURI__.core) return;

  const uuid = () => crypto.randomUUID();
  const today = new Date();
  const iso = (d) => d.toISOString();
  const ymd = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  const dayAt = (offsetDays, h, m) => {
    const d = new Date(Date.UTC(today.getFullYear(), today.getMonth(), today.getDate() + offsetDays, h, m));
    return iso(d);
  };
  const daysAgo = (n) => ymd(new Date(today.getTime() - n * 86400000));
  const monday = (() => {
    const d = new Date(today);
    d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
    return d;
  })();
  const wd = (i, h, m) => {
    const d = new Date(Date.UTC(monday.getFullYear(), monday.getMonth(), monday.getDate() + i, h, m));
    return d;
  };

  const db = {
    settings: {
      theme: "light", accent: "#4f6df5",
      user_name: "Maya Chen", user_email: "maya.chen@northbeam.co",
      outlook_connected: false,
      outlook_scopes: { mail: true, calendar: true, contacts: false },
      security: { confirm_before_send: true, offline_only: true, idle_lock: false },
      integrations: { teams: true, onenote: true },
      provider: { kind: "local", url: "", model: "", local_url: "" },
      graph_client_id: "", last_sync: null,
    },
    tasks: [
      { title: "Send Q3 budget draft to finance", due: daysAgo(2), done: false, source: "user", source_label: "" },
      { title: "Review contractor invoice #2214", due: daysAgo(1), done: false, source: "email", source_label: "From Marcus's reminder" },
      { title: "Prep design review notes", due: ymd(today), done: false, source: "user", source_label: "" },
      { title: "Reply to Lena — onboarding doc", due: ymd(today), done: false, source: "user", source_label: "" },
      { title: "Book flights for the offsite", due: ymd(today), done: false, source: "user", source_label: "" },
      { title: "Confirm dentist appointment", due: ymd(today), done: true, source: "user", source_label: "" },
      { title: "Draft roadmap update for Monday", due: ymd(new Date(monday.getTime() + 7 * 86400000)), done: false, source: "user", source_label: "" },
      { title: "Performance self-review", due: ymd(new Date(monday.getTime() + 4 * 86400000)), done: false, source: "user", source_label: "" },
      { title: "Decide on Kite Labs trial", due: ymd(new Date(monday.getTime() + 3 * 86400000)), done: false, source: "email", source_label: "✦ Added by Daybreak from email" },
    ].map((t) => ({ id: uuid(), notes: "", created_at: iso(new Date(today.getTime() - 3 * 86400000)), completed_at: null, ...t })),
    events: [
      [0, 10, 0, 11, 0, "Sprint planning", "", "", "meeting", false],
      [0, 14, 0, 15, 0, "Vendor call", "", "", "meeting", false],
      [1, 9, 30, 9, 45, "Standup", "Zoom", "15 min", "meeting", false],
      [1, 13, 0, 14, 0, "Roadmap sync", "", "", "meeting", false],
      [2, 9, 30, 9, 45, "Standup", "Zoom", "15 min", "meeting", false],
      [2, 11, 0, 12, 0, "All hands", "", "", "meeting", false],
      [2, 14, 0, 16, 0, "Interviews ×2", "", "", "meeting", false],
      [2, 16, 30, 17, 30, "Budget review", "", "", "meeting", false],
      [3, 9, 30, 9, 45, "Standup", "Zoom", "15 min", "meeting", false],
      [3, 15, 0, 16, 0, "Portfolio crit", "", "", "meeting", false],
      [4, 9, 30, 9, 45, "Team standup", "Zoom", "15 min", "meeting", false],
      [4, 10, 15, 10, 45, "Prep: design review notes", "", "✦ Blocked by Daybreak", "prep", true],
      [4, 11, 0, 11, 40, "Design review — Priya", "Conf Rm B", "deck attached", "meeting", false],
      [4, 15, 0, 15, 30, "1:1 with Sam", "", "Weekly · 30 min", "meeting", false],
    ].map(([d, sh, sm, eh, em, title, location, meta, kind, ai]) => ({
      id: uuid(), title, start: iso(wd(d, sh, sm)), end: iso(wd(d, eh, em)), location, meta, kind, ai_created: ai,
    })),
    emails: [
      { from_name: "Priya Sharma", from_email: "priya@northbeam.co", subject: "Re: Design review agenda",
        snippet: "Can we add 10 min for the mobile flows? I have thoughts on…",
        body: "Hi Maya,\n\nLooking forward to 11. Can we add 10 minutes at the end for the mobile flows? I have thoughts on the onboarding step that I'd rather discuss live than write up.\n\nAlso — did the proposal land OK on your side? Haven't heard back from legal here yet.\n\nPriya",
        received_at: dayAt(0, 8, 12), unread: true, tag: "needs_reply",
        draft: "Hi Priya,\n\nAbsolutely — I'll extend us to 11:40 and put mobile flows last so we have room. The proposal landed fine; I was actually about to nudge you, so glad it's just legal being legal.\n\nSee you at 11,\nMaya" },
      { from_name: "Sam Okafor", from_email: "sam@northbeam.co", subject: "1:1 topics for today",
        snippet: "Two things: the hiring plan, and I want to talk about the on-call…",
        body: "Hey Maya,\n\nTwo things for our 1:1: the hiring plan for the platform role, and I want to talk about the on-call rotation — it's getting heavy for the two juniors.\n\nSam",
        received_at: dayAt(0, 7, 48), unread: true, tag: "needs_reply",
        draft: "Hey Sam,\n\nBoth on the list. On on-call: agreed it's lopsided — bring the current rotation and let's redraw it live. I'll pull the hiring plan doc before we meet.\n\nMaya" },
      { from_name: "Marcus Webb", from_email: "marcus@webbdesign.io", subject: "Invoice #2214 — gentle reminder",
        snippet: "Following up on the March invoice, let me know if anything is…",
        body: "Hi Maya,\n\nFollowing up on invoice #2214 from March — let me know if anything is holding it up on your end.\n\nThanks,\nMarcus",
        received_at: dayAt(-1, 16, 5), unread: true, tag: "turned_into_task",
        draft: "Hi Marcus,\n\nApologies for the wait — it's sitting with finance and I've flagged it this morning. You should see payment confirmation by Friday; I'll chase it personally if not.\n\nMaya" },
      { from_name: "Lena Ortiz", from_email: "lena@northbeam.co", subject: "Onboarding doc — v2 attached",
        snippet: "Incorporated most of your notes. Two open questions inline…",
        body: "Maya,\n\nV2 attached — incorporated most of your notes. Two open questions inline (marked in yellow). No rush, end of week is fine.\n\nLena",
        received_at: dayAt(-1, 11, 20), unread: false, tag: "none",
        draft: "Lena,\n\nThis reads much tighter — nice work. Answers to both open questions inline; the second one is really a call for Sam, so I've looped him in.\n\nMaya" },
      { from_name: "Kite Labs", from_email: "hello@kitelabs.dev", subject: "Your workspace trial ends soon",
        snippet: "Your team trial expires in 3 days. Upgrade now to keep…",
        body: "Your team trial expires in 3 days. Upgrade now to keep your boards and integrations.\n\n— The Kite Labs team",
        received_at: dayAt(-1, 9, 2), unread: false, tag: "fyi",
        draft: "(No reply needed — this is a notification. I've added “Decide on Kite Labs trial” to your tasks for Thursday.)" },
      { from_name: "Dana Liu", from_email: "dana@meridianvc.com", subject: "Lunch next week?",
        snippet: "Been too long! I'm downtown Tue/Wed — any chance you're free…",
        body: "Maya!\n\nBeen too long. I'm downtown Tuesday and Wednesday next week — any chance you're free for lunch? There's a new place on 5th I keep hearing about.\n\nDana",
        received_at: dayAt(-2, 13, 40), unread: false, tag: "none",
        draft: "Dana!\n\nYes — Tuesday works. You're free 12–1:30 that day. Want me to suggest 12:15 at the new place on 5th and send her an invite?" },
    ].map((e) => ({ id: uuid(), archived: false, ...e })),
    followups: [
      { who: "Priya Sharma", email: "priya@northbeam.co", thread: "Partnership proposal — Q3 terms", age: 6 },
      { who: "Tom Iwata", email: "tom@kitelabs.dev", thread: "Intro to Kite Labs", age: 9 },
      { who: "Marcus Webb", email: "marcus@webbdesign.io", thread: "Invoice #2214 approval", age: 4 },
      { who: "Lena Ortiz", email: "lena@northbeam.co", thread: "Onboarding doc feedback", age: 3 },
    ].map((f) => ({
      id: uuid(), who: f.who, email: f.email, thread: f.thread,
      sent_at: iso(new Date(today.getTime() - f.age * 86400000)),
      age_days: f.age, hot: f.age >= 5, resolved: false,
    })),
    notes: [{
      id: uuid(), title: "Design review — prep",
      body: "Agenda for 11:00 with Priya:\n\n1. Mobile flows — onboarding step (Priya has live feedback)\n2. Metrics from last sprint: activation +4.2%, drop-off still at step 3\n3. Partnership proposal status — legal on her side\n\nBring: latest Figma link, sprint dashboard.",
      meta: "OneNote · Work notebook · created 10:15 AM · linked to 11:00 meeting",
      tag: "✦ Drafted by Daybreak", updated_at: iso(today),
      actions: [
        { text: "Redraw on-call rotation with Sam", who: "Maya" },
        { text: "Finalize platform role JD", who: "Maya" },
        { text: "Send revised deck before review", who: "Priya" },
      ],
      actions_added: false,
    }],
    teams: [
      { who: "Sam Okafor", channel: "#platform", text: "@Maya can you approve the deploy freeze for Friday? Need a yes before standup tomorrow.", at: dayAt(0, 9, 41), suggested_action: "task" },
      { who: "Priya Sharma", channel: "DM", text: "Sending the revised deck 10 min before our review — flag anything major beforehand?", at: dayAt(0, 8, 55), suggested_action: "reply" },
      { who: "Lena Ortiz", channel: "#onboarding", text: "@Maya reminder — two open questions in the onboarding doc are blocking v3.", at: dayAt(-1, 15, 12), suggested_action: "task" },
    ].map((m) => ({ id: uuid(), dismissed: false, handled: false, ...m })),
    chat: [{ id: uuid(), role: "ai", at: iso(today),
      text: "Morning. I went through overnight mail: 12 new, 4 need replies. Your design review with Priya is at 11 — I blocked 10:15–10:45 to prep notes.\n\nOne flag: the partnership proposal to Priya has been quiet for 6 days. Want a gentle nudge drafted?" }],
    folders: [
      { path: "~/Documents/Northbeam", mode: "allow", file_count: 1204 },
      { path: "~/Desktop", mode: "allow", file_count: 86 },
      { path: "~/Documents/Finance", mode: "deny", file_count: 0 },
      { path: "~/Personal", mode: "deny", file_count: 0 },
    ].map((f) => ({ id: uuid(), indexed_at: f.mode === "allow" ? iso(today) : null, ...f })),
    activity: [{ id: 1, at: iso(today), action: "seed", target: "database", detail: "Initialized sample workspace data" }],
  };

  const log = (action, target, detail) =>
    db.activity.unshift({ id: db.activity.length + 1, at: iso(new Date()), action, target, detail });

  const bucketOf = (t) => {
    if (!t.due) return "no_date";
    const td = ymd(today);
    if (t.due < td && !t.done) return "overdue";
    if (t.due <= td) return "today";
    const nextMonday = ymd(new Date(monday.getTime() + 7 * 86400000));
    return t.due < nextMonday ? "this_week" : "later";
  };

  function dashboard() {
    const todays = db.events.filter((e) => e.start.slice(0, 10) === iso(wd((today.getDay() + 6) % 7, 12, 0)).slice(0, 10));
    const due = db.tasks.filter((t) => ["today", "overdue"].includes(bucketOf(t)));
    const nudges = [...db.followups].sort((a, b) => b.age_days - a.age_days).slice(0, 3);
    const hot = nudges[0];
    return {
      greeting: `Good ${today.getHours() < 12 ? "morning" : today.getHours() < 17 ? "afternoon" : "evening"}, Maya`,
      date_line: `${today.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" })} · ${todays.filter((e) => e.kind === "meeting").length} meetings · ${due.filter((t) => !t.done).length} tasks due`,
      briefing: `Good morning, Maya. ${todays.length} meetings today. You have a clean focus window this afternoon — worth protecting. 1 task is overdue, and ${hot ? `${hot.who} hasn't replied to “${hot.thread}” in ${hot.age_days} days — want me to draft a nudge?` : ""}`,
      agenda: todays,
      focus_windows: [{ start: dayAt(0, 12, 0), end: dayAt(0, 15, 0), minutes: 180 }],
      due_today: due,
      nudges,
      last_sync: null,
    };
  }

  const handlers = {
    get_settings: () => db.settings,
    update_settings: ({ settings }) => Object.assign(db.settings, settings),
    get_dashboard: dashboard,
    get_week: () => ({
      label: `${monday.toLocaleDateString(undefined, { month: "long", day: "numeric" })} – ${new Date(monday.getTime() + 4 * 86400000).getDate()}`,
      days: [0, 1, 2, 3, 4].map((i) => ({
        name: ["Mon", "Tue", "Wed", "Thu", "Fri"][i],
        date: ymd(new Date(monday.getTime() + i * 86400000)),
        is_today: ymd(new Date(monday.getTime() + i * 86400000)) === ymd(today),
        events: db.events.filter((e) => e.start.slice(0, 10) === ymd(new Date(monday.getTime() + i * 86400000))),
      })),
      busiest_day: "Wed",
      best_focus: "today 2–4",
    }),
    get_inbox: () => {
      const emails = db.emails.filter((e) => !e.archived);
      return {
        emails,
        needs_reply: emails.filter((e) => e.tag === "needs_reply").length,
        turned_into_tasks: emails.filter((e) => e.tag === "turned_into_task").length,
        fyi: emails.filter((e) => e.tag === "fyi").length,
        unread: emails.filter((e) => e.unread).length,
      };
    },
    select_email: ({ id }) => {
      const e = db.emails.find((x) => x.id === id);
      e.unread = false;
      log("mail.read", id, "Opened message");
      return e;
    },
    send_reply: ({ id, confirmed }) => {
      if (db.settings.security.confirm_before_send && !confirmed) throw "confirmation required";
      const e = db.emails.find((x) => x.id === id);
      e.unread = false;
      log("mail.outbox", e.from_email, `Re: ${e.subject}`);
      return "Outlook isn't connected — the reply is saved to the activity log outbox instead.";
    },
    archive_fyi: () => {
      let n = 0;
      for (const e of db.emails) if (e.tag === "fyi" && !e.archived) { e.archived = true; n++; }
      return n;
    },
    get_tasks: () => {
      const labels = { overdue: "Overdue", today: "Today", this_week: "This week", later: "Later", no_date: "Someday" };
      return ["overdue", "today", "this_week", "later", "no_date"]
        .map((b) => ({ bucket: b, label: labels[b], items: db.tasks.filter((t) => bucketOf(t) === b) }))
        .filter((g) => g.items.length);
    },
    toggle_task: ({ id }) => {
      const t = db.tasks.find((x) => x.id === id);
      t.done = !t.done;
      return t.done;
    },
    add_task: ({ title, due }) => {
      const t = { id: uuid(), title, notes: "", due: due || null, done: false, source: "user", source_label: "", created_at: iso(new Date()), completed_at: null };
      db.tasks.push(t);
      return t;
    },
    get_stale_task_count: () => 2,
    get_followups: () => db.followups.filter((f) => !f.resolved),
    get_followup_nudge: ({ id }) => {
      const f = db.followups.find((x) => x.id === id);
      return `Hi ${f.who.split(" ")[0]} — just floating “${f.thread}” back to the top of your inbox.`;
    },
    get_notes: () => db.notes,
    add_note: ({ title, body }) => {
      const n = { id: uuid(), title: title || "Untitled", body, meta: "Local", tag: null, updated_at: iso(new Date()), actions: [], actions_added: false };
      db.notes.unshift(n);
      return n;
    },
    note_actions_to_tasks: ({ id }) => {
      const n = db.notes.find((x) => x.id === id);
      if (n.actions_added) return 0;
      const mine = n.actions.filter((a) => a.who === "Maya");
      for (const a of mine) handlers.add_task({ title: a.text, due: ymd(today) });
      n.actions_added = true;
      return mine.length;
    },
    get_teams: () => db.teams.filter((m) => !m.dismissed),
    teams_act: ({ id }) => {
      const m = db.teams.find((x) => x.id === id);
      m.handled = true;
      if (m.suggested_action === "task") {
        handlers.add_task({ title: `Follow up: ${m.who} in ${m.channel}`, due: ymd(today) });
        return `Added “${m.text.slice(0, 40)}…” to Tasks, due tomorrow.`;
      }
      return `Draft: “Will do — I'll take a look as soon as it lands.” Send it to ${m.who.split(" ")[0]}?`;
    },
    teams_dismiss: ({ id }) => {
      const m = db.teams.find((x) => x.id === id);
      m.dismissed = true;
      m.handled = true;
    },
    chat: ({ message }) => {
      const me = { id: uuid(), role: "me", text: message, at: iso(new Date()) };
      const lower = message.toLowerCase();
      let text = "I can answer from your mail, calendar, tasks and follow-ups — all on this device. Try “plan my afternoon”, “summarize my inbox”, or “draft a nudge to Priya”.";
      if (lower.includes("nudge") || lower.includes("follow")) {
        text = "Here's a draft for Priya:\n\n“Hi Priya — just floating the partnership proposal back to the top of your inbox. Happy to walk through the numbers on a quick call this week if that's easier. No rush if you're still reviewing.”\n\nWarm but light. Want it firmer, or shall I open it in a reply?";
      } else if (lower.includes("plan")) {
        text = "Your afternoon: 1:1 with Sam at 3:00, otherwise clear after 2 PM.\n\nSuggestion — 2:00–3:00 deep work on the roadmap update, then clear the overdue tasks, and finish with a 30-minute inbox sweep. Shall I block these on your calendar?";
      } else if (lower.includes("inbox") || lower.includes("summar")) {
        text = "Quick sweep: 3 unread. 2 need replies (Priya, Sam — drafts ready on each). 1 became a task. The rest is FYI/newsletters — archive them all?";
      } else if (lower.includes("alert") || lower.includes("notification")) {
        text = "Scanned 1 notification/alert email from the past week. Actions needed:\n\n1. Kite Labs — “Your workspace trial ends soon”\n\nAnything routine I can archive for you?";
      } else if (lower.includes("agenda") || lower.includes("meeting")) {
        text = "Today's agenda:\n· 9:30 — Team standup\n· 11:00 — Design review — Priya\n· 3:00 — 1:1 with Sam\nBest focus window: 12:00–3:00 (180 min).";
      }
      const ai = { id: uuid(), role: "ai", text, at: iso(new Date()) };
      db.chat.push(me, ai);
      return { messages: [me, ai], kind: lower.includes("nudge") ? "draft" : "none" };
    },
    get_chat_history: () => db.chat,
    save_provider: ({ config }) => {
      db.settings.provider = config;
      return config.kind === "local"
        ? "Saved — Daybreak is using the on-device model. Nothing leaves this machine."
        : `Saved — assistant requests now go to your private ${config.kind === "claude" ? "Claude" : "OpenAI"} endpoint. The API key is in the system keychain.`;
    },
    test_provider: ({ config }) => {
      if (db.settings.security.offline_only && config.kind !== "local") {
        return { ok: false, message: "✕ Offline-only mode is on — turn it off under Security to use a remote endpoint", latency_ms: 0 };
      }
      return config.url
        ? { ok: true, message: "✓ Connected — model responded in 320 ms", latency_ms: 320 }
        : { ok: false, message: "✕ Could not reach endpoint — check URL and key", latency_ms: 0 };
    },
    get_folders: () => db.folders,
    pick_and_add_folder: () => {
      const f = { id: uuid(), path: "~/Documents/Projects", mode: "allow", file_count: 42, indexed_at: iso(new Date()) };
      db.folders.push(f);
      log("file.index", f.path, "Indexed 42 files");
      return f;
    },
    set_folder_mode: ({ id, mode }) => {
      const f = db.folders.find((x) => x.id === id);
      f.mode = mode;
      if (mode === "deny") { f.file_count = 0; f.indexed_at = null; }
      else { f.file_count = 42; f.indexed_at = iso(new Date()); }
      log("folder.mode", f.path, mode === "allow" ? "Folder allowed and indexed" : "Folder denied — index purged");
    },
    get_activity: () => db.activity,
    block_focus_time: () => {
      const ev = { id: uuid(), title: "Focus window", start: dayAt(0, 12, 0), end: dayAt(0, 15, 0), location: "", meta: "No meetings · protect it", kind: "focus", ai_created: true };
      db.events.push(ev);
      log("calendar.write", "today", "Blocked 1 focus window");
      return [ev];
    },
    graph_connect_start: () => { throw "Set your Azure AD application (client) ID in Privacy & Access first"; },
    graph_connect_poll: () => false,
    graph_disconnect: () => { db.settings.outlook_connected = false; },
    sync_now: () => { throw "Outlook is not connected"; },
  };

  window.__DAYBREAK_MOCK__ = {
    invoke: (cmd, args) =>
      new Promise((resolve, reject) => {
        setTimeout(() => {
          try {
            const fn = handlers[cmd];
            if (!fn) return reject(`mock: unknown command ${cmd}`);
            resolve(fn(args || {}));
          } catch (e) {
            reject(e);
          }
        }, 30);
      }),
  };
})();
