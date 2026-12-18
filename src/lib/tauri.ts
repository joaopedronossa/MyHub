import { invoke, isTauri } from "@tauri-apps/api/core";
import { version } from "../../package.json";
import * as preview from "./preview";

export type DatabaseMode = "local" | "replica";

export interface HealthInfo {
  ok: boolean;
  appVersion: string;
  schemaVersion: number;
  dbPath: string;
  mode: DatabaseMode | "preview";
}

export interface SearchResult {
  entityType: "task" | "note";
  entityId: string;
  title: string | null;
  body: string | null;
  subject: string | null;
}

const previewSettings = new Map<string, unknown>();

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && isTauri();
}

export async function healthCheck(): Promise<HealthInfo> {
  if (isTauriRuntime()) return invoke<HealthInfo>("health_check");
  return { ok: false, mode: "preview", appVersion: version, dbPath: "", schemaVersion: 0 };
}

export type TursoStatus = {
  configured: boolean;
  connected: boolean;
  mode: DatabaseMode;
  url: string | null;
  lastSyncedAt: string | null;
};
export type TursoSyncSummary = { syncedAt: string; mode: DatabaseMode };

export async function tursoStatus(): Promise<TursoStatus> {
  return isTauriRuntime() ? invoke("turso_status", {}) : preview.tursoStatus();
}

export async function tursoConnect(url: string, authToken: string): Promise<TursoStatus> {
  if (isTauriRuntime()) return invoke("turso_connect", { url, authToken });
  return preview.desktopOnly();
}

export async function tursoSync(): Promise<TursoSyncSummary> {
  if (isTauriRuntime()) return invoke("turso_sync", {});
  return preview.desktopOnly();
}

export async function tursoDisconnect(): Promise<null> {
  return isTauriRuntime() ? invoke("turso_disconnect", {}) : null;
}

export type BackupImportMode = "merge" | "replace";
export type BackupCounts = {
  tasks: number;
  calendarEvents: number;
  mediaItems: number;
  games: number;
  spotifyTracks: number;
  notes: number;
  focusSessions: number;
  settings: number;
};
export type BackupExportResult = {
  json: string;
  suggestedFilename: string;
  counts: BackupCounts;
  exportedAt: string;
};
export type BackupImportSummary = { mode: BackupImportMode; counts: BackupCounts; importedAt: string };

export async function exportBackupJson(): Promise<BackupExportResult> {
  if (isTauriRuntime()) return invoke("export_backup_json", {});
  return preview.exportBackupJson(previewSettings);
}

export async function importBackupJson(json: string, mode: BackupImportMode): Promise<BackupImportSummary> {
  if (isTauriRuntime()) return invoke("import_backup_json", { json, mode });
  return preview.importBackupJson(json, mode);
}

export async function getSetting<T>(key: string): Promise<T | null> {
  if (isTauriRuntime()) return invoke<T | null>("get_setting", { key });
  return (previewSettings.get(key) as T | undefined) ?? null;
}

export async function setSetting(key: string, value: unknown): Promise<void> {
  if (isTauriRuntime()) return invoke<void>("set_setting", { key, value });
  previewSettings.set(key, value);
}

export async function listSettings(): Promise<Record<string, unknown>> {
  if (isTauriRuntime()) return invoke<Record<string, unknown>>("list_settings");
  return Object.fromEntries(previewSettings);
}

export async function searchLocal(query: string, limit?: number): Promise<SearchResult[]> {
  if (!isTauriRuntime()) return preview.searchLocal(query, limit);
  return invoke<SearchResult[]>("search_local", { query, limit });
}

export type TaskContext = "faculdade" | "trabalho" | "pessoal";
export type TaskKind = "tarefa" | "entrega" | "prova";
export type TaskPriority = "alta" | "media" | "baixa";
export type TaskStatus = "todo" | "doing" | "done";
export type TaskView = "today" | "upcoming" | "overdue" | "all" | "done";
export type SweepAction = "today" | "tomorrow" | "next_week" | "done" | "delete";

export interface CreateTaskInput {
  title: string;
  nextAction?: string | null;
  context?: TaskContext;
  subject?: string | null;
  kind?: TaskKind;
  priority?: TaskPriority;
  status?: TaskStatus;
  dueAt?: string | null;
  estimateMin?: number | null;
}
export type UpdateTaskInput = Partial<CreateTaskInput>;
export interface Task extends Required<CreateTaskInput> {
  id: string;
  focusMinutesSpent: number;
  createdAt: string;
  completedAt: string | null;
}
export interface TaskFilter { view?: TaskView; context?: TaskContext }
export interface TodayFocusSummary { tasks: Task[]; overdueCount: number; todayTotal: number }
export interface SweepTasksInput { taskIds: string[]; action: SweepAction }

export interface Note {
  id: string;
  content: string;
  tags: string[];
  pinned: boolean;
  archived: boolean;
  promotedTaskId: string | null;
  createdAt: string;
  updatedAt: string;
}
export interface CreateNoteInput { content: string; tags?: string[]; pinned?: boolean }
export interface UpdateNoteInput extends Partial<CreateNoteInput> { archived?: boolean }
export interface NoteFilter { includeArchived?: boolean; search?: string; limit?: number }
export type PromoteNoteInput = Partial<Omit<CreateTaskInput, "status" | "estimateMin">>;
export interface PromotedNoteResult { note: Note; task: Task }

export interface FocusSession {
  id: string;
  taskId: string | null;
  plannedMin: number | null;
  actualMin: number;
  startedAt: string;
  endedAt: string | null;
  completed: boolean;
}
export interface FinishedFocusResult { session: FocusSession; task: Task | null }

export interface LocalEvent {
  id: string;
  source: "local";
  title: string;
  startAt: string;
  endAt: string;
  allDay: boolean;
}
export type QuickCaptureInput =
  | { mode: "task"; text: string; nextAction?: string; dueAt?: string }
  | { mode: "note"; text: string }
  | { mode: "event"; text: string; startAt?: string; endAt?: string; allDay?: boolean };
export type QuickCaptureResult =
  | { mode: "task"; task: Task }
  | { mode: "note"; note: Note }
  | { mode: "event"; event: LocalEvent };

export async function listTasks(filter?: TaskFilter): Promise<Task[]> {
  if (isTauriRuntime()) return invoke("list_tasks", { filter });
  return preview.listTasks(filter);
}

export async function listTodayFocus(limit?: number): Promise<TodayFocusSummary> {
  if (isTauriRuntime()) return invoke("list_today_focus", { limit });
  return preview.listTodayFocus(limit);
}

export async function createTask(input: CreateTaskInput): Promise<Task> {
  if (isTauriRuntime()) return invoke("create_task", { input });
  return preview.createTask(input);
}

export async function updateTask(id: string, input: UpdateTaskInput): Promise<Task> {
  if (isTauriRuntime()) return invoke("update_task", { id, input });
  return preview.updateTask(id, input);
}

export async function deleteTask(id: string): Promise<null> {
  if (isTauriRuntime()) return invoke("delete_task", { id });
  return preview.deleteTask(id);
}

export async function sweepOverdueTasks(input: SweepTasksInput): Promise<Task[]> {
  if (isTauriRuntime()) return invoke("sweep_overdue_tasks", { input });
  return preview.sweepOverdueTasks(input);
}

export async function listNotes(filter: NoteFilter = {}): Promise<Note[]> {
  if (isTauriRuntime()) return invoke("list_notes", { ...filter });
  return preview.listNotes(filter);
}

export async function createNote(input: CreateNoteInput): Promise<Note> {
  if (isTauriRuntime()) return invoke("create_note", { input });
  return preview.createNote(input);
}

export async function updateNote(id: string, input: UpdateNoteInput): Promise<Note> {
  if (isTauriRuntime()) return invoke("update_note", { id, input });
  return preview.updateNote(id, input);
}

export async function deleteNote(id: string): Promise<null> {
  if (isTauriRuntime()) return invoke("delete_note", { id });
  return preview.deleteNote(id);
}

export async function promoteNoteToTask(noteId: string, input?: PromoteNoteInput): Promise<PromotedNoteResult> {
  if (isTauriRuntime()) return invoke("promote_note_to_task", { noteId, input });
  return preview.promoteNoteToTask(noteId, input);
}

export async function startFocusSession(taskId?: string, plannedMin?: number): Promise<FocusSession> {
  if (isTauriRuntime()) return invoke("start_focus_session", { taskId, plannedMin });
  return preview.startFocusSession(taskId, plannedMin);
}

export async function finishFocusSession(sessionId: string, actualMin: number, completed: boolean): Promise<FinishedFocusResult> {
  if (isTauriRuntime()) return invoke("finish_focus_session", { sessionId, actualMin, completed });
  return preview.finishFocusSession(sessionId, actualMin, completed);
}

export async function listFocusSessions(limit?: number): Promise<FocusSession[]> {
  if (isTauriRuntime()) return invoke("list_focus_sessions", { limit });
  return preview.listFocusSessions(limit);
}

export async function quickCaptureSubmit(input: QuickCaptureInput): Promise<QuickCaptureResult> {
  if (isTauriRuntime()) return invoke("quick_capture_submit", { input });
  return preview.quickCaptureSubmit(input);
}

export async function showQuickCapture(): Promise<null> {
  return isTauriRuntime() ? invoke("show_quick_capture", {}) : null;
}

export async function hideQuickCapture(): Promise<null> {
  return isTauriRuntime() ? invoke("hide_quick_capture", {}) : null;
}

export async function toggleQuickCapture(): Promise<null> {
  return isTauriRuntime() ? invoke("toggle_quick_capture", {}) : null;
}

export type MediaKind = "book" | "series" | "movie";
export type MediaStatus = "active" | "queue" | "paused" | "done";
export type MediaSource = "manual" | "letterboxd";
export type MediaFilter = { kind?: MediaKind; status?: MediaStatus };

export type CreateMediaInput = {
  kind: MediaKind;
  title: string;
  status?: MediaStatus;
  creator?: string | null;
  externalId?: string | null;
  coverUrl?: string | null;
  progressCurrent?: number;
  progressTotal?: number | null;
  seasonCurrent?: number | null;
  rating?: number | null;
  year?: number | null;
  watchedAt?: string | null;
  rewatch?: boolean;
  externalUrl?: string | null;
};
export type UpdateMediaInput = Partial<Omit<CreateMediaInput, "kind" | "externalId">>;
export type AdvanceMediaInput =
  | { deltaPages: number }
  | { deltaEpisodes: number }
  | { nextSeason: true };

export type MediaItem = Required<CreateMediaInput> & {
  id: string;
  source: MediaSource;
  updatedAt: string;
};
export type MediaNowSummary = {
  book: MediaItem | null;
  series: MediaItem | null;
  movie: MediaItem | null;
};

export type BookSearchHit = {
  externalId: string;
  title: string;
  author: string | null;
  year: number | null;
  pages: number | null;
  coverUrl: string | null;
  externalUrl: string;
};
export type SeriesSearchHit = {
  externalId: string;
  title: string;
  creator: string | null;
  year: number | null;
  coverUrl: string | null;
  externalUrl: string | null;
};
export type LetterboxdSyncSummary = {
  username: string;
  fetchedCount: number;
  insertedCount: number;
  updatedCount: number;
  syncedAt: string;
};

export async function listMedia(filter?: MediaFilter): Promise<MediaItem[]> {
  if (isTauriRuntime()) return invoke("list_media", { filter });
  return preview.listMedia(filter);
}

export async function getMediaNow(): Promise<MediaNowSummary> {
  if (isTauriRuntime()) return invoke("get_media_now", {});
  return preview.getMediaNow();
}

export async function createMedia(input: CreateMediaInput): Promise<MediaItem> {
  if (isTauriRuntime()) return invoke("create_media", { input });
  return preview.createMedia(input);
}

export async function updateMedia(id: string, input: UpdateMediaInput): Promise<MediaItem> {
  if (isTauriRuntime()) return invoke("update_media", { id, input });
  return preview.updateMedia(id, input);
}

export async function advanceMediaProgress(id: string, input: AdvanceMediaInput): Promise<MediaItem> {
  if (isTauriRuntime()) return invoke("advance_media_progress", { id, input });
  return preview.advanceMediaProgress(id, input);
}

export async function deleteMedia(id: string): Promise<null> {
  if (isTauriRuntime()) return invoke("delete_media", { id });
  return preview.deleteMedia(id);
}

export async function searchBooks(query: string, limit?: number): Promise<BookSearchHit[]> {
  if (isTauriRuntime()) return invoke("search_books", { query, limit });
  return preview.searchBooks();
}

export async function searchSeries(query: string, limit?: number): Promise<SeriesSearchHit[]> {
  if (isTauriRuntime()) return invoke("search_series", { query, limit });
  return preview.searchSeries();
}

export async function syncLetterboxd(username?: string): Promise<LetterboxdSyncSummary> {
  if (isTauriRuntime()) return invoke("sync_letterboxd", { username });
  return preview.syncLetterboxd();
}

export type CreateCalendarEventInput = {
  title: string;
  startAt: string;
  endAt: string;
  description?: string | null;
  allDay?: boolean;
  color?: string | null;
  syncToGoogle?: boolean;
};
export type UpdateCalendarEventInput = Partial<Omit<CreateCalendarEventInput, "syncToGoogle">>;
export type CalendarEvent = Required<Omit<CreateCalendarEventInput, "syncToGoogle">> & {
  id: string;
  externalId: string | null;
  source: "local" | "google";
  calendarId: string | null;
  syncedAt: string | null;
};
export type GoogleCalendarStatus = {
  connected: boolean;
  hasClientId: boolean;
  hasClientSecret: boolean;
  calendarId: string;
  lastSyncedAt: string | null;
  redirectUri: string;
};
export type CalendarSyncSummary = {
  upsertedCount: number;
  deletedCount: number;
  syncedAt: string;
  fullSync: boolean;
};

export async function listCalendarEvents(startAt: string, endAt: string): Promise<CalendarEvent[]> {
  if (isTauriRuntime()) return invoke("list_calendar_events", { startAt, endAt });
  return preview.listCalendarEvents(startAt, endAt);
}

export async function createCalendarEvent(input: CreateCalendarEventInput): Promise<CalendarEvent> {
  if (isTauriRuntime()) return invoke("create_calendar_event", { input });
  return preview.createCalendarEvent(input);
}

export async function updateCalendarEvent(id: string, input: UpdateCalendarEventInput): Promise<CalendarEvent> {
  if (isTauriRuntime()) return invoke("update_calendar_event", { id, input });
  return preview.updateCalendarEvent(id, input);
}

export async function deleteCalendarEvent(id: string): Promise<null> {
  if (isTauriRuntime()) return invoke("delete_calendar_event", { id });
  return preview.deleteCalendarEvent(id);
}

export async function googleCalendarStatus(): Promise<GoogleCalendarStatus> {
  if (isTauriRuntime()) return invoke("google_calendar_status", {});
  return preview.googleCalendarStatus();
}

export async function googleCalendarConnect(clientId: string, clientSecret?: string, calendarId?: string): Promise<GoogleCalendarStatus> {
  if (isTauriRuntime()) return invoke("google_calendar_connect", { clientId, clientSecret, calendarId });
  return preview.desktopOnly();
}

export async function googleCalendarSync(): Promise<CalendarSyncSummary> {
  if (isTauriRuntime()) return invoke("google_calendar_sync", {});
  return preview.desktopOnly();
}

export async function googleCalendarDisconnect(): Promise<null> {
  return isTauriRuntime() ? invoke("google_calendar_disconnect", {}) : null;
}

export type SpotifyStatus = {
  connected: boolean;
  clientId: string | null;
  lastSyncedAt: string | null;
  redirectUri: string;
};
export type SpotifyTrack = {
  playedAt: string;
  trackId: string;
  title: string;
  artist: string;
  album: string | null;
  coverUrl: string | null;
  durationMs: number | null;
};
export type SpotifyNowPlaying = Omit<SpotifyTrack, "playedAt"> & {
  progressMs: number | null;
  isPlaying: boolean;
  externalUrl: string | null;
};

export async function spotifyStatus(): Promise<SpotifyStatus> {
  if (isTauriRuntime()) return invoke("spotify_status", {});
  return preview.spotifyStatus();
}

export async function spotifyConnect(clientId: string): Promise<SpotifyStatus> {
  if (isTauriRuntime()) return invoke("spotify_connect", { clientId });
  return preview.desktopOnly();
}

export async function spotifyDisconnect(): Promise<null> {
  return isTauriRuntime() ? invoke("spotify_disconnect", {}) : null;
}

export async function spotifyNowPlaying(): Promise<SpotifyNowPlaying | null> {
  return isTauriRuntime() ? invoke("spotify_now_playing", {}) : null;
}

export async function spotifySyncRecent(): Promise<SpotifyTrack[]> {
  if (isTauriRuntime()) return invoke("spotify_sync_recent", {});
  return preview.desktopOnly();
}

export async function listRecentTracks(limit?: number): Promise<SpotifyTrack[]> {
  return isTauriRuntime() ? invoke("list_recent_tracks", { limit }) : [];
}

export type NotificationConfig = { enabled: boolean; taskReminders: boolean; eventLeadMin: number };

export async function getNotificationSettings(): Promise<NotificationConfig> {
  if (isTauriRuntime()) return invoke("get_notification_settings", {});
  return preview.getNotificationSettings();
}

export async function updateNotificationSettings(config: NotificationConfig): Promise<NotificationConfig> {
  if (isTauriRuntime()) return invoke("update_notification_settings", { config });
  return preview.updateNotificationSettings(config);
}

export async function sendTestNotification(): Promise<null> {
  if (isTauriRuntime()) return invoke("send_test_notification", {});
  return preview.desktopOnly();
}

export type GameSource = "manual" | "steam" | "xbox";
export type GameFilter = { status?: MediaStatus; source?: GameSource };

export type GameItem = {
  id: string;
  source: GameSource;
  externalId: string | null;
  title: string;
  platform: string | null;
  status: MediaStatus;
  coverUrl: string | null;
  externalUrl: string | null;
  playtimeMinutes: number;
  playtimeRecentMinutes: number;
  achievementsUnlocked: number | null;
  achievementsTotal: number | null;
  gamerscoreCurrent: number | null;
  gamerscoreTotal: number | null;
  rating: number | null;
  lastPlayedAt: string | null;
  updatedAt: string;
};

export type CreateGameInput = {
  title: string;
  platform?: string | null;
  status?: MediaStatus;
  coverUrl?: string | null;
  externalUrl?: string | null;
  playtimeMinutes?: number;
  rating?: number | null;
  lastPlayedAt?: string | null;
};
export type UpdateGameInput = Partial<CreateGameInput>;

export type GameSyncSummary = {
  source: GameSource;
  fetchedCount: number;
  insertedCount: number;
  updatedCount: number;
  syncedAt: string;
};

export type GameNowPlaying = {
  source: GameSource;
  externalId: string | null;
  title: string;
  platform: string | null;
  detail: string | null;
  coverUrl: string | null;
};

export type SteamStatus = {
  connected: boolean;
  steamId: string | null;
  personaName: string | null;
  avatarUrl: string | null;
  profileUrl: string | null;
  lastSyncedAt: string | null;
};

export type XboxStatus = {
  connected: boolean;
  xuid: string | null;
  gamertag: string | null;
  gamerscore: number | null;
  avatarUrl: string | null;
  lastSyncedAt: string | null;
};

export async function listGames(filter?: GameFilter): Promise<GameItem[]> {
  if (isTauriRuntime()) return invoke("list_games", { filter });
  return preview.listGames(filter);
}

export async function getGameNow(): Promise<GameItem | null> {
  if (isTauriRuntime()) return invoke("get_game_now", {});
  return preview.getGameNow();
}

export async function createGame(input: CreateGameInput): Promise<GameItem> {
  if (isTauriRuntime()) return invoke("create_game", { input });
  return preview.createGame(input);
}

export async function updateGame(id: string, input: UpdateGameInput): Promise<GameItem> {
  if (isTauriRuntime()) return invoke("update_game", { id, input });
  return preview.updateGame(id, input);
}

export async function deleteGame(id: string): Promise<null> {
  if (isTauriRuntime()) return invoke("delete_game", { id });
  return preview.deleteGame(id);
}

export async function gamesNowPlaying(): Promise<GameNowPlaying[]> {
  return isTauriRuntime() ? invoke("games_now_playing", {}) : [];
}

export async function steamStatus(): Promise<SteamStatus> {
  if (isTauriRuntime()) return invoke("steam_status", {});
  return preview.steamStatus();
}

export async function steamConnect(apiKey: string, steamIdOrVanity: string): Promise<SteamStatus> {
  if (isTauriRuntime()) return invoke("steam_connect", { apiKey, steamIdOrVanity });
  return preview.desktopOnly();
}

export async function steamSync(): Promise<GameSyncSummary> {
  if (isTauriRuntime()) return invoke("steam_sync", {});
  return preview.desktopOnly();
}

export async function steamDisconnect(): Promise<null> {
  return isTauriRuntime() ? invoke("steam_disconnect", {}) : null;
}

export async function xboxStatus(): Promise<XboxStatus> {
  if (isTauriRuntime()) return invoke("xbox_status", {});
  return preview.xboxStatus();
}

export async function xboxConnect(apiKey: string): Promise<XboxStatus> {
  if (isTauriRuntime()) return invoke("xbox_connect", { apiKey });
  return preview.desktopOnly();
}

export async function xboxSync(): Promise<GameSyncSummary> {
  if (isTauriRuntime()) return invoke("xbox_sync", {});
  return preview.desktopOnly();
}

export async function xboxDisconnect(): Promise<null> {
  return isTauriRuntime() ? invoke("xbox_disconnect", {}) : null;
}
