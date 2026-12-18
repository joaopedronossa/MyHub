import { invoke } from "@tauri-apps/api/core";
import { getSetting, healthCheck, isTauriRuntime, listSettings, searchLocal, setSetting } from "./tauri";

vi.mock("@tauri-apps/api/core", { spy: true });

afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it("usa apenas a memória na prévia, sem simular uma conexão ao banco", async () => {
  expect(isTauriRuntime()).toBe(false);
  expect(await healthCheck()).toMatchObject({ mode: "preview", ok: false, dbPath: "" });
  expect(await getSetting("focus.preset")).toBeNull();
  await setSetting("focus.preset", "Livre");
  expect(await getSetting<string>("focus.preset")).toBe("Livre");
  expect(await listSettings()).toEqual({ "focus.preset": "Livre" });
  expect(await searchLocal("ler")).toEqual([]);
  expect(invoke).not.toHaveBeenCalled();
});

it("encaminha os cinco comandos com os nomes e parâmetros do Rust", async () => {
  vi.stubGlobal("isTauri", true);
  expect(isTauriRuntime()).toBe(true);
  const bridge = vi.mocked(invoke);
  const health = { mode: "local", ok: true, dbPath: "myhub.db", schemaVersion: 1, appVersion: "0.1.0" };
  const note = { entityType: "note", entityId: "1", title: null, subject: null, body: "Ler" };
  bridge.mockResolvedValueOnce(health)
    .mockResolvedValueOnce("25/5")
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce({ "focus.preset": "Livre" })
    .mockResolvedValueOnce([note]);
  expect(await healthCheck()).toEqual(health);
  expect(await getSetting<string>("focus.preset")).toBe("25/5");
  await setSetting("focus.preset", "Livre");
  expect(await listSettings()).toEqual({ "focus.preset": "Livre" });
  expect(await searchLocal("ler", 5)).toEqual([note]);
  expect(bridge.mock.calls).toEqual([
    ["health_check"],
    ["get_setting", { key: "focus.preset" }],
    ["set_setting", { key: "focus.preset", value: "Livre" }],
    ["list_settings"],
    ["search_local", { query: "ler", limit: 5 }],
  ]);
});

it("preserva erros de IPC sem trocar silenciosamente para a prévia", async () => {
  vi.stubGlobal("isTauri", true);
  vi.mocked(invoke).mockRejectedValueOnce(new Error("Banco indisponível"));
  await expect(setSetting("focus.preset", "45/10")).rejects.toThrow("Banco indisponível");
});

it("respeita os 18 contratos da fase 2 e mantém os argumentos de notas e sessões no nível correto", async () => {
  vi.stubGlobal("isTauri", true);
  const ipc = await import("./tauri");
  const bridge = vi.mocked(invoke).mockResolvedValue(null);
  const filter = { view: "today", context: "trabalho" } as const;
  const task = { title: "Ler", nextAction: "Abrir", priority: "alta" } as const;
  const patch = { dueAt: null, estimateMin: null, subject: null, nextAction: null };
  const sweep = { taskIds: ["t"], action: "next_week" as const };
  await ipc.listTasks(filter);
  await ipc.listTodayFocus(5);
  await ipc.createTask(task);
  await ipc.updateTask("t", patch);
  await ipc.deleteTask("t");
  await ipc.sweepOverdueTasks(sweep);
  await ipc.listNotes({ search: "ler", includeArchived: true, limit: 4 });
  await ipc.createNote({ content: "Ler" });
  await ipc.updateNote("n", { pinned: true });
  await ipc.deleteNote("n");
  await ipc.promoteNoteToTask("n", task);
  await ipc.startFocusSession("t", 25);
  await ipc.finishFocusSession("s", 12, false);
  await ipc.listFocusSessions(3);
  await ipc.quickCaptureSubmit({ mode: "note", text: "Ler" });
  await ipc.showQuickCapture();
  await ipc.hideQuickCapture();
  await ipc.toggleQuickCapture();
  expect(bridge.mock.calls).toEqual([
    ["list_tasks", { filter }], ["list_today_focus", { limit: 5 }],
    ["create_task", { input: task }], ["update_task", { id: "t", input: patch }],
    ["delete_task", { id: "t" }], ["sweep_overdue_tasks", { input: sweep }],
    ["list_notes", { search: "ler", includeArchived: true, limit: 4 }],
    ["create_note", { input: { content: "Ler" } }], ["update_note", { id: "n", input: { pinned: true } }],
    ["delete_note", { id: "n" }], ["promote_note_to_task", { noteId: "n", input: task }],
    ["start_focus_session", { taskId: "t", plannedMin: 25 }],
    ["finish_focus_session", { sessionId: "s", actualMin: 12, completed: false }],
    ["list_focus_sessions", { limit: 3 }], ["quick_capture_submit", { input: { mode: "note", text: "Ler" } }],
    ["show_quick_capture", {}], ["hide_quick_capture", {}], ["toggle_quick_capture", {}],
  ]);
});

it("simula prazos locais, varredura atômica, promoção e sessões sem IPC", async () => {
  const ipc = await import("./tauri");
  const { endOfDay } = await import("./dates");
  const note = await ipc.createNote({ content: "Cálculo diferencial\nCapítulo 3" });
  const { task } = await ipc.promoteNoteToTask(note.id, { dueAt: endOfDay(-1) });
  await expect(ipc.promoteNoteToTask(note.id)).rejects.toThrow();
  expect(await ipc.listNotes({ search: "calc dif" })).toMatchObject([{ promotedTaskId: task.id }]);
  expect(await ipc.searchLocal("calc")).toHaveLength(2);
  await expect(ipc.sweepOverdueTasks({ taskIds: [task.id, "ausente"], action: "done" })).rejects.toThrow();
  expect(await ipc.listTodayFocus()).toMatchObject({ overdueCount: 1, todayTotal: 0 });
  await ipc.sweepOverdueTasks({ taskIds: [task.id], action: "next_week" });
  expect(await ipc.listTasks({ view: "upcoming" })).toMatchObject([{ dueAt: endOfDay(7) }]);
  await ipc.updateTask(task.id, { dueAt: null });
  const session = await ipc.startFocusSession(task.id, 25);
  expect(await ipc.listTodayFocus()).toMatchObject({ tasks: [{ status: "doing" }] });
  expect(await ipc.finishFocusSession(session.id, 8, false)).toMatchObject({ task: { focusMinutesSpent: 8 } });
  await expect(ipc.finishFocusSession(session.id, 8, false)).rejects.toThrow();
  await ipc.deleteTask(task.id);
  expect(await ipc.listFocusSessions(1)).toMatchObject([{ taskId: null, actualMin: 8 }]);
  expect(await ipc.listNotes()).toMatchObject([{ promotedTaskId: null }]);
  await ipc.deleteNote(note.id);
  expect(invoke).not.toHaveBeenCalled();
});

it("na captura da prévia, separa os prefixos de tarefas e preserva o texto de notas e eventos", async () => {
  const ipc = await import("./tauri");
  const text = "Revisar @faculdade #cálculo-1 !média /prova";
  expect(await ipc.quickCaptureSubmit({ mode: "task", text })).toMatchObject({
    task: { title: "Revisar", context: "faculdade", subject: "cálculo-1", priority: "media", kind: "prova" },
  });
  expect(await ipc.quickCaptureSubmit({ mode: "note", text })).toMatchObject({ note: { content: text } });
  expect(await ipc.quickCaptureSubmit({ mode: "event", text })).toMatchObject({ event: { title: text, source: "local" } });
});

it("encaminha os nove comandos de mídia, preservando filtros, ações e campos nulos", async () => {
  vi.stubGlobal("isTauri", true);
  const ipc = await import("./tauri");
  const bridge = vi.mocked(invoke).mockResolvedValue(null);
  const filter = { kind: "series", status: "active" } as const;
  const input = { kind: "series", title: "Dark" } as const;
  await ipc.listMedia(filter);
  await ipc.getMediaNow();
  await ipc.createMedia(input);
  await ipc.updateMedia("s", { creator: null });
  await ipc.advanceMediaProgress("s", { nextSeason: true });
  await ipc.deleteMedia("s");
  await ipc.searchBooks("Duna", 4);
  await ipc.searchSeries("Dark", 5);
  await ipc.syncLetterboxd("joao");
  expect(bridge.mock.calls).toEqual([
    ["list_media", { filter }], ["get_media_now", {}], ["create_media", { input }],
    ["update_media", { id: "s", input: { creator: null } }],
    ["advance_media_progress", { id: "s", input: { nextSeason: true } }],
    ["delete_media", { id: "s" }], ["search_books", { query: "Duna", limit: 4 }],
    ["search_series", { query: "Dark", limit: 5 }], ["sync_letterboxd", { username: "joao" }],
  ]);
});

it("mantém a prévia independente da rede, evita duplicatas e prioriza filmes assistidos", async () => {
  const ipc = await import("./tauri");
  const input = { kind: "book", title: "Duna", externalId: "OL1", progressTotal: 10 } as const;
  const book = await ipc.createMedia(input);
  await expect(ipc.createMedia({ ...input, externalId: " OL1 " })).rejects.toThrow(/já está/);
  await ipc.advanceMediaProgress(book.id, { deltaPages: 25 });
  expect(await ipc.getMediaNow()).toMatchObject({ book: null });
  await ipc.advanceMediaProgress(book.id, { deltaPages: -2 });
  const movie = await ipc.createMedia({ kind: "movie", title: "Rio", status: "done", watchedAt: "2020-01-01T12:00:00Z" });
  await ipc.createMedia({ kind: "movie", title: "Rio 2" });
  expect(await ipc.getMediaNow()).toMatchObject({ book: { progressCurrent: 8 }, movie });
  expect(await ipc.listMedia({ kind: "movie", status: "done" })).toEqual([movie]);
  expect(await ipc.searchBooks("Duna")).toEqual([]);
  expect(await ipc.searchSeries("Dark")).toEqual([]);
  await expect(ipc.syncLetterboxd()).rejects.toThrow(/Abra o aplicativo/);
  expect(invoke).not.toHaveBeenCalled();
  for (const item of await ipc.listMedia()) await ipc.deleteMedia(item.id);
});

it("encaminha os 17 comandos de agenda, Spotify e notificações conforme o contrato IPC", async () => {
  vi.stubGlobal("isTauri", true);
  const ipc = await import("./tauri");
  const bridge = vi.mocked(invoke).mockResolvedValue(null);
  const startAt = "2026-07-15T00:00:00-03:00";
  const endAt = "2026-07-16T00:00:00-03:00";
  const input = { title: "Seminário", startAt, endAt, allDay: true, syncToGoogle: true };
  const patch = { description: null, color: null };
  const config = { enabled: true, taskReminders: false, eventLeadMin: 30 };
  await ipc.listCalendarEvents(startAt, endAt);
  await ipc.createCalendarEvent(input);
  await ipc.updateCalendarEvent("e", patch);
  await ipc.deleteCalendarEvent("e");
  await ipc.googleCalendarStatus();
  await ipc.googleCalendarConnect("google-id", "exemplo", "estudos");
  await ipc.googleCalendarSync();
  await ipc.googleCalendarDisconnect();
  await ipc.spotifyStatus();
  await ipc.spotifyConnect("spotify-id");
  await ipc.spotifyDisconnect();
  await ipc.spotifyNowPlaying();
  await ipc.spotifySyncRecent();
  await ipc.listRecentTracks(8);
  await ipc.getNotificationSettings();
  await ipc.updateNotificationSettings(config);
  await ipc.sendTestNotification();
  expect(bridge.mock.calls).toStrictEqual([
    ["list_calendar_events", { startAt, endAt }],
    ["create_calendar_event", { input }],
    ["update_calendar_event", { id: "e", input: patch }],
    ["delete_calendar_event", { id: "e" }],
    ["google_calendar_status", {}],
    ["google_calendar_connect", { clientId: "google-id", clientSecret: "exemplo", calendarId: "estudos" }],
    ["google_calendar_sync", {}], ["google_calendar_disconnect", {}],
    ["spotify_status", {}], ["spotify_connect", { clientId: "spotify-id" }],
    ["spotify_disconnect", {}], ["spotify_now_playing", {}],
    ["spotify_sync_recent", {}], ["list_recent_tracks", { limit: 8 }],
    ["get_notification_settings", {}], ["update_notification_settings", { config }],
    ["send_test_notification", {}],
  ]);
});

it("reúne eventos da agenda e da captura na prévia, respeitando interseção, ordem e edição parcial", async () => {
  const ipc = await import("./tauri");
  const startAt = "2031-07-15T00:00:00-03:00";
  const endAt = "2031-07-16T00:00:00-03:00";
  const capture = await ipc.quickCaptureSubmit({ mode: "event", text: "Aula", startAt: "2031-07-15T13:00:00Z" });
  if (capture.mode !== "event") throw new Error("Esperava um evento da captura rápida.");
  const overnight = await ipc.createCalendarEvent({
    title: "Plantão", description: "Sala 2", color: "4", startAt: "2031-07-14T23:00:00-03:00", endAt: "2031-07-15T01:00:00-03:00",
  });
  const allDay = await ipc.createCalendarEvent({ title: "Festival", allDay: true, startAt, endAt, syncToGoogle: true });
  const before = await ipc.createCalendarEvent({ title: "Véspera", startAt: overnight.startAt, endAt: startAt });
  const after = await ipc.createCalendarEvent({ title: "Depois", startAt: endAt, endAt: "2031-07-16T10:00:00Z" });
  expect(allDay.source).toBe("local");
  expect(await ipc.listCalendarEvents(startAt, endAt)).toMatchObject([
    allDay, overnight, { id: capture.event.id, title: "Aula", source: "local", allDay: false, endAt: "2031-07-15T14:00:00.000Z" },
  ]);
  const updated = await ipc.updateCalendarEvent(overnight.id, { description: null });
  expect(updated).toEqual({ ...overnight, description: null });
  await expect(ipc.updateCalendarEvent(overnight.id, { endAt: overnight.startAt })).rejects.toThrow();
  await expect(ipc.createCalendarEvent({ title: " ", startAt, endAt })).rejects.toThrow();
  await ipc.deleteCalendarEvent(capture.event.id);
  expect(await ipc.listCalendarEvents(startAt, endAt)).toEqual([allDay, updated]);
  for (const item of [overnight, allDay, before, after]) await ipc.deleteCalendarEvent(item.id);
  expect(invoke).not.toHaveBeenCalled();
});

it("na prévia, mantém integrações desconectadas e valida preferências sem enviar notificações", async () => {
  const ipc = await import("./tauri");
  expect(await ipc.googleCalendarStatus()).toMatchObject({ connected: false, calendarId: "primary" });
  expect(await ipc.spotifyStatus()).toMatchObject({ connected: false, clientId: null });
  expect(await ipc.spotifyNowPlaying()).toBeNull();
  expect(await ipc.listRecentTracks()).toEqual([]);
  await expect(ipc.googleCalendarConnect("id")).rejects.toThrow(/Abra o aplicativo/);
  await expect(ipc.googleCalendarSync()).rejects.toThrow(/Abra o aplicativo/);
  await expect(ipc.spotifyConnect("id")).rejects.toThrow(/Abra o aplicativo/);
  await expect(ipc.spotifySyncRecent()).rejects.toThrow(/Abra o aplicativo/);
  await expect(ipc.sendTestNotification()).rejects.toThrow(/Abra o aplicativo/);
  const initial = await ipc.getNotificationSettings();
  expect(initial).toEqual({ enabled: true, taskReminders: true, eventLeadMin: 15 });
  const config = { enabled: false, taskReminders: false, eventLeadMin: 120 };
  expect(await ipc.updateNotificationSettings(config)).toEqual(config);
  for (const eventLeadMin of [4, 5.5, 121]) {
    await expect(ipc.updateNotificationSettings({ ...config, eventLeadMin })).rejects.toThrow(/5 e 120/);
  }
  expect(await ipc.getNotificationSettings()).toEqual(config);
  await ipc.updateNotificationSettings(initial);
  expect(invoke).not.toHaveBeenCalled();
});

it("encaminha os 14 comandos de jogos, Steam e Xbox conforme o contrato IPC", async () => {
  vi.stubGlobal("isTauri", true);
  const ipc = await import("./tauri");
  const bridge = vi.mocked(invoke).mockResolvedValue(null);
  const filter = { source: "steam" as const, status: "active" as const };
  const input = { title: "Hades", platform: "PC", status: "active" as const, playtimeMinutes: 120 };
  const patch = { status: "done" as const, rating: 5 };
  await ipc.listGames(filter);
  await ipc.getGameNow();
  await ipc.createGame(input);
  await ipc.updateGame("g1", patch);
  await ipc.deleteGame("g1");
  await ipc.gamesNowPlaying();
  await ipc.steamStatus();
  await ipc.steamConnect("steam-key", "joao");
  await ipc.steamSync();
  await ipc.steamDisconnect();
  await ipc.xboxStatus();
  await ipc.xboxConnect("xbox-key");
  await ipc.xboxSync();
  await ipc.xboxDisconnect();
  expect(bridge.mock.calls).toStrictEqual([
    ["list_games", { filter }],
    ["get_game_now", {}],
    ["create_game", { input }],
    ["update_game", { id: "g1", input: patch }],
    ["delete_game", { id: "g1" }],
    ["games_now_playing", {}],
    ["steam_status", {}],
    ["steam_connect", { apiKey: "steam-key", steamIdOrVanity: "joao" }],
    ["steam_sync", {}],
    ["steam_disconnect", {}],
    ["xbox_status", {}],
    ["xbox_connect", { apiKey: "xbox-key" }],
    ["xbox_sync", {}],
    ["xbox_disconnect", {}],
  ]);
});

it("encaminha os seis contratos de réplica e backup com os argumentos do IPC", async () => {
  vi.stubGlobal("isTauri", true);
  const ipc = await import("./tauri");
  const url = "libsql://teste.turso.io";
  const json = '{"formatVersion":1}';
  const bridge = vi.mocked(invoke).mockResolvedValue(null);
  await ipc.tursoStatus();
  await ipc.tursoConnect(url, "temporario");
  await ipc.tursoSync();
  await ipc.tursoDisconnect();
  await ipc.exportBackupJson();
  await ipc.importBackupJson(json, "replace");
  expect(bridge.mock.calls).toStrictEqual([
    ["turso_status", {}],
    ["turso_connect", { url, authToken: "temporario" }],
    ["turso_sync", {}],
    ["turso_disconnect", {}],
    ["export_backup_json", {}],
    ["import_backup_json", { json, mode: "replace" }],
  ]);
});

it("na prévia, mantém o Turso desconectado e confere backups em memória sem credenciais", async () => {
  const ipc = await import("./tauri");
  expect(await ipc.tursoStatus()).toEqual({
    configured: false, connected: false, url: null, lastSyncedAt: null, mode: "local",
  });
  await expect(ipc.tursoConnect("libsql://teste.turso.io", "temporario")).rejects.toThrow("Abra o aplicativo para usar este recurso.");
  await expect(ipc.tursoSync()).rejects.toThrow("Abra o aplicativo para usar este recurso.");
  expect(await ipc.tursoDisconnect()).toBeNull();
  await setSetting("focus.preset", "25/5");
  await setSetting("integrations.turso.url", "endereco-privado");
  await setSetting("objeto", { nested: [{ api_key: "valor-privado" }] });
  const note = await ipc.createNote({ content: "Leituras", tags: ["livros"] });
  const game = await ipc.createGame({ title: "Portal" });
  const result = await ipc.exportBackupJson();
  expect(result.suggestedFilename).toMatch(/^myhub-backup-\d{4}-\d{2}-\d{2}\.json$/);
  const data = JSON.parse(result.json);
  expect(data).toMatchObject({ formatVersion: 1, schemaVersion: 3, exportedAt: result.exportedAt });
  expect(data.settings["focus.preset"]).toEqual("25/5");
  expect(result.json).not.toMatch(/privado|temporario/);
  expect(data.notes).toContainEqual(expect.objectContaining({ id: note.id, tagsJson: '["livros"]' }));
  expect(data.games).toContainEqual(expect.objectContaining({ id: game.id, statusManual: true }));
  expect(result.counts).toMatchObject({ games: data.games.length, notes: data.notes.length, tasks: data.tasks.length });
  for (const mode of ["merge", "replace"] as const) {
    await expect(ipc.importBackupJson(result.json, mode)).resolves.toMatchObject({ mode, counts: result.counts });
  }
  for (const invalid of ["{", "{}", JSON.stringify({ ...data, schemaVersion: 1 }),
    JSON.stringify({ ...data, notes: [null] }), JSON.stringify({ ...data, settings: { authToken: "privado" } })]) {
    await expect(ipc.importBackupJson(invalid, "replace")).rejects.toThrow(/backup JSON/);
  }
  await ipc.deleteGame(game.id);
  await ipc.deleteNote(note.id);
  expect(invoke).not.toHaveBeenCalled();
});
