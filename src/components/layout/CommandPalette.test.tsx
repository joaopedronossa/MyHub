import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "@/App";
import { endOfDay } from "@/lib/dates";
import * as ipc from "@/lib/tauri";
import { useFocusStore } from "@/stores/focusStore";
import { useUIStore } from "@/stores/uiStore";

beforeEach(() => {
  useUIStore.setState(useUIStore.getInitialState());
  useFocusStore.setState(useFocusStore.getInitialState());
});

afterEach(() => vi.restoreAllMocks());

const shortcut = "{Control>}k{/Control}";
const palette = () => screen.getByRole("dialog", { name: "Paleta de comandos" });

it("abre com Ctrl+K, percorre opções nos dois sentidos, indica a seleção e executa com Enter", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.keyboard(shortcut);
  const input = within(palette()).getByRole("combobox");
  expect(input).toHaveFocus();
  function current(title: string) {
    const option = screen.getByRole("option", { selected: true });
    expect(option).toHaveTextContent(title);
    expect(input).toHaveAttribute("aria-activedescendant", option.id);
  }
  current("Ir para Início");
  await user.keyboard("{ArrowDown}{ArrowDown}");
  current("Ir para Agenda");
  await user.keyboard("{ArrowUp}");
  current("Ir para Tarefas");
  await user.keyboard("{Enter}");
  expect(useUIStore.getState()).toMatchObject({ page: "tarefas", searchOpen: false });
});

it("restaura o foco com Escape e aceita o botão de fechar e o fundo do diálogo", async () => {
  const user = userEvent.setup();
  render(<App />);
  const previous = screen.getByRole("button", { name: "Início" });
  previous.focus();
  await user.keyboard(shortcut + "texto{Escape}");
  expect(previous).toHaveFocus();
  const trigger = screen.getByRole("button", { name: "Buscar" });
  await user.click(trigger);
  expect(within(palette()).getByRole("combobox")).toHaveValue("");
  await user.click(screen.getByRole("button", { name: "Fechar busca" }));
  expect(trigger).toHaveFocus();
  await user.keyboard(shortcut);
  await user.click(palette());
  expect(trigger).toHaveFocus();
});

it("ignora acentos e caixa, abre seções de Mídia e aceita sinônimos", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.keyboard(shortcut + "MIDIA");
  expect(within(palette()).getByText("Ir para Mídia")).toBeVisible();
  await user.keyboard(" jogos{Enter}");
  expect(useUIStore.getState()).toMatchObject({ page: "midia", media: "game" });
  await user.keyboard(shortcut + "musica{Enter}");
  expect(useUIStore.getState()).toMatchObject({ page: "midia", media: "music" });
  await user.keyboard(shortcut + "configuracoes{Enter}");
  expect(useUIStore.getState().page).toBe("ajustes");
});

it("mantém a varredura visível quando não há tarefas atrasadas", async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.keyboard(shortcut + "varredura{Enter}");
  expect(await screen.findByText("Nenhuma tarefa atrasada por aqui.")).toBeVisible();
  screen.getByRole("button", { name: "Fechar" }).focus();
  await user.keyboard("{Escape}");
  expect(useUIStore.getState().sweepModalOpen).toBe(false);
});

it("abre a varredura com uma tarefa atrasada e inicia o modo foco livre", async () => {
  const user = userEvent.setup();
  const task = await ipc.createTask({ title: "Ler capítulo", dueAt: endOfDay(-1) });
  try {
    render(<App />);
    await user.keyboard(shortcut + "varredura{Enter}");
    const sweep = screen.getByRole("dialog", { name: "Varredura do dia" });
    expect(await within(sweep).findByText(task.title)).toBeVisible();
    await user.click(within(sweep).getByRole("button", { name: "Fechar" }));
    await user.keyboard(shortcut + "foco{Enter}");
    expect(screen.getByRole("heading", { name: "Sessão de foco livre" })).toBeVisible();
  } finally {
    await ipc.deleteTask(task.id);
  }
});

it("combina ações e busca local, abre a tarefa por Enter e destaca a nota por clique", async () => {
  const user = userEvent.setup();
  const search = vi.spyOn(ipc, "searchLocal").mockResolvedValue([
    { entityType: "task", entityId: "t", title: "Praticar foco", body: "Ler", subject: null },
    { entityType: "note", entityId: "n", title: null, body: "Meu foco", subject: null },
  ]);
  render(<App />);
  await user.keyboard(shortcut + "  foco ");
  const dialog = within(palette());
  expect(dialog.getByText("Iniciar Modo Foco")).toBeVisible();
  expect(await dialog.findByText("Praticar foco")).toBeVisible();
  expect(search).toHaveBeenCalledExactlyOnceWith("foco");
  await user.keyboard("{ArrowDown}{Enter}");
  expect(useUIStore.getState()).toMatchObject({ selectedTaskId: "t", page: "tarefas", searchOpen: false });
  await user.keyboard("{Escape}" + shortcut + "foco");
  await user.click(await within(palette()).findByText("Meu foco"));
  expect(useUIStore.getState()).toMatchObject({ highlightedNoteId: "n", page: "brain-dump", searchOpen: false });
});

it("mostra só os serviços disponíveis, sincroniza uma réplica offline e aciona a captura", async () => {
  const user = userEvent.setup();
  const configured = { ...await ipc.tursoStatus(), configured: true, url: "libsql://teste.turso.io" };
  vi.spyOn(ipc, "tursoStatus").mockResolvedValue(configured);
  const sync = vi.spyOn(ipc, "tursoSync").mockResolvedValue({ mode: "replica", syncedAt: new Date().toISOString() });
  const capture = vi.spyOn(ipc, "showQuickCapture").mockResolvedValue(null);
  render(<App />);
  await user.keyboard(shortcut + "sincronizar");
  expect(await screen.findByText("Sincronizar Turso")).toBeVisible();
  expect(within(palette()).getAllByRole("option")).toHaveLength(1);
  await user.keyboard("{Enter}");
  expect(sync).toHaveBeenCalledOnce();
  expect(await screen.findByText("Sincronização com Turso concluída.")).toBeVisible();
  await user.keyboard(shortcut + "captura{Enter}");
  expect(capture).toHaveBeenCalledOnce();
});

it("oferece as integrações conectadas e informa falhas sem expor a resposta do serviço", async () => {
  const user = userEvent.setup();
  const google = await ipc.googleCalendarStatus();
  const spotify = await ipc.spotifyStatus();
  const steam = await ipc.steamStatus();
  const xbox = await ipc.xboxStatus();
  vi.spyOn(ipc, "googleCalendarStatus").mockResolvedValue({ ...google, connected: true });
  vi.spyOn(ipc, "spotifyStatus").mockResolvedValue({ ...spotify, connected: true });
  vi.spyOn(ipc, "steamStatus").mockResolvedValue({ ...steam, connected: true });
  vi.spyOn(ipc, "xboxStatus").mockResolvedValue({ ...xbox, connected: true });
  const sync = vi.spyOn(ipc, "xboxSync").mockRejectedValue(new Error("erro interno"));
  render(<App />);
  await user.keyboard(shortcut + "sync");
  const dialog = within(palette());
  for (const name of ["Google Calendar", "Spotify", "Steam", "Xbox"]) {
    expect(await dialog.findByText("Sincronizar " + name)).toBeVisible();
  }
  expect(dialog.queryByText("Sincronizar Turso")).toBeNull();
  await user.click(dialog.getByText("Sincronizar Xbox"));
  expect(sync).toHaveBeenCalledOnce();
  expect(await screen.findByText(/Não foi possível sincronizar com Xbox/)).toBeVisible();
  expect(screen.queryByText(/erro interno/)).toBeNull();
});
