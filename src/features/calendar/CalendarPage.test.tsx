import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "@/App";
import * as ipc from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";

const iso = (day: number, hour = 0, minute = 0, second = 0) =>
  new Date(2026, 6, day, hour, minute, second).toISOString();
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const meeting = { title: "Reunião", startAt: iso(15, 9), endAt: iso(15, 10) };

function start(page: "agenda" | "inicio" = "agenda") {
  useUIStore.setState({ ...useUIStore.getInitialState(), page });
  render(<App />);
  return userEvent.setup();
}

function connected() {
  vi.spyOn(ipc, "googleCalendarStatus").mockResolvedValue({
    connected: true, hasClientId: true, hasClientSecret: false, calendarId: "primary",
    lastSyncedAt: null, redirectUri: "http://127.0.0.1:43821/oauth/google/callback",
  });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 6, 15, 8));
});

afterEach(async () => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  for (const event of await ipc.listCalendarEvents(iso(1), iso(32))) await ipc.deleteCalendarEvent(event.id);
  for (const task of await ipc.listTasks()) await ipc.deleteTask(task.id);
});

it("consulta semanas e meses completos, navega entre períodos e volta para hoje", async () => {
  await ipc.createCalendarEvent(meeting);
  const list = vi.spyOn(ipc, "listCalendarEvents");
  const user = start();
  expect(button("Semana")).toHaveAttribute("aria-pressed", "true");
  expect(await screen.findByRole("button", { name: /09:00–10:00\s*Local\s*Reunião/ })).toBeVisible();
  expect(list).toHaveBeenLastCalledWith(iso(12), iso(19));
  await user.click(button("Próximo"));
  expect(list).toHaveBeenLastCalledWith(iso(19), iso(26));
  expect(screen.queryByText("Reunião")).toBeNull();
  await user.click(button("Anterior"));
  expect(await screen.findByText("Reunião")).toBeVisible();
  await user.click(button("Mês"));
  expect(button("Mês")).toHaveAttribute("aria-pressed", "true");
  expect(list).toHaveBeenLastCalledWith(iso(-2), iso(33)); // 28 de junho a 2 de agosto (exclusivo).
  expect(await screen.findByRole("button", { name: /15 de julho.*com compromissos/, pressed: true })).toBeVisible();
  await user.click(button(/16 de julho/));
  expect(screen.getByText("Nenhum bloco para este dia.")).toBeVisible();
  await user.click(button("Anterior"));
  expect(screen.getByText("junho de 2026")).toBeVisible();
  await user.click(button("Próximo"));
  expect(screen.getByText("julho de 2026")).toBeVisible();
  await user.click(button("Próximo"));
  expect(screen.getByText("agosto de 2026")).toBeVisible();
  await user.click(button("Hoje"));
  expect(screen.getByText("julho de 2026")).toBeVisible();
  expect(button(/15 de julho/)).toHaveAttribute("aria-pressed", "true");
  expect(await screen.findByText("Reunião")).toBeVisible();
});

it("exibe eventos locais e Google e abre entregas e provas no editor de tarefas", async () => {
  await ipc.createCalendarEvent(meeting);
  const remote = await ipc.createCalendarEvent({ title: "Seminário", startAt: iso(16, 10), endAt: iso(16, 11) });
  const list = ipc.listCalendarEvents;
  vi.spyOn(ipc, "listCalendarEvents").mockImplementation(async (from, until) =>
    (await list(from, until)).map((item) => item.id === remote.id ? { ...item, source: "google" } : item));
  const delivery = await ipc.createTask({ title: "Relatório", kind: "entrega", dueAt: iso(15, 18) });
  const exam = await ipc.createTask({ title: "Cálculo", kind: "prova", dueAt: iso(16, 14) });
  const user = start();
  expect(await screen.findByRole("button", { name: /Google\s*Seminário/ })).toBeVisible();
  expect(button(/Local\s*Reunião/)).toBeVisible();
  await user.click(await screen.findByRole("button", { name: /Entrega\s*Relatório/ }));
  expect(useUIStore.getState().selectedTaskId).toBe(delivery.id);
  expect(await within(screen.getByRole("dialog", { name: "Editar tarefa" })).findByLabelText("Título")).toHaveValue("Relatório");
  await user.keyboard("{Escape}");
  await user.click(button("Agenda"));
  await user.click(button("Mês"));
  await user.click(await screen.findByRole("button", { name: /16 de julho.*com compromissos, com prazos/ }));
  await user.click(button(/Prova\s*Cálculo/));
  expect(useUIStore.getState().selectedTaskId).toBe(exam.id);
  expect(await within(screen.getByRole("dialog", { name: "Editar tarefa" })).findByLabelText("Título")).toHaveValue("Cálculo");
});

it("cria um evento local no dia escolhido e recusa término anterior ao início", async () => {
  const create = vi.spyOn(ipc, "createCalendarEvent");
  const user = start();
  await user.click(button(/Novo evento em .*16 de julho/));
  await user.type(screen.getByLabelText("Título"), " Oficina ");
  expect(screen.queryByLabelText("Salvar no Google Calendar")).toBeNull();
  fireEvent.change(screen.getByLabelText("Início"), { target: { value: "2026-07-16T14:30" } });
  await user.click(button("Salvar evento"));
  expect(screen.getByRole("alert")).toHaveTextContent("Escolha um término após o início.");
  expect(create).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Término"), { target: { value: "2026-07-16T16:00" } });
  await user.click(button("Salvar evento"));
  expect(await screen.findByRole("button", { name: /14:30–16:00\s*Local\s*Oficina/ })).toBeVisible();
  expect(create).toHaveBeenCalledExactlyOnceWith({
    title: "Oficina", description: null, startAt: iso(16, 14, 30), endAt: iso(16, 16), allDay: false, syncToGoogle: false,
  });
});

it("envia o dia inteiro de meia-noite local até a próxima, com fuso e fim exclusivo", async () => {
  const create = vi.spyOn(ipc, "createCalendarEvent");
  const user = start();
  await user.click(button("Novo evento"));
  await user.type(screen.getByLabelText("Título"), "Folga");
  await user.click(screen.getByLabelText("Dia inteiro"));
  expect(screen.getByLabelText("Término")).toHaveValue("2026-07-15");
  await user.click(button("Salvar evento"));
  expect(await screen.findByRole("button", { name: /Dia inteiro\s*Local\s*Folga/ })).toBeVisible();
  const [input] = create.mock.calls[0];
  expect(input.allDay).toBe(true);
  expect(input.startAt).toMatch(/^2026-07-15T00:00:00[+-]\d\d:\d\d$/);
  expect(input.endAt).toMatch(/^2026-07-16T00:00:00[+-]\d\d:\d\d$/);
  expect(new Date(input.startAt).toISOString()).toBe(iso(15));
  expect(new Date(input.endAt).toISOString()).toBe(iso(16));
  await user.click(button(/Dia inteiro\s*Local\s*Folga/));
  expect(screen.getByLabelText("Término")).toHaveValue("2026-07-15");
  fireEvent.change(screen.getByLabelText("Término"), { target: { value: "2026-07-16" } });
  await user.click(button("Salvar alterações"));
  await waitFor(() => expect(screen.getAllByText("Folga")).toHaveLength(2));
  await user.click(button("Mês"));
  await user.click(await screen.findByRole("button", { name: /16 de julho.*com compromissos/ }));
  expect(screen.getByText("Folga")).toBeVisible();
  await user.click(button(/17 de julho/));
  expect(screen.queryByText("Folga")).toBeNull();
});

it("mantém o término à meia-noite ao marcar e desmarcar Dia inteiro", async () => {
  await ipc.createCalendarEvent({ title: "Plantão", startAt: iso(15, 23), endAt: iso(16) });
  const user = start();
  await user.click(await screen.findByText("Plantão"));
  const toggle = screen.getByLabelText("Dia inteiro");
  await user.click(toggle);
  expect(screen.getByLabelText("Término")).toHaveValue("2026-07-15");
  await user.click(toggle);
  expect(screen.getByLabelText("Término")).toHaveValue("2026-07-16T00:00");
});

it("só pede a criação no Google quando a opção é marcada com uma conta conectada", async () => {
  connected();
  const create = vi.spyOn(ipc, "createCalendarEvent");
  const user = start();
  await user.click(await screen.findByRole("button", { name: "Novo evento" }));
  await user.type(screen.getByLabelText("Título"), meeting.title);
  const google = await screen.findByLabelText("Salvar no Google Calendar");
  expect(google).not.toBeChecked();
  await user.click(google);
  await user.click(button("Salvar evento"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(create).toHaveBeenCalledExactlyOnceWith({ ...meeting, description: null, allDay: false, syncToGoogle: true });
});

it("omite a descrição intacta mesmo quando o campo normaliza quebras de linha do Windows", async () => {
  const event = await ipc.createCalendarEvent({ ...meeting, description: "Sala 2\r\nLevar caderno" });
  const update = vi.spyOn(ipc, "updateCalendarEvent");
  const user = start();
  await user.click(await screen.findByText("Reunião"));
  await user.type(screen.getByLabelText("Título"), " semanal");
  await user.click(button("Salvar alterações"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(update).toHaveBeenCalledExactlyOnceWith(event.id, { title: "Reunião semanal" });
});

it("limpa só a descrição, preserva os segundos e exige confirmação para excluir", async () => {
  const event = await ipc.createCalendarEvent({
    ...meeting, startAt: iso(15, 9, 0, 21), endAt: iso(15, 10, 0, 52), description: "Sala 2", color: "7",
  });
  const update = vi.spyOn(ipc, "updateCalendarEvent");
  const remove = vi.spyOn(ipc, "deleteCalendarEvent");
  const user = start();
  await user.click(await screen.findByText("Reunião"));
  await user.clear(screen.getByLabelText("Descrição"));
  await user.click(button("Salvar alterações"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(update).toHaveBeenCalledExactlyOnceWith(event.id, { description: null });
  await user.click(button(/Local\s*Reunião/));
  expect(screen.getByLabelText("Descrição")).toHaveValue("");
  await user.click(button("Excluir evento"));
  await user.click(button("Cancelar"));
  expect(screen.queryByText("Confirmar exclusão")).toBeNull();
  await user.click(button("Excluir evento"));
  expect(remove).not.toHaveBeenCalled();
  await user.click(button("Confirmar exclusão"));
  await waitFor(() => expect(screen.queryByText("Reunião")).toBeNull());
  expect(remove).toHaveBeenCalledExactlyOnceWith(event.id);
});

it("mostra o resumo da sincronização e mantém a agenda local visível se a próxima falhar", async () => {
  connected();
  await ipc.createCalendarEvent(meeting);
  const sync = vi.spyOn(ipc, "googleCalendarSync")
    .mockResolvedValueOnce({ upsertedCount: 3, deletedCount: 1, syncedAt: iso(15, 8), fullSync: false })
    .mockRejectedValueOnce(new Error("offline"));
  const user = start();
  await user.click(await screen.findByRole("button", { name: "Sincronizar" }));
  expect(await screen.findByText(/Agenda sincronizada/)).toHaveTextContent("Atualizações 3, exclusões 1.");
  await user.click(button("Sincronizar"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Seus eventos locais continuam disponíveis.");
  expect(screen.queryByText(/Agenda sincronizada/)).toBeNull();
  expect(button(/Local\s*Reunião/)).toBeVisible();
  expect(sync).toHaveBeenCalledTimes(2);
});

it("indica compromissos e prazos na Mini Agenda e troca os blocos ao selecionar o dia", async () => {
  await ipc.createCalendarEvent(meeting);
  await ipc.quickCaptureSubmit({ mode: "event", text: "Aula", startAt: iso(16, 10) });
  await ipc.createTask({ title: "Artigo", kind: "entrega", dueAt: iso(16, 17) });
  const user = start("inicio");
  const card = within(screen.getByRole("region", { name: "Mini Agenda" }));
  const today = await card.findByRole("button", { name: /15 de julho.*com compromissos/, pressed: true });
  const tomorrow = await card.findByRole("button", { name: /16 de julho.*com compromissos, com prazos/ });
  expect(today.querySelectorAll('[aria-hidden="true"] > span')).toHaveLength(1);
  expect(tomorrow.querySelectorAll('[aria-hidden="true"] > span')).toHaveLength(2);
  expect(card.getByText("Reunião")).toBeVisible();
  expect(card.queryByText("Aula")).toBeNull();
  await user.click(tomorrow);
  expect(tomorrow).toHaveAttribute("aria-pressed", "true");
  expect(card.queryByText("Reunião")).toBeNull();
  expect(card.getByRole("button", { name: /10:00–11:00\s*Local\s*Aula/ })).toBeVisible();
  expect(card.getByRole("button", { name: /Entrega\s*Artigo/ })).toBeVisible();
  await user.click(card.getByRole("button", { name: /17 de julho/ }));
  expect(card.getByText("Nenhum bloco para este dia.")).toBeVisible();
});
