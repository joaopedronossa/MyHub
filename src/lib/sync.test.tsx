import { renderHook, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import type { ReactNode } from "react";
import { useRealtimeSync } from "./sync";
import { queryKeys, type Entity } from "./queryKeys";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

function mount() {
  const client = new QueryClient();
  const { unmount } = renderHook(useRealtimeSync, {
    wrapper: ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  });
  return { client, unmount };
}

it("não registra eventos nativos na prévia", () => {
  mount();
  expect(listen).not.toHaveBeenCalled();
});

it("invalida só as famílias afetadas e libera a assinatura até ao desmontar antes da resposta", async () => {
  vi.stubGlobal("isTauri", true);
  const unlisten = vi.fn();
  vi.mocked(listen).mockResolvedValue(unlisten);
  const { client, unmount } = mount();
  const [name, handler] = vi.mocked(listen).mock.calls[0];
  expect(name).toBe("myhub://data-changed");
  const notify = handler as EventCallback<{ entity: Entity }>;
  const keys = [
    ...Object.values(queryKeys),
    ...Object.values(queryKeys).map((prefix) => [...prefix, { id: 1 }] as const),
    [...queryKeys.calendar, "2026-07-12T03:00:00Z", "2026-07-19T03:00:00Z"],
    [...queryKeys.calendar, "2026-06-28T03:00:00Z", "2026-08-02T03:00:00Z"],
    [...queryKeys.spotifyRecent, 5],
    [...queryKeys.spotifyRecent, 20],
  ] as const;
  function expectInvalidated(entity: Entity, expected: string[]) {
    keys.forEach((key) => client.setQueryData(key, []));
    notify({ event: name, id: 1, payload: { entity } });
    for (const key of keys) {
      expect(client.getQueryState(key)?.isInvalidated, `${entity} → ${key.join(" ")}`).toBe(expected.includes(key[0]));
    }
  }
  expectInvalidated("tasks", ["tasks", "today-focus", "search"]);
  expectInvalidated("notes", ["notes", "search"]);
  expectInvalidated("focus", ["focus-sessions"]);
  expectInvalidated("calendar", ["calendar", "google-status"]);
  expectInvalidated("spotify", ["spotify-status", "spotify-recent", "spotify-now-playing"]);
  expectInvalidated("media", ["media", "media-now", "settings"]);
  expectInvalidated("games", ["games", "game-now", "games-now-playing", "steam-status", "xbox-status"]);
  unmount();
  await waitFor(() => expect(unlisten).toHaveBeenCalledTimes(1));
});
