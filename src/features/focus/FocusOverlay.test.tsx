import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import * as ipc from "@/lib/tauri";
import { useFocusStore, type Preset } from "@/stores/focusStore";
import { FocusOverlay } from "./FocusOverlay";

const button = (name: string) => screen.getByRole("button", { name });
const advance = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

async function open(task?: ipc.Task, preset: Preset = "25/5") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  vi.spyOn(ipc, "listSettings").mockResolvedValue({ "focus.preset": preset });
  const start = vi.spyOn(ipc, "startFocusSession");
  const finish = vi.spyOn(ipc, "finishFocusSession");
  const update = vi.spyOn(ipc, "updateTask");
  const invalidate = vi.spyOn(client, "invalidateQueries");
  useFocusStore.setState(useFocusStore.getInitialState());
  useFocusStore.getState().openFocus(task);
  render(<QueryClientProvider client={client}><FocusOverlay /></QueryClientProvider>);
  await waitFor(() => expect(button("Iniciar foco")).toBeEnabled());
  return { start, finish, update, invalidate };
}

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("carrega a tarefa e o padrão, captura uma distração e encerra uma única vez", async () => {
  const task = await ipc.createTask({ title: "Estudar", nextAction: "Abrir o livro", context: "faculdade", subject: "Cálculo" });
  const { start, finish, invalidate } = await open(task, "45/10");
  const note = vi.spyOn(ipc, "createNote");
  expect(screen.getByText("Faculdade · Cálculo")).toBeVisible();
  expect(screen.getByRole("heading", { name: "Estudar" })).toBeVisible();
  expect(screen.getByText("Próxima ação")).toBeVisible();
  expect(screen.getByText("Abrir o livro")).toBeVisible();
  expect(button("45/10")).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("timer")).toHaveTextContent("45:00");
  vi.useFakeTimers();
  await act(async () => { fireEvent.click(button("Iniciar foco")); });
  expect(start).toHaveBeenCalledExactlyOnceWith(task.id, 45);
  await advance(60_000);
  const input = screen.getByLabelText("Capturar distração");
  input.focus();
  fireEvent.change(input, { target: { value: "Levar o livro" } });
  fireEvent.submit(input.closest("form")!);
  await advance(10);
  expect(screen.getByText("Salvo no Brain Dump")).toBeVisible();
  expect(note).toHaveBeenCalledExactlyOnceWith({ content: "Levar o livro" });
  expect(invalidate).toHaveBeenCalledWith({ queryKey: ["notes"] });
  await advance(2500);
  expect(screen.queryByText("Salvo no Brain Dump")).toBeNull();
  expect(screen.getByRole("timer")).toHaveTextContent("43:58");
  fireEvent.keyDown(input, { key: "Escape" });
  expect(useFocusStore.getState().isOpen).toBe(true);
  expect(button("Pausar")).toBeEnabled();
  expect(finish).not.toHaveBeenCalled();
  invalidate.mockClear();
  await act(async () => {
    fireEvent.click(button("Encerrar sessão"));
    fireEvent.keyDown(window, { key: "Escape" });
  });
  expect(finish).toHaveBeenCalledExactlyOnceWith(expect.any(String), 1, false);
  expect(invalidate).toHaveBeenCalledWith({ queryKey: ["focus-sessions"] });
  expect(invalidate).toHaveBeenCalledWith({ queryKey: ["tasks"] });
  expect(button("Iniciar foco")).toBeVisible();
});

it("define a próxima ação e conclui a tarefa com a sessão ainda ativa", async () => {
  const user = userEvent.setup();
  const task = await ipc.createTask({ title: "Redação" });
  const { update, finish } = await open(task);
  await user.type(screen.getByLabelText("Próxima ação"), "Escrever o título{Enter}");
  expect(await screen.findByText("Escrever o título")).toBeVisible();
  expect(update).toHaveBeenCalledWith(task.id, { nextAction: "Escrever o título" });
  await user.click(button("Iniciar foco"));
  await user.click(button("Concluir tarefa"));
  expect(await screen.findByText(/Tarefa concluída/)).toBeVisible();
  expect(update).toHaveBeenLastCalledWith(task.id, { status: "done" });
  expect(finish).toHaveBeenCalledExactlyOnceWith(expect.any(String), 0, false);
  await user.click(button("Sair do foco"));
  expect(finish).toHaveBeenCalledOnce();
});

it("conta para cima no Livre, exclui os intervalos pausados e salva ao sair com Esc", async () => {
  const { start, finish } = await open();
  fireEvent.click(button("Livre"));
  expect(screen.getByText("00:00")).toBeVisible();
  vi.useFakeTimers();
  await act(async () => { fireEvent.click(button("Iniciar foco")); });
  expect(start).toHaveBeenCalledExactlyOnceWith(undefined, undefined);
  await advance(40_000);
  fireEvent.click(button("Pausar"));
  await advance(180_000);
  expect(screen.getByText("00:40")).toBeVisible();
  fireEvent.click(button("Retomar"));
  await advance(80_000);
  expect(screen.getByText("02:00")).toBeVisible();
  await act(async () => { fireEvent.keyDown(window, { key: "Escape" }); });
  expect(finish).toHaveBeenCalledExactlyOnceWith(expect.any(String), 2, false);
  expect(useFocusStore.getState().isOpen).toBe(false);
});

it.each([
  ["25/5", 25, 5],
  ["45/10", 45, 10],
] as const)("completa %s uma vez e oferece uma pausa sem registrar minutos extras", async (preset, minutes, rest) => {
  const { start, finish } = await open(undefined, preset);
  vi.useFakeTimers();
  await act(async () => { fireEvent.click(button("Iniciar foco")); });
  await advance(minutes * 60_000);
  expect(finish).toHaveBeenCalledExactlyOnceWith(expect.any(String), minutes, true);
  expect(screen.getByText(/Bloco concluído/)).toBeVisible();
  expect(button("Novo bloco")).toBeVisible();
  fireEvent.click(button(`Iniciar pausa (${rest} min)`));
  expect(screen.getByText("Pausa")).toBeVisible();
  expect(screen.getByRole("timer")).toHaveTextContent(rest === 5 ? "05:00" : "10:00");
  if (rest === 5) {
    await advance(rest * 60_000);
    expect(screen.getByText(/Pausa concluída/)).toBeVisible();
    await act(async () => { fireEvent.click(button("Novo bloco")); });
  } else {
    await act(async () => { fireEvent.click(button("Pular pausa")); });
  }
  expect(start).toHaveBeenCalledTimes(2);
  expect(finish).toHaveBeenCalledOnce();
  expect(button("Pausar")).toBeVisible();
});

it("mantém a sessão pausada se o encerramento falhar e permite tentar novamente", async () => {
  const user = userEvent.setup();
  const { finish } = await open();
  finish.mockRejectedValueOnce(new Error());
  await user.click(button("Iniciar foco"));
  await user.click(button("Sair do foco"));
  expect(screen.getByRole("alert")).toHaveTextContent(/pausada/);
  expect(useFocusStore.getState().isOpen).toBe(true);
  await user.click(button("Sair do foco"));
  expect(finish.mock.calls[1]).toEqual(finish.mock.calls[0]);
  expect(useFocusStore.getState().isOpen).toBe(false);
});

it("repete apenas a conclusão da tarefa quando a sessão já foi salva", async () => {
  const user = userEvent.setup();
  const task = await ipc.createTask({ title: "Revisar o texto" });
  const { update, finish } = await open(task);
  await user.click(button("Iniciar foco"));
  update.mockRejectedValueOnce(new Error());
  await user.click(button("Concluir tarefa"));
  expect(screen.getByRole("alert")).toHaveTextContent(/concluir a tarefa/);
  await user.click(button("Concluir tarefa"));
  expect(screen.getByText(/Tarefa concluída/)).toBeVisible();
  expect(finish).toHaveBeenCalledOnce();
  expect(update).toHaveBeenCalledTimes(2);
});
