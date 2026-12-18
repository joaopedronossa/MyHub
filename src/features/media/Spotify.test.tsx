import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { focusManager, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import App from "@/App";
import * as ipc from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { SpotifyPill } from "./SpotifyPill";

const status: ipc.SpotifyStatus = {
  connected: true, clientId: "cliente", lastSyncedAt: null,
  redirectUri: "http://127.0.0.1:43821/oauth/spotify/callback",
};
const current: ipc.SpotifyNowPlaying = {
  trackId: "1", title: "Oceano", artist: "Djavan", album: "Djavan ao vivo",
  coverUrl: "https://i.scdn.co/image/capa", durationMs: 245000, progressMs: 63000,
  isPlaying: true, externalUrl: null,
};
const recent: ipc.SpotifyTrack = {
  trackId: "2", title: "Sina", artist: "Djavan", album: "Luz",
  coverUrl: null, durationMs: 242000, playedAt: "2026-05-02T14:15:00Z",
};
const label = "Oceano · Djavan";
const card = () => within(screen.getByRole("region", { name: "Mídia Agora" }));

function start(track: ipc.SpotifyNowPlaying | null, history: ipc.SpotifyTrack[] = [], connected = true) {
  vi.spyOn(ipc, "spotifyStatus").mockResolvedValue({ ...status, connected });
  vi.spyOn(ipc, "spotifyNowPlaying").mockResolvedValue(track);
  vi.spyOn(ipc, "listRecentTracks").mockResolvedValue(history);
  render(<App />);
  return userEvent.setup();
}

beforeEach(() => useUIStore.setState(useUIStore.getInitialState()));
afterEach(() => vi.restoreAllMocks());

it("oculta a pílula sem conexão e leva do card vazio aos Ajustes sem consultar a reprodução", async () => {
  const user = start(current, [], false);
  await user.click(card().getByRole("button", { name: "Música" }));
  expect(await card().findByText("Nenhuma música recente.")).toBeVisible();
  expect(screen.queryByTitle(label)).toBeNull();
  expect(ipc.spotifyNowPlaying).not.toHaveBeenCalled();
  await user.click(card().getByRole("button", { name: "Conectar Spotify" }));
  expect(screen.getByRole("heading", { name: "Ajustes" })).toBeVisible();
});

it("abre Música pela pílula, exibe a faixa e o histórico local e atualiza os recentes", async () => {
  const sync = vi.spyOn(ipc, "spotifySyncRecent").mockResolvedValue([recent]);
  const user = start(current, [recent]);
  const pill = await screen.findByRole("button", { name: label });
  expect(pill).toHaveAttribute("title", label);
  await user.click(pill);
  expect(screen.getByRole("heading", { name: "Mídia" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Música", pressed: true })).toBeVisible();
  const player = within(screen.getByRole("region", { name: "Spotify" }));
  for (const text of ["Tocando agora", "Oceano", "Djavan", "Djavan ao vivo", "01:03 / 04:05"]) {
    expect(player.getByText(text)).toBeVisible();
  }
  const history = within(screen.getByRole("region", { name: "Histórico recente" }));
  expect(await history.findByText("Sina")).toBeVisible();
  expect(ipc.listRecentTracks).toHaveBeenCalledWith(20);
  for (const text of ["Djavan", "Luz", "04:02"]) expect(history.getByText(text)).toBeVisible();
  expect(history.getByText(/02\/05\/2026/)).toHaveAttribute("datetime", recent.playedAt);
  await user.click(player.getByRole("button", { name: "Atualizar recentes" }));
  expect(await player.findByText("Histórico atualizado.")).toBeVisible();
  expect(sync).toHaveBeenCalledOnce();
});

it.each([[true, "Tocando agora"], [false, "Pausado"]] as const)(
  "prioriza a faixa atual no card com status %s e substitui capa indisponível", async (isPlaying, state) => {
    const user = start({ ...current, isPlaying }, [recent]);
    await user.click(card().getByRole("button", { name: "Música" }));
    expect(await card().findByText(state)).toBeVisible();
    expect(card().getByText("Oceano")).toBeVisible();
    expect(card().queryByText("Sina")).toBeNull();
    fireEvent.error(card().getByRole("presentation", { hidden: true }));
    expect(card().getByText("O")).toBeVisible();
  },
);

it("usa a última ouvida sem reprodução e mantém o histórico se a atualização falhar", async () => {
  vi.spyOn(ipc, "spotifySyncRecent").mockRejectedValue(new Error());
  const user = start(null, [recent]);
  await user.click(card().getByRole("button", { name: "Música" }));
  expect(await card().findByText("Última ouvida")).toBeVisible();
  expect(card().getByText("Sina")).toBeVisible();
  expect(card().getByText("S")).toBeVisible();
  expect(ipc.listRecentTracks).toHaveBeenCalledWith(1);
  expect(screen.queryByTitle(label)).toBeNull();
  await user.click(card().getByRole("button", { name: "Abrir mídia" }));
  expect(await screen.findByText("Nenhuma faixa tocando agora.")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Atualizar recentes" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Não foi possível atualizar");
  expect(screen.getByText("Sina")).toBeVisible();
});

it("consulta a reprodução a cada 20 segundos só em primeiro plano", async () => {
  vi.useFakeTimers();
  const client = new QueryClient();
  try {
    focusManager.setFocused(true);
    vi.spyOn(ipc, "spotifyStatus").mockResolvedValue(status);
    const playback = vi.spyOn(ipc, "spotifyNowPlaying").mockResolvedValue(current);
    const view = render(<QueryClientProvider client={client}><SpotifyPill /></QueryClientProvider>);
    const advance = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
    await advance(10);
    expect(playback).toHaveBeenCalledOnce();
    await advance(19_900);
    expect(playback).toHaveBeenCalledOnce();
    await advance(100);
    expect(playback).toHaveBeenCalledTimes(2);
    focusManager.setFocused(false);
    await advance(40_000);
    expect(playback).toHaveBeenCalledTimes(2);
    view.unmount();
  } finally {
    client.clear();
    focusManager.setFocused(undefined);
    vi.useRealTimers();
  }
});
