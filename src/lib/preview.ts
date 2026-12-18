import { parseQuickTask } from "@/features/quick-capture/parseQuickTask";
import { version } from "../../package.json";
import { endOfDay, localDateTime } from "./dates";
import type {
  BackupCounts, BackupExportResult, BackupImportMode, BackupImportSummary, TursoStatus,
  CalendarEvent, CreateCalendarEventInput, UpdateCalendarEventInput, NotificationConfig,
  AdvanceMediaInput, CreateMediaInput, MediaFilter, MediaItem, UpdateMediaInput,
  CreateGameInput, GameFilter, GameItem, UpdateGameInput,
  CreateNoteInput, CreateTaskInput, FocusSession, Note, NoteFilter, PromoteNoteInput,
  QuickCaptureInput, QuickCaptureResult, SearchResult, SweepTasksInput, Task, TaskFilter,
  UpdateNoteInput, UpdateTaskInput,
} from "./tauri";

// A prévia vive apenas nesta aba. Substituir os objetos mantém os snapshots do Query intactos.
const tasks = new Map<string, Task>();
const notes = new Map<string, Note>();
const sessions = new Map<string, FocusSession>();
const now = () => new Date().toISOString();
const newest = <T,>(map: Map<string, T>) => Array.from(map.values()).reverse();

function get<T>(map: Map<string, T>, id: string) {
  const value = map.get(id);
  if (!value) throw new Error("Item não encontrado.");
  return value;
}

function required(text: string) {
  if (!text.trim()) throw new Error("Digite algum texto.");
  return text.trim();
}

function minutes(value?: number | null) {
  if (value != null && (!Number.isSafeInteger(value) || value < 0)) throw new Error("Minutos inválidos.");
  return value ?? null;
}

function saveTask(task: Task) {
  const value = {
    ...task, title: required(task.title), subject: task.subject?.trim() || null,
    nextAction: task.nextAction?.trim() || null, estimateMin: minutes(task.estimateMin),
    dueAt: task.dueAt == null ? null : new Date(task.dueAt).toISOString(),
    completedAt: task.status === "done" ? task.completedAt ?? now() : null,
  };
  tasks.set(task.id, value);
  return value;
}

export function createTask(input: CreateTaskInput) {
  return saveTask({
    id: crypto.randomUUID(), createdAt: now(), completedAt: null, focusMinutesSpent: 0,
    context: "pessoal", priority: "media", kind: "tarefa", status: "todo",
    dueAt: null, nextAction: null, subject: null, estimateMin: null, ...input,
  });
}

export function updateTask(id: string, input: UpdateTaskInput) {
  return saveTask({ ...get(tasks, id), ...input });
}

export function deleteTask(id: string) {
  if (!tasks.delete(id)) throw new Error("Tarefa não encontrada.");
  for (const note of notes.values()) {
    if (note.promotedTaskId === id) notes.set(note.id, { ...note, promotedTaskId: null });
  }
  for (const session of sessions.values()) {
    if (session.taskId === id) sessions.set(session.id, { ...session, taskId: null });
  }
  return null;
}

const priority = { alta: 0, media: 1, baixa: 2 };
export function listTasks({ view = "all", context }: TaskFilter = {}) {
  const midnight = (offset: number) => new Date().setHours(24 * offset, 0, 0, 0);
  const [today, tomorrow, afterWeek] = [0, 1, 8].map(midnight);
  return newest(tasks).filter((task) => {
    if (context && task.context !== context) return false;
    if (view === "done") return task.status === "done";
    if (task.status === "done") return false;
    const due = task.dueAt ? Date.parse(task.dueAt) : NaN;
    switch (view) {
      case "today": return task.dueAt ? due >= today && due < tomorrow : task.status === "doing";
      case "upcoming": return due >= tomorrow && due < afterWeek;
      case "overdue": return due < today;
      case "all": return true;
    }
  }).sort((a, b) => {
    if (view === "done") return b.completedAt!.localeCompare(a.completedAt!);
    const fallback = view === "today" ? "" : "Z";
    const due = (a.dueAt ?? fallback).localeCompare(b.dueAt ?? fallback);
    const rank = priority[a.priority] - priority[b.priority];
    return view === "today" ? rank || due : due || rank;
  });
}

export function listTodayFocus(limit = 5) {
  const today = listTasks({ view: "today" }).sort((a, b) =>
    Number(b.status === "doing") - Number(a.status === "doing") || Number(!!b.dueAt) - Number(!!a.dueAt));
  return {
    tasks: today.slice(0, Math.min(5, Math.max(3, limit))),
    todayTotal: today.length, overdueCount: listTasks({ view: "overdue" }).length,
  };
}

export function sweepOverdueTasks({ taskIds, action }: SweepTasksInput) {
  const overdue = new Set(listTasks({ view: "overdue" }).map((task) => task.id));
  if (!taskIds.length || !taskIds.every((id) => overdue.delete(id))) throw new Error("Revise a seleção.");
  if (action === "delete") {
    taskIds.forEach(deleteTask);
    return [];
  }
  const input = action === "done" ? { status: "done" as const }
    : { dueAt: endOfDay({ today: 0, tomorrow: 1, next_week: 7 }[action]) };
  return taskIds.map((id) => updateTask(id, input));
}

const normalize = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
function matches(text: string, query: string) {
  const words = normalize(text).split(/[^\p{L}\p{N}]+/u);
  const terms = normalize(query).match(/[\p{L}\p{N}]+/gu);
  return terms?.every((term) => words.some((word) => word.startsWith(term))) ?? false;
}

export function listNotes({ search, includeArchived, limit }: NoteFilter = {}) {
  return newest(notes).filter((note) => (includeArchived || !note.archived)
    && (!search?.trim() || matches(note.content, search)))
    .sort((a, b) => Number(b.pinned) - Number(a.pinned)).slice(0, limit);
}

function saveNote(note: Note) {
  const value = { ...note, content: required(note.content), updatedAt: now() };
  notes.set(note.id, value);
  return value;
}

export function createNote(input: CreateNoteInput) {
  return saveNote({
    id: crypto.randomUUID(), createdAt: now(), updatedAt: now(), archived: false,
    pinned: false, tags: [], promotedTaskId: null, ...input,
  });
}

export function updateNote(id: string, input: UpdateNoteInput) {
  return saveNote({ ...get(notes, id), ...input });
}

export function deleteNote(id: string) {
  if (!notes.delete(id)) throw new Error("Nota não encontrada.");
  return null;
}

export function promoteNoteToTask(id: string, input: PromoteNoteInput = {}) {
  const note = get(notes, id);
  if (note.promotedTaskId) throw new Error("Esta nota já tem uma tarefa.");
  const title = Array.from(note.content.split("\n")[0]).slice(0, 120).join("");
  const task = createTask({ title, ...input });
  return { task, note: saveNote({ ...note, promotedTaskId: task.id }) };
}

export function searchLocal(query: string, limit = 20): SearchResult[] {
  const results: SearchResult[] = [];
  for (const task of tasks.values()) {
    const { id, title, nextAction, subject } = task;
    if (matches([title, nextAction, subject].join(" "), query)) {
      results.push({ entityType: "task", entityId: id, title, body: nextAction, subject });
    }
  }
  for (const note of notes.values()) {
    if (matches(note.content, query)) {
      results.push({ entityType: "note", entityId: note.id, title: null, body: note.content, subject: null });
    }
  }
  return results.slice(0, Math.min(100, limit));
}

export function startFocusSession(taskId?: string, plannedMin?: number) {
  const session: FocusSession = {
    id: crypto.randomUUID(), taskId: taskId ?? null, plannedMin: minutes(plannedMin),
    actualMin: 0, completed: false, startedAt: now(), endedAt: null,
  };
  if (taskId && get(tasks, taskId).status === "todo") updateTask(taskId, { status: "doing" });
  sessions.set(session.id, session);
  return session;
}

export function finishFocusSession(id: string, actualMin: number, completed: boolean) {
  const current = get(sessions, id);
  if (current.endedAt) throw new Error("Sessão já encerrada.");
  minutes(actualMin);
  const session = { ...current, actualMin, completed, endedAt: now() };
  const task = session.taskId ? get(tasks, session.taskId) : null;
  sessions.set(id, session);
  return { session, task: task && saveTask({ ...task, focusMinutesSpent: task.focusMinutesSpent + actualMin }) };
}

export const listFocusSessions = (limit?: number) => newest(sessions).slice(0, limit);

export function quickCaptureSubmit(input: QuickCaptureInput): QuickCaptureResult {
  const { mode, text } = input;
  if (mode === "note") return { mode, note: createNote({ content: text }) };
  if (mode === "event") {
    const next = new Date();
    next.setHours(next.getHours() + 1, 0, 0, 0);
    const start = input.startAt ? new Date(input.startAt) : next;
    const end = input.endAt ? new Date(input.endAt) : new Date(start.getTime() + 3_600_000);
    return { mode, event: createCalendarEvent({
      title: text, allDay: input.allDay ?? false,
      startAt: start.toISOString(), endAt: end.toISOString(),
    }) };
  }
  const task = { ...parseQuickTask(text), dueAt: input.dueAt, nextAction: input.nextAction };
  return { mode, task: createTask(task) };
}

const calendar = new Map<string, CalendarEvent>();

function interval(startAt: string, endAt: string) {
  const start = Date.parse(startAt);
  const end = Date.parse(endAt);
  if (!(end > start)) throw new Error("Revise o horário de término.");
  return { start, end };
}

export function listCalendarEvents(startAt: string, endAt: string) {
  const { start, end } = interval(startAt, endAt);
  return Array.from(calendar.values())
    .filter((item) => Date.parse(item.endAt) > start && Date.parse(item.startAt) < end)
    .sort((a, b) => Number(b.allDay) - Number(a.allDay) || Date.parse(a.startAt) - Date.parse(b.startAt));
}

function saveEvent<T extends CalendarEvent>(event: T) {
  interval(event.startAt, event.endAt);
  const value = { ...event, title: required(event.title), description: event.description?.trim() || null };
  calendar.set(value.id, value);
  return value;
}

export function createCalendarEvent({ title, startAt, endAt, description = null, allDay = false, color = null }: CreateCalendarEventInput) {
  return saveEvent({
    id: crypto.randomUUID(), source: "local", externalId: null, calendarId: null, syncedAt: null,
    title, startAt, endAt, description, allDay, color,
  });
}

export function updateCalendarEvent(id: string, input: UpdateCalendarEventInput) {
  return saveEvent({ ...get(calendar, id), ...input });
}

export function deleteCalendarEvent(id: string) {
  if (!calendar.delete(id)) throw new Error("Evento não encontrado.");
  return null;
}

export const googleCalendarStatus = () => ({
  connected: false, hasClientId: false, hasClientSecret: false, calendarId: "primary",
  lastSyncedAt: null, redirectUri: "http://127.0.0.1:43821/oauth/google/callback",
});

export const spotifyStatus = () => ({
  connected: false, clientId: null, lastSyncedAt: null,
  redirectUri: "http://127.0.0.1:43821/oauth/spotify/callback",
});

export function desktopOnly(): never {
  throw new Error("Abra o aplicativo para usar este recurso.");
}

let notifications: NotificationConfig = { enabled: true, taskReminders: true, eventLeadMin: 15 };
export const getNotificationSettings = () => ({ ...notifications });

export function updateNotificationSettings(config: NotificationConfig) {
  if (!Number.isInteger(config.eventLeadMin) || config.eventLeadMin < 5 || config.eventLeadMin > 120) {
    throw new Error("Escolha uma antecedência entre 5 e 120 minutos.");
  }
  notifications = { ...config };
  return getNotificationSettings();
}

const media = new Map<string, MediaItem>();
const statusOrder = { active: 0, queue: 1, paused: 2, done: 3 };

export function listMedia({ kind, status }: MediaFilter = {}) {
  return newest(media).filter((item) => (!kind || item.kind === kind) && (!status || item.status === status))
    .sort((a, b) => {
      if ((a.kind === "movie") !== (b.kind === "movie")) return a.kind === "movie" ? 1 : -1;
      const rank = a.kind === "movie"
        ? Date.parse(b.watchedAt ?? b.updatedAt) - Date.parse(a.watchedAt ?? a.updatedAt)
        : statusOrder[a.status] - statusOrder[b.status];
      return rank || b.updatedAt.localeCompare(a.updatedAt);
    });
}

export function getMediaNow() {
  const movies = listMedia({ kind: "movie" });
  return {
    book: listMedia({ kind: "book", status: "active" })[0] ?? null,
    series: listMedia({ kind: "series", status: "active" })[0] ?? null,
    movie: movies.find((item) => item.status === "done") ?? movies[0] ?? null,
  };
}

function saveMedia(item: MediaItem) {
  const { progressCurrent, progressTotal, seasonCurrent, rating, year } = item;
  if (!Number.isSafeInteger(progressCurrent) || progressCurrent < 0
    || [progressTotal, seasonCurrent].some((n) => n != null && (!Number.isSafeInteger(n) || n < 1))
    || (year != null && !Number.isSafeInteger(year))
    || (rating != null && (!Number.isFinite(rating) || rating < 0 || rating > 5))) {
    throw new Error("Revise os valores da mídia.");
  }
  const value = {
    ...item, title: required(item.title), updatedAt: now(),
    watchedAt: item.watchedAt == null ? null : new Date(item.watchedAt).toISOString(),
  };
  media.delete(item.id);
  media.set(item.id, value);
  return value;
}

export function createMedia(input: CreateMediaInput) {
  const externalId = input.externalId?.trim() || null;
  if (externalId && newest(media).some((item) => item.kind === input.kind && item.externalId === externalId)) {
    throw new Error("Este item já está na sua biblioteca.");
  }
  return saveMedia({
    id: crypto.randomUUID(), updatedAt: now(), source: "manual", status: "queue",
    creator: null, coverUrl: null, progressCurrent: 0, progressTotal: null,
    rating: null, year: null,
    watchedAt: null, rewatch: false, externalUrl: null, ...input, externalId,
    seasonCurrent: input.seasonCurrent ?? (input.kind === "series" ? 1 : null),
  });
}

export function updateMedia(id: string, input: UpdateMediaInput) {
  return saveMedia({ ...get(media, id), ...input });
}

export function advanceMediaProgress(id: string, input: AdvanceMediaInput) {
  const item = { ...get(media, id) };
  if (item.kind === "book" && "deltaPages" in input) {
    item.progressCurrent = Math.max(0, item.progressCurrent + input.deltaPages);
    if (item.progressTotal != null && item.progressCurrent >= item.progressTotal) {
      item.progressCurrent = item.progressTotal;
      item.status = "done";
    } else if (item.status === "done" && input.deltaPages < 0) item.status = "active";
  } else if (item.kind === "series" && !("deltaPages" in input)) {
    if ("nextSeason" in input) {
      item.seasonCurrent = (item.seasonCurrent ?? 1) + 1;
      item.progressCurrent = 1;
    } else item.progressCurrent = Math.max(0, item.progressCurrent + input.deltaEpisodes);
    if (item.status === "queue") item.status = "active";
  } else throw new Error("Escolha um avanço válido para esta mídia.");
  return saveMedia(item);
}

export function deleteMedia(id: string) {
  if (!media.delete(id)) throw new Error("Item não encontrado.");
  return null;
}

export const searchBooks = () => [];
export const searchSeries = () => [];
export function syncLetterboxd(): never {
  throw new Error("Abra o aplicativo para sincronizar com o Letterboxd.");
}

const games = new Map<string, GameItem>();

export function listGames({ status, source }: GameFilter = {}) {
  return newest(games)
    .filter((item) => (!status || item.status === status) && (!source || item.source === source))
    .sort((a, b) => statusOrder[a.status] - statusOrder[b.status]
      || b.playtimeRecentMinutes - a.playtimeRecentMinutes
      || (b.lastPlayedAt ?? "").localeCompare(a.lastPlayedAt ?? "")
      || b.playtimeMinutes - a.playtimeMinutes
      || b.updatedAt.localeCompare(a.updatedAt));
}

export function getGameNow() {
  return listGames()[0] ?? null;
}

function saveGame(item: GameItem) {
  if (!Number.isSafeInteger(item.playtimeMinutes) || item.playtimeMinutes < 0
    || (item.rating != null && (!Number.isFinite(item.rating) || item.rating < 0 || item.rating > 5))) {
    throw new Error("Revise os valores do jogo.");
  }
  const value: GameItem = {
    ...item,
    title: required(item.title),
    platform: item.platform?.trim() || null,
    coverUrl: item.coverUrl?.trim() || null,
    externalUrl: item.externalUrl?.trim() || null,
    lastPlayedAt: item.lastPlayedAt == null ? null : new Date(item.lastPlayedAt).toISOString(),
    updatedAt: now(),
  };
  games.delete(item.id);
  games.set(item.id, value);
  return value;
}

export function createGame(input: CreateGameInput) {
  return saveGame({
    id: crypto.randomUUID(),
    source: "manual",
    externalId: null,
    status: "queue",
    platform: null,
    coverUrl: null,
    externalUrl: null,
    playtimeMinutes: 0,
    playtimeRecentMinutes: 0,
    achievementsUnlocked: null,
    achievementsTotal: null,
    gamerscoreCurrent: null,
    gamerscoreTotal: null,
    rating: null,
    lastPlayedAt: null,
    updatedAt: now(),
    ...input,
  });
}

export function updateGame(id: string, input: UpdateGameInput) {
  return saveGame({ ...get(games, id), ...input });
}

export function deleteGame(id: string) {
  if (!games.delete(id)) throw new Error("Jogo não encontrado.");
  return null;
}

export const steamStatus = () => ({
  connected: false, steamId: null, personaName: null, avatarUrl: null, profileUrl: null, lastSyncedAt: null,
});

export const xboxStatus = () => ({
  connected: false, xuid: null, gamertag: null, gamerscore: null, avatarUrl: null, lastSyncedAt: null,
});

export const tursoStatus = (): TursoStatus => ({
  configured: false, connected: false, mode: "local", url: null, lastSyncedAt: null,
});

const collections = ["tasks", "calendarEvents", "mediaItems", "games", "spotifyTracks", "notes", "focusSessions"] as const;
type BackupData = Record<typeof collections[number], unknown[]> & { settings: Record<string, unknown> };

function counts(data: BackupData): BackupCounts {
  return {
    tasks: data.tasks.length, calendarEvents: data.calendarEvents.length,
    mediaItems: data.mediaItems.length, games: data.games.length, spotifyTracks: data.spotifyTracks.length,
    notes: data.notes.length, focusSessions: data.focusSessions.length, settings: Object.keys(data.settings).length,
  };
}

function portable(key: string, value: unknown): boolean {
  const name = key.trim().toLowerCase();
  if (!name || (name.startsWith("integrations.") && name !== "integrations.letterboxd.username")) return false;
  if (/token|secret|password|senha|apikey|tursokey|credential|authorization|privatekey|cursor|integrationsturso/
    .test(name.replace(/[^a-z0-9]/g, ""))) return false;
  return value === null || typeof value !== "object" || Object.entries(value).every(([k, v]) => portable(k, v));
}

function checkSize(json: string) {
  if (new TextEncoder().encode(json).length > 25 * 1024 * 1024) {
    throw new Error("O backup excede o limite de 25 MiB.");
  }
}

export function exportBackupJson(settings: ReadonlyMap<string, unknown>): BackupExportResult {
  const exportedAt = now();
  const data = {
    formatVersion: 1, schemaVersion: 3, appVersion: version, exportedAt,
    tasks: [...tasks.values()], calendarEvents: [...calendar.values()], mediaItems: [...media.values()],
    games: [...games.values()].map((item) => ({ ...item, statusManual: true })),
    spotifyTracks: [], focusSessions: [...sessions.values()],
    notes: [...notes.values()].map(({ tags, ...note }) => ({ ...note, tagsJson: JSON.stringify(tags) })),
    settings: {
      ...Object.fromEntries([...settings].filter(([key, value]) => portable(key, value))),
      "notifications.config": getNotificationSettings(),
    },
  };
  const json = JSON.stringify(data, null, 2);
  checkSize(json);
  const suggestedFilename = `myhub-backup-${localDateTime(exportedAt).slice(0, 10)}.json`;
  return { json, counts: counts(data), suggestedFilename, exportedAt };
}

// A prévia apenas confere o arquivo e resume seu conteúdo. A gravação transacional é do Rust.
export function importBackupJson(json: string, mode: BackupImportMode): BackupImportSummary {
  checkSize(json);
  const invalid = new Error("Confira se o arquivo é um backup JSON completo do MyHub.");
  try {
    const data = JSON.parse(json);
    if (data?.formatVersion !== 1 || data.schemaVersion !== 3 || typeof data.appVersion !== "string"
      || typeof data.exportedAt !== "string" || !Number.isFinite(Date.parse(data.exportedAt))
      || !data.settings || typeof data.settings !== "object" || Array.isArray(data.settings)
      || !Object.entries(data.settings).every(([key, value]) => portable(key, value))) throw invalid;
    for (const key of collections) {
      const rows: unknown = data[key];
      const id = key === "spotifyTracks" ? "playedAt" : "id";
      if (!Array.isArray(rows) || !rows.every((row) => typeof row?.[id] === "string" && row[id])) throw invalid;
    }
    for (const note of data.notes) {
      const tags = JSON.parse(note.tagsJson);
      if (!Array.isArray(tags) || !tags.every((tag) => typeof tag === "string")) throw invalid;
    }
    return { mode, counts: counts(data), importedAt: now() };
  } catch {
    throw invalid;
  }
}
