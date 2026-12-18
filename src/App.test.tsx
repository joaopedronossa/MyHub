import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "@/App";
import { getGameNow, gamesNowPlaying, getNotificationSettings, listGames, listRecentTracks, spotifyStatus, steamStatus, xboxStatus } from "@/lib/tauri";
import { getMediaNow, googleCalendarStatus, listCalendarEvents, listMedia, tursoStatus } from "@/lib/tauri";
import { healthCheck, listNotes, listSettings, listTasks, listTodayFocus, searchLocal, setSetting } from "@/lib/tauri";
import { useFocusStore } from "@/stores/focusStore";
import { useUIStore } from "@/stores/uiStore";

vi.mock("@/lib/tauri");

const health = {
  ok: true, mode: "local", dbPath: "C:\\MyHub\\myhub.db", appVersion: "0.1.0", schemaVersion: 7,
} as const;

beforeEach(() => {
  vi.resetAllMocks();
  useUIStore.setState(useUIStore.getInitialState());
  useFocusStore.setState(useFocusStore.getInitialState());
  vi.mocked(listTodayFocus).mockResolvedValue({ tasks: [], overdueCount: 0, todayTotal: 0 });
  vi.mocked(listTasks).mockResolvedValue([]);
  vi.mocked(listCalendarEvents).mockResolvedValue([]);
  vi.mocked(spotifyStatus).mockResolvedValue({
    connected: false, clientId: null, lastSyncedAt: null, redirectUri: "http://127.0.0.1:43821/oauth/spotify/callback",
  });
  vi.mocked(listRecentTracks).mockResolvedValue([]);
  vi.mocked(getNotificationSettings).mockResolvedValue({ enabled: true, taskReminders: true, eventLeadMin: 15 });
  vi.mocked(googleCalendarStatus).mockResolvedValue({
    connected: false, hasClientId: false, hasClientSecret: false, calendarId: "primary",
    lastSyncedAt: null, redirectUri: "http://127.0.0.1:43821/oauth/google/callback",
  });
  vi.mocked(listNotes).mockResolvedValue([]);
  vi.mocked(listMedia).mockResolvedValue([]);
  vi.mocked(getMediaNow).mockResolvedValue({ book: null, series: null, movie: null });
  vi.mocked(listGames).mockResolvedValue([]);
  vi.mocked(getGameNow).mockResolvedValue(null);
  vi.mocked(gamesNowPlaying).mockResolvedValue([]);
  vi.mocked(steamStatus).mockResolvedValue({
    connected: false, steamId: null, personaName: null, avatarUrl: null, profileUrl: null, lastSyncedAt: null,
  });
  vi.mocked(xboxStatus).mockResolvedValue({
    connected: false, xuid: null, gamertag: null, gamerscore: null, avatarUrl: null, lastSyncedAt: null,
  });
  vi.mocked(healthCheck).mockResolvedValue(health);
  vi.mocked(tursoStatus).mockResolvedValue({
    connected: false, configured: false, mode: "local", url: null, lastSyncedAt: null,
  });
  vi.mocked(listSettings).mockResolvedValue({ "focus.preset": "45/10" });
  vi.mocked(setSetting).mockResolvedValue(undefined);
  vi.mocked(searchLocal).mockResolvedValue([]);
});

function button(name: string) {
  return screen.getByRole("button", { name });
}

it("navega pelas cinco abas e mantém Ajustes fora da navegação principal", async () => {
  const user = userEvent.setup();
  render(<App />);
  const nav = within(screen.getByRole("navigation", { name: "Principal" }));
  const tabs = ["Início", "Tarefas", "Agenda", "Mídia", "Brain Dump"];
  expect(nav.getAllByRole("button").map((item) => item.textContent)).toEqual(tabs);
  expect(await screen.findByRole("status", { name: "Conectado localmente" })).toBeVisible();
  for (const name of [...tabs.slice(1), "Ajustes", "Início"]) {
    await user.click(button(name));
    expect(button(name)).toHaveAttribute("aria-current", "page");
    expect(document.querySelectorAll('[aria-current="page"]')).toHaveLength(1);
    const heading = name === "Início" ? "Olá, João Pedro" : name;
    expect(screen.getByRole("heading", { level: 1, name: heading })).toBeVisible();
    expect(screen.queryByText(/finanças|hábitos|humor|metas|tema claro/i)).not.toBeInTheDocument();
  }
});

it("limita o painel a cinco cards e mostra a semana atual e as quatro mídias", async () => {
  const user = userEvent.setup();
  render(<App />);
  const cards = ["Briefing do Dia", "Foco de Hoje", "Mini Agenda", "Mídia Agora", "Brain Dump rápido"];
  expect(screen.getAllByRole("region")).toHaveLength(5);
  for (const name of cards) expect(screen.getByRole("region", { name })).toBeVisible();
  const week = within(screen.getByRole("list", { name: "Semana atual" }));
  expect(week.getAllByRole("listitem")).toHaveLength(7);
  expect(week.getByRole("listitem", { current: "date" })).toHaveTextContent(String(new Date().getDate()));
  for (const [name, message] of [
    ["Série", "Nenhuma série em andamento."],
    ["Filme", "Nenhum filme registrado."],
    ["Jogo", "Nenhum jogo registrado."],
    ["Música", "Nenhuma música recente."],
    ["Livro", "Nenhum livro em leitura."],
  ]) {
    await user.click(button(name));
    expect(button(name)).toHaveAttribute("aria-pressed", "true");
    expect(await screen.findByText(message)).toBeVisible();
  }
});

it("encaminha as ações rápidas e abre o foco livre sem a navegação", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.click(button("Iniciar Foco"));
  expect(useFocusStore.getState()).toMatchObject({ isOpen: true, task: null });
  expect(screen.getByRole("heading", { name: "Sessão de foco livre" })).toBeVisible();
  expect(await screen.findByText("45:00")).toBeVisible();
  expect(screen.queryByRole("navigation")).toBeNull();
  await user.keyboard("{Control>}k{/Control}");
  expect(screen.queryByRole("dialog", { name: "Paleta de comandos" })).toBeNull();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  for (const [action, page] of [["Tarefa", "Tarefas"], ["Evento", "Agenda"], ["Nota", "Brain Dump"]]) {
    await user.click(button(action));
    expect(button(page)).toHaveAttribute("aria-current", "page");
    await user.click(button("Início"));
  }
});

it("atualiza a data e a semana na virada de sábado para domingo", () => {
  vi.useFakeTimers();
  try {
    vi.setSystemTime(new Date(2026, 0, 31, 23, 59));
    render(<App />);
    expect(screen.getByRole("heading", { name: "Olá, João Pedro" })).toBeVisible();
    expect(screen.getByRole("listitem", { current: "date" })).toHaveTextContent("31");
    act(() => vi.advanceTimersByTime(60_000));
    expect(screen.getByText("domingo, 1 de fevereiro de 2026")).toBeVisible();
    expect(screen.getAllByRole("listitem")[0]).toHaveAttribute("aria-current", "date");
  } finally {
    vi.useRealTimers();
  }
});

it("lê a integridade e a preferência no IPC e confirma a gravação do novo padrão", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.click(button("Ajustes"));
  expect(await screen.findByText("Conectado localmente")).toBeVisible();
  expect(screen.getByText(health.dbPath)).toBeVisible();
  expect(screen.getByText(health.appVersion)).toBeVisible();
  expect(screen.getByText("7")).toBeVisible();
  expect(await screen.findByRole("button", { name: "45/10", pressed: true })).toBeEnabled();
  await user.click(button("Livre"));
  expect(await screen.findByText("Preferência salva.")).toBeVisible();
  expect(setSetting).toHaveBeenCalledWith("focus.preset", "Livre");
  expect(button("Livre")).toHaveAttribute("aria-pressed", "true");
});

it("mantém o padrão anterior quando a gravação falha", async () => {
  const user = userEvent.setup();
  vi.mocked(setSetting).mockRejectedValueOnce(new Error());
  render(<App />);
  await user.click(button("Ajustes"));
  await screen.findByRole("button", { name: "45/10", pressed: true });
  await user.click(button("25/5"));
  expect(await screen.findByText(/Não foi possível salvar/)).toBeVisible();
  expect(button("45/10")).toHaveAttribute("aria-pressed", "true");
});

it("abre a busca com Ctrl+K, consulta tarefas e notas e fecha com Esc", async () => {
  const user = userEvent.setup();
  vi.mocked(searchLocal).mockResolvedValueOnce([
    { entityType: "task", entityId: "1", title: "Ler livro", body: "Abrir capítulo", subject: "História" },
    { entityType: "note", entityId: "1", title: null, body: "Ler o resumo", subject: null },
  ]);
  render(<App />);
  button("Início").focus();
  await user.keyboard("{Control>}k{/Control}");
  const dialog = within(screen.getByRole("dialog", { name: "Paleta de comandos" }));
  expect(dialog.getByRole("combobox")).toHaveFocus();
  await user.keyboard("ler");
  expect(await dialog.findByText("Ler livro")).toBeVisible();
  expect(searchLocal).toHaveBeenCalledWith("ler");
  expect(dialog.getByText("Ler o resumo")).toBeVisible();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(button("Início")).toHaveFocus();
  await user.click(button("Buscar"));
  expect(screen.getByRole("combobox")).toHaveValue("");
  await user.keyboard("xyz");
  expect(await screen.findByText("Nenhuma tarefa, nota ou ação encontrada.")).toBeVisible();
});
