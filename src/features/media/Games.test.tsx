import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "@/App";
import * as ipc from "@/lib/tauri";
import { useUIStore, type Page } from "@/stores/uiStore";

function start(page: Page = "midia", media: "game" | "book" = "game") {
  useUIStore.setState({ ...useUIStore.getInitialState(), page, media });
  render(<App />);
  return userEvent.setup();
}

afterEach(async () => {
  vi.restoreAllMocks();
  for (const game of await ipc.listGames()) await ipc.deleteGame(game.id);
});

const syncedAt = "2026-12-17T15:00:00Z";
const steamGame: ipc.GameItem = {
  id: "g-steam",
  source: "steam",
  externalId: "1245620",
  title: "Elden Ring",
  platform: "Steam",
  status: "active",
  coverUrl: "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1245620/library_600x900.jpg",
  externalUrl: "https://store.steampowered.com/app/1245620",
  playtimeMinutes: 3240,
  playtimeRecentMinutes: 180,
  achievementsUnlocked: 25,
  achievementsTotal: 42,
  gamerscoreCurrent: null,
  gamerscoreTotal: null,
  rating: 5,
  lastPlayedAt: "2026-12-16T21:00:00Z",
  updatedAt: syncedAt,
};
const xboxGame: ipc.GameItem = {
  id: "g-xbox",
  source: "xbox",
  externalId: "1452924331",
  title: "Halo Infinite",
  platform: "Xbox Series X|S",
  status: "paused",
  coverUrl: null,
  externalUrl: null,
  playtimeMinutes: 0,
  playtimeRecentMinutes: 0,
  achievementsUnlocked: 30,
  achievementsTotal: 120,
  gamerscoreCurrent: 450,
  gamerscoreTotal: 1600,
  rating: null,
  lastPlayedAt: "2026-11-20T18:00:00Z",
  updatedAt: syncedAt,
};

it("exibe jogos sincronizados da Steam e do Xbox com tempo, conquistas, Gamerscore e filtros", async () => {
  vi.spyOn(ipc, "steamStatus").mockResolvedValue({
    connected: true, steamId: "76561198012345678", personaName: "João",
    avatarUrl: null, profileUrl: null, lastSyncedAt: syncedAt,
  });
  vi.spyOn(ipc, "xboxStatus").mockResolvedValue({
    connected: true, xuid: "2533274792093122", gamertag: "JoaoXbox",
    gamerscore: 14850, avatarUrl: null, lastSyncedAt: syncedAt,
  });
  vi.spyOn(ipc, "gamesNowPlaying").mockResolvedValue([{
    source: "steam", externalId: "1245620", title: "Elden Ring", platform: "Steam", detail: null, coverUrl: null,
  }]);
  vi.spyOn(ipc, "listGames").mockResolvedValue([steamGame, xboxGame]);
  const syncSteam = vi.spyOn(ipc, "steamSync").mockResolvedValue({
    source: "steam", fetchedCount: 12, insertedCount: 2, updatedCount: 10, syncedAt,
  });
  const syncXbox = vi.spyOn(ipc, "xboxSync").mockRejectedValueOnce(new Error("offline"));

  const user = start("midia", "game");
  expect(await screen.findByText(/Jogando agora · Steam/)).toBeVisible();
  expect(screen.getByText(/14\.850 G/)).toBeVisible();

  const steamCard = within(screen.getByRole("article", { name: "Elden Ring" }));
  expect(steamCard.getByText("54 h")).toBeVisible();
  expect(steamCard.getByText("+3 h (2 sem)")).toBeVisible();
  expect(steamCard.getByText("25 / 42 conquistas · 60%")).toBeVisible();

  const xboxCard = within(screen.getByRole("article", { name: "Halo Infinite" }));
  expect(xboxCard.getByText("450 / 1.600 G")).toBeVisible();
  expect(xboxCard.getByText("30 / 120 conquistas · 25%")).toBeVisible();

  const statusFilters = within(screen.getByRole("group", { name: "Filtrar jogos por status" }));
  expect(statusFilters.getByRole("button", { name: "Todos" })).toBeVisible();
  expect(statusFilters.getByRole("button", { name: "Jogando" })).toBeVisible();
  expect(statusFilters.getByRole("button", { name: "Quero jogar" })).toBeVisible();
  expect(statusFilters.getByRole("button", { name: "Pausados" })).toBeVisible();
  expect(statusFilters.queryByRole("button", { name: "Zerados" })).toBeNull();

  await user.click(screen.getByRole("button", { name: "Xbox" }));
  expect(screen.queryByRole("article", { name: "Elden Ring" })).toBeNull();
  expect(screen.getByRole("article", { name: "Halo Infinite" })).toBeVisible();

  await user.click(screen.getByRole("button", { name: "Todas" }));
  const accounts = within(screen.getByRole("region", { name: "Contas de jogos" }));
  await user.click(accounts.getByRole("button", { name: "Sincronizar Steam" }));
  expect(syncSteam).toHaveBeenCalledOnce();
  expect(await accounts.findByRole("status")).toHaveTextContent("Steam: 12 jogos sincronizados (2 novos).");

  await user.click(accounts.getByRole("button", { name: "Sincronizar Xbox" }));
  expect(syncXbox).toHaveBeenCalledOnce();
  expect(await accounts.findByRole("alert")).toHaveTextContent("Seus jogos locais foram preservados.");
});

it("cria, edita e exclui jogos manualmente com confirmação em dois passos", async () => {
  const user = start("midia", "game");
  await user.click(await screen.findByRole("button", { name: "Adicionar manualmente" }));
  await user.type(screen.getByLabelText("Título"), "Hollow Knight");
  await user.type(screen.getByLabelText("Plataforma"), "PC");
  await user.type(screen.getByLabelText("Tempo jogado (horas)"), "15.5");
  await user.type(screen.getByLabelText("Nota (0 a 5)"), "5");
  await user.click(screen.getByRole("button", { name: "Salvar" }));

  const card = within(await screen.findByRole("article", { name: "Hollow Knight" }));
  expect(card.getByText("15,5 h")).toBeVisible();
  expect(card.getByText("5 / 5")).toBeVisible();

  await user.click(card.getByRole("button", { name: "Editar" }));
  await user.selectOptions(screen.getByLabelText("Status"), "done");
  await user.click(screen.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(within(screen.getByRole("article", { name: "Hollow Knight" })).getByText("Zerado")).toBeVisible();

  await user.click(within(screen.getByRole("article", { name: "Hollow Knight" })).getByRole("button", { name: "Editar" }));
  await user.click(screen.getByRole("button", { name: "Excluir" }));
  expect(screen.getByRole("article", { name: "Hollow Knight" })).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Confirmar exclusão" }));
  expect(await screen.findByText("Nenhum jogo registrado.")).toBeVisible();
});

it("exibe o jogo em andamento no card Mídia Agora do painel e destaca quando está jogando agora", async () => {
  vi.spyOn(ipc, "xboxStatus").mockResolvedValue({
    connected: true, xuid: "2533274792093122", gamertag: "JoaoXbox",
    gamerscore: 14850, avatarUrl: null, lastSyncedAt: syncedAt,
  });
  vi.spyOn(ipc, "gamesNowPlaying").mockResolvedValue([{
    source: "xbox", externalId: "1452924331", title: "Halo Infinite",
    platform: "Xbox Series X|S", detail: "Campanha · Zeta Halo", coverUrl: null,
  }]);
  const user = start("inicio", "book");
  const card = within(screen.getByRole("region", { name: "Mídia Agora" }));
  await user.click(card.getByRole("button", { name: "Jogo" }));
  expect(await card.findByText("Jogando agora · Xbox")).toBeVisible();
  expect(card.getByText("Halo Infinite")).toBeVisible();
  expect(card.getByText("Campanha · Zeta Halo")).toBeVisible();
});

it("conecta Steam e Xbox nos Ajustes limpando as chaves imediatamente e exige confirmação ao desconectar", async () => {
  const initialSteam = await ipc.steamStatus();
  const initialXbox = await ipc.xboxStatus();
  const steamStatusMock = vi.spyOn(ipc, "steamStatus").mockResolvedValue(initialSteam);
  const xboxStatusMock = vi.spyOn(ipc, "xboxStatus").mockResolvedValue(initialXbox);
  const connectSteam = vi.spyOn(ipc, "steamConnect").mockImplementation(async () => {
    const connected = {
      connected: true, steamId: "76561198012345678", personaName: "João",
      avatarUrl: null, profileUrl: null, lastSyncedAt: syncedAt,
    };
    steamStatusMock.mockResolvedValue(connected);
    return connected;
  });
  const disconnectSteam = vi.spyOn(ipc, "steamDisconnect").mockImplementation(async () => {
    steamStatusMock.mockResolvedValue(initialSteam);
    return null;
  });
  const connectXbox = vi.spyOn(ipc, "xboxConnect").mockImplementation(async () => {
    const connected = {
      connected: true, xuid: "2533274792093122", gamertag: "JoaoXbox",
      gamerscore: 14850, avatarUrl: null, lastSyncedAt: syncedAt,
    };
    xboxStatusMock.mockResolvedValue(connected);
    return connected;
  });

  const user = start("ajustes");
  const steamPanel = within(screen.getByRole("region", { name: "Steam" }));
  const steamKey = await steamPanel.findByLabelText("Steam Web API Key");
  expect(steamKey).toHaveAttribute("type", "password");
  await user.type(steamPanel.getByLabelText("SteamID64, URL ou nome do perfil"), "joao_dev");
  await user.type(steamKey, "chave-steam-secreta");
  await user.click(steamPanel.getByRole("button", { name: "Conectar Steam" }));
  expect(connectSteam).toHaveBeenCalledWith("chave-steam-secreta", "joao_dev");
  expect(steamKey).toHaveValue("");
  expect(await steamPanel.findByText("Conectado")).toBeVisible();
  expect(steamPanel.getByText("João")).toBeVisible();
  await user.click(steamPanel.getByRole("button", { name: "Desconectar" }));
  expect(disconnectSteam).not.toHaveBeenCalled();
  await user.click(steamPanel.getByRole("button", { name: "Confirmar desconexão" }));
  expect(disconnectSteam).toHaveBeenCalledOnce();
  expect(await steamPanel.findByText("Não conectado")).toBeVisible();

  const xboxPanel = within(screen.getByRole("region", { name: "Xbox" }));
  const xboxKey = await xboxPanel.findByLabelText("Chave da API OpenXBL");
  expect(xboxKey).toHaveAttribute("type", "password");
  await user.type(xboxKey, "chave-openxbl-secreta");
  await user.click(xboxPanel.getByRole("button", { name: "Conectar Xbox" }));
  expect(connectXbox).toHaveBeenCalledWith("chave-openxbl-secreta");
  expect(xboxKey).toHaveValue("");
  expect(await xboxPanel.findByText("Conectado")).toBeVisible();
  expect(xboxPanel.getByText("JoaoXbox")).toBeVisible();
});

it("atualiza o hub automaticamente para música quando ouve Spotify e prioriza jogo em caso de conflito", async () => {
  vi.spyOn(ipc, "spotifyStatus").mockResolvedValue({
    connected: true, clientId: "cliente", lastSyncedAt: null,
    redirectUri: "http://127.0.0.1:43821/oauth/spotify/callback",
  });
  vi.spyOn(ipc, "spotifyNowPlaying").mockResolvedValue({
    trackId: "1", title: "Oceano", artist: "Djavan", album: "Djavan ao vivo",
    coverUrl: null, durationMs: 245000, progressMs: 63000, isPlaying: true, externalUrl: null,
  });
  vi.spyOn(ipc, "steamStatus").mockResolvedValue({
    connected: true, steamId: "76561198012345678", personaName: "João",
    avatarUrl: null, profileUrl: null, lastSyncedAt: syncedAt,
  });
  vi.spyOn(ipc, "gamesNowPlaying").mockResolvedValue([{
    source: "steam", externalId: "1245620", title: "Elden Ring", platform: "Steam",
    detail: null, coverUrl: "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/1245620/library_600x900.jpg",
  }]);

  start("inicio", "book");
  const card = within(screen.getByRole("region", { name: "Mídia Agora" }));

  // Conflito (jogo + música ao mesmo tempo): jogo tem prioridade na pílula e no card.
  expect(await screen.findByRole("button", { name: "Elden Ring · Steam" })).toBeVisible();
  expect(screen.queryByRole("button", { name: "Oceano · Djavan" })).toBeNull();
  expect(await card.findByText("Jogando agora · Steam")).toBeVisible();
  expect(card.getByRole("button", { name: "Jogo" })).toHaveAttribute("aria-pressed", "true");

  // Capa Steam faz fallback de library_600x900.jpg para header.jpg antes da inicial.
  const img = card.getByRole("presentation", { hidden: true });
  expect(img).toHaveAttribute("src", expect.stringContaining("/library_600x900.jpg"));
  fireEvent.error(img);
  expect(card.getByRole("presentation", { hidden: true })).toHaveAttribute("src", expect.stringContaining("/header.jpg"));
});

it("atualiza o hub automaticamente para música quando está ouvindo Spotify sem jogar", async () => {
  vi.spyOn(ipc, "spotifyStatus").mockResolvedValue({
    connected: true, clientId: "cliente", lastSyncedAt: null,
    redirectUri: "http://127.0.0.1:43821/oauth/spotify/callback",
  });
  vi.spyOn(ipc, "spotifyNowPlaying").mockResolvedValue({
    trackId: "1", title: "Oceano", artist: "Djavan", album: "Djavan ao vivo",
    coverUrl: null, durationMs: 245000, progressMs: 63000, isPlaying: true, externalUrl: null,
  });

  start("inicio", "book");
  const card = within(screen.getByRole("region", { name: "Mídia Agora" }));
  expect(await screen.findByRole("button", { name: "Oceano · Djavan" })).toBeVisible();
  expect(await card.findByText("Tocando agora")).toBeVisible();
  expect(card.getByText("Oceano")).toBeVisible();
  expect(card.getByRole("button", { name: "Música" })).toHaveAttribute("aria-pressed", "true");
});
