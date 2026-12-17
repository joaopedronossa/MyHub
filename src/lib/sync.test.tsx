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
  const keys = Object.values(queryKeys).map((prefix) => [...prefix, { id: 1 }]);
  function invalidated(entity: Entity) {
    keys.forEach((key) => client.setQueryData(key, []));
    notify({ event: name, id: 1, payload: { entity } });
    return keys.filter((key) => client.getQueryState(key)?.isInvalidated).map(([key]) => key);
  }
  expect(invalidated("tasks")).toEqual(["tasks", "today-focus", "search"]);
  expect(invalidated("notes")).toEqual(["notes", "search"]);
  expect(invalidated("focus")).toEqual(["focus-sessions"]);
  expect(invalidated("calendar")).toEqual(["calendar", "google-status"]);
  expect(invalidated("spotify")).toEqual(["spotify-status", "spotify-recent", "spotify-now-playing"]);
  expect(invalidated("media")).toEqual(["media", "media-now", "settings"]);
  unmount();
  await waitFor(() => expect(unlisten).toHaveBeenCalledTimes(1));
});
