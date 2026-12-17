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
