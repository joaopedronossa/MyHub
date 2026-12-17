import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import {
  getNotificationSettings, googleCalendarStatus, listCalendarEvents, listRecentTracks, spotifyNowPlaying, spotifyStatus,
  getMediaNow, listMedia, listNotes, listTasks, listTodayFocus,
  type MediaFilter, type NoteFilter, type TaskFilter,
} from "./tauri";

export const queryKeys = {
  tasks: ["tasks"],
  todayFocus: ["today-focus"],
  notes: ["notes"],
  sessions: ["focus-sessions"],
  search: ["search"],
  calendar: ["calendar"],
  googleStatus: ["google-status"],
  spotifyStatus: ["spotify-status"],
  spotifyRecent: ["spotify-recent"],
  spotifyNowPlaying: ["spotify-now-playing"],
  notificationSettings: ["notification-settings"],
  media: ["media"],
  mediaNow: ["media-now"],
  settings: ["settings"],
} as const;

const affected = {
  tasks: [queryKeys.tasks, queryKeys.todayFocus, queryKeys.search],
  notes: [queryKeys.notes, queryKeys.search],
  focus: [queryKeys.sessions],
  calendar: [queryKeys.calendar, queryKeys.googleStatus],
  spotify: [queryKeys.spotifyStatus, queryKeys.spotifyRecent, queryKeys.spotifyNowPlaying],
  media: [queryKeys.media, queryKeys.mediaNow, queryKeys.settings],
};
export type Entity = keyof typeof affected;

export async function invalidateData(client: QueryClient, ...entities: Entity[]) {
  const keys = new Set(entities.flatMap<readonly string[]>((entity) => affected[entity]));
  await Promise.all([...keys].map((queryKey) => client.invalidateQueries({ queryKey })));
}

export function useDataMutation<T, V>(mutationFn: (value: V) => Promise<T>, ...entities: Entity[]) {
  const client = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: (value: V) => mutationFn(value),
    onSuccess: () => invalidateData(client, ...entities),
  });
}

export function useTasks(filter: TaskFilter, enabled = true) {
  return useQuery({
    queryKey: [...queryKeys.tasks, filter], queryFn: () => listTasks(filter), enabled, networkMode: "always",
  });
}

export function useTodayFocus() {
  return useQuery({ queryKey: [...queryKeys.todayFocus, 5], queryFn: () => listTodayFocus(5), networkMode: "always" });
}

export function useMedia(filter?: MediaFilter) {
  return useQuery({
    queryKey: [...queryKeys.media, filter], queryFn: () => listMedia(filter), networkMode: "always",
  });
}

export function useMediaNow() {
  return useQuery({ queryKey: queryKeys.mediaNow, queryFn: getMediaNow, networkMode: "always" });
}

export function useNotes(filter: NoteFilter = {}) {
  return useQuery({
    queryKey: [...queryKeys.notes, filter], queryFn: () => listNotes(filter),
    gcTime: filter.search ? 0 : undefined, networkMode: "always",
  });
}

export function useCalendarEvents(startAt: string, endAt: string) {
  return useQuery({
    queryKey: [...queryKeys.calendar, startAt, endAt],
    queryFn: () => listCalendarEvents(startAt, endAt), networkMode: "always",
  });
}

export function useGoogleCalendarStatus() {
  return useQuery({ queryKey: queryKeys.googleStatus, queryFn: googleCalendarStatus, networkMode: "always" });
}

export function useSpotifyStatus() {
  return useQuery({ queryKey: queryKeys.spotifyStatus, queryFn: spotifyStatus, networkMode: "always" });
}

export function useSpotifyNowPlaying(enabled: boolean) {
  return useQuery({ queryKey: queryKeys.spotifyNowPlaying, queryFn: spotifyNowPlaying, enabled, retry: false });
}

export function useRecentTracks(limit?: number) {
  return useQuery({
    queryKey: [...queryKeys.spotifyRecent, limit], queryFn: () => listRecentTracks(limit), networkMode: "always",
  });
}

export function useNotificationSettings() {
  return useQuery({ queryKey: queryKeys.notificationSettings, queryFn: getNotificationSettings, networkMode: "always" });
}
