import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "@/App";
import { endOfDay, localDateTime } from "@/lib/dates";
import * as ipc from "@/lib/tauri";
import { useUIStore, type Page } from "@/stores/uiStore";
import { useFocusStore } from "@/stores/focusStore";

function start(page: Page) {
  useUIStore.setState({ ...useUIStore.getInitialState(), page });
  useFocusStore.setState(useFocusStore.getInitialState());
  render(<App />);
  return userEvent.setup();
}

afterEach(async () => {
  vi.restoreAllMocks();
  for (const note of await ipc.listNotes({ includeArchived: true })) await ipc.deleteNote(note.id);
  for (const task of [...await ipc.listTasks(), ...await ipc.listTasks({ view: "done" })]) await ipc.deleteTask(task.id);
});

const button = (name: string) => screen.getByRole("button", { name });

it("cria só com o título para hoje, filtra por contexto e alterna conclusão e reabertura", async () => {
  const user = start("tarefas");
  await user.type(screen.getByPlaceholderText("Nova tarefa ou entrega..."), "Ler artigo{Enter}");
  expect(await screen.findByText("Ler artigo")).toBeVisible();
  expect(await ipc.listTasks()).toMatchObject([{ title: "Ler artigo", context: "pessoal", dueAt: endOfDay() }]);
  const context = screen.getByLabelText("Filtrar por contexto");
  await user.selectOptions(context, "trabalho");
  await screen.findByText("Nenhuma tarefa nesta lista.");
  await user.selectOptions(context, "pessoal");
  await user.click(await screen.findByLabelText("Concluir Ler artigo"));
  await user.click(button("Concluídas"));
  await user.click(await screen.findByLabelText("Reabrir Ler artigo"));
  await user.click(button("Todas"));
  expect(await screen.findByLabelText("Concluir Ler artigo")).not.toBeChecked();
  await user.click(button("Próximos 7 dias"));
  expect(await screen.findByText("Nenhuma tarefa nesta lista.")).toBeVisible();
});

it("edita a tarefa com horário local, limpa campos opcionais com null e confirma a exclusão", async () => {
  const task = await ipc.createTask({ title: "Prova", dueAt: endOfDay(), estimateMin: 20, nextAction: "Ler", subject: "História" });
  const update = vi.spyOn(ipc, "updateTask");
  const user = start("tarefas");
  await user.click(await screen.findByText("Prova"));
  const drawer = within(screen.getByRole("dialog", { name: "Editar tarefa" }));
  expect(drawer.getByLabelText("Prazo")).toHaveValue(localDateTime(task.dueAt));
  await user.clear(drawer.getByLabelText("Título"));
  await user.type(drawer.getByLabelText("Título"), "Revisar");
  await user.selectOptions(drawer.getByLabelText("Tipo"), "prova");
  await user.selectOptions(drawer.getByLabelText("Prioridade"), "alta");
  for (const label of ["Próxima ação", "Estimativa (min)", "Disciplina / Projeto"]) await user.clear(drawer.getByLabelText(label));
  await user.click(button("Limpar prazo"));
  await user.click(button("Salvar alterações"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(update).toHaveBeenCalledWith(task.id, expect.objectContaining({
    title: "Revisar", kind: "prova", priority: "alta", dueAt: null, estimateMin: null, nextAction: null, subject: null,
  }));
  await user.click(button("Todas"));
  await user.click(await screen.findByText("Revisar"));
  fireEvent.change(screen.getByLabelText("Prazo"), { target: { value: "2028-07-04T14:30" } });
  await user.click(button("Salvar alterações"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect((await ipc.listTasks())[0].dueAt).toBe(new Date(2028, 6, 4, 14, 30).toISOString());
  await user.click(button("Editar Revisar"));
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.click(button("Editar Revisar"));
  await user.click(button("Excluir tarefa"));
  expect(await ipc.listTasks()).toHaveLength(1);
  await user.click(button("Confirmar exclusão"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(await ipc.listTasks()).toHaveLength(0);
});

it("seleciona todas as atrasadas e permite reagendar somente parte antes de concluir a varredura", async () => {
  const tasks = await Promise.all(["Livro", "Série", "Relatório"].map((title) => ipc.createTask({ title, dueAt: endOfDay(-2) })));
  const sweep = vi.spyOn(ipc, "sweepOverdueTasks");
  const user = start("tarefas");
  await user.click(await screen.findByRole("button", { name: "Atrasadas (3)" }));
  await user.click(button("Fazer varredura"));
  const dialog = within(screen.getByRole("dialog", { name: "Varredura do dia" }));
  expect(await dialog.findByLabelText("Livro")).toBeChecked();
  await user.click(dialog.getByLabelText("Livro"));
  await user.click(button("Amanhã"));
  expect(await dialog.findByText("Tudo certo. Lista atualizada.")).toBeVisible();
  expect(sweep).toHaveBeenCalledWith({ action: "tomorrow", taskIds: expect.arrayContaining([tasks[1].id, tasks[2].id]) });
  expect(await ipc.listTasks({ view: "upcoming" })).toHaveLength(2);
  await user.click(button("Mover para hoje"));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 2000 });
  expect(await ipc.listTasks({ view: "today" })).toMatchObject([{ title: "Livro", dueAt: endOfDay() }]);
});

it("salva, pesquisa por prefixo, fixa, edita, arquiva, restaura e promove uma nota", async () => {
  await ipc.createNote({ content: "Outra ideia" });
  const list = vi.spyOn(ipc, "listNotes");
  const user = start("brain-dump");
  await user.type(screen.getByLabelText("Nova nota"), "Cálculo{Enter}Exercícios{Control>}{Enter}{/Control}");
  expect(await screen.findByText("Cálculo Exercícios")).toBeVisible();
  await user.type(screen.getByRole("searchbox"), "calc");
  await waitFor(() => expect(screen.queryByText("Outra ideia")).toBeNull());
  expect(list).toHaveBeenCalledWith({ search: "calc", includeArchived: false });
  await user.click(await screen.findByRole("button", { name: "Fixar" }));
  await screen.findByText("Fixada");
  await user.click(button("Editar"));
  await user.type(screen.getByLabelText("Editar nota"), " 2");
  await user.click(button("Salvar alterações"));
  await screen.findByText("Cálculo Exercícios 2");
  await user.click(button("Arquivar"));
  await screen.findByText("Nenhuma nota encontrada.");
  await user.click(screen.getByLabelText("Mostrar arquivadas"));
  await user.click(await screen.findByRole("button", { name: "Restaurar" }));
  await waitFor(() => expect(button("Promover para tarefa")).toBeEnabled());
  await user.click(button("Promover para tarefa"));
  await user.click(await screen.findByRole("button", { name: "Promovida" }));
  expect(await screen.findByLabelText("Título")).toHaveValue("Cálculo");
  expect(await ipc.listTasks()).toHaveLength(1);
});

it("conecta o briefing, prioridades, foco, varredura global e notas rápidas", async () => {
  const task = await ipc.createTask({ title: "Estudar", dueAt: endOfDay(), nextAction: "Abrir livro" });
  await ipc.createTask({ title: "Rever", dueAt: endOfDay(-1) });
  const summary = vi.spyOn(ipc, "listTodayFocus");
  const user = start("inicio");
  expect(await screen.findByText(/1 prioridade para hoje/)).toBeVisible();
  expect(summary).toHaveBeenCalledWith(5);
  expect(screen.getByText("Abrir livro")).toBeVisible();
  await user.click(button("Iniciar foco em Estudar"));
  expect(useFocusStore.getState()).toMatchObject({ isOpen: true, task });
  const focus = within(screen.getByRole("dialog", { name: "Modo Foco" }));
  expect(focus.getByRole("heading", { name: "Estudar" })).toBeVisible();
  expect(focus.getByText("Abrir livro")).toBeVisible();
  await user.click(button("Sair do foco"));
  await user.click(button("Fazer varredura"));
  expect(await screen.findByLabelText("Rever")).toBeChecked();
  await user.click(button("Fechar"));
  await user.click(screen.getByLabelText("Concluir Estudar"));
  await screen.findByText("Nenhuma prioridade definida");
  const quick = screen.getByLabelText("Tirar da cabeça");
  await user.type(quick, "Nova ideia{Enter}");
  await screen.findByText("Nota salva.");
  expect(quick).toHaveValue("");
  await user.click(button("Promover para tarefa · Nova ideia"));
  await waitFor(() => expect(screen.queryByText("Nova ideia")).toBeNull());
  expect(await ipc.listTasks({ view: "all" })).toContainEqual(expect.objectContaining({ title: "Nova ideia" }));
});

it("Ctrl+K abre uma tarefa concluída e destaca uma nota arquivada mesmo com outros filtros", async () => {
  await ipc.createTask({ title: "Artigo", status: "done" });
  const note = await ipc.createNote({ content: "Anotações" });
  await ipc.updateNote(note.id, { archived: true });
  const user = start("inicio");
  await user.keyboard("{Control>}k{/Control}arti");
  const dialog = within(screen.getByRole("dialog"));
  await dialog.findByText("Artigo");
  await user.click(dialog.getByRole("button", { name: "Tarefa Artigo" }));
  expect(await screen.findByLabelText("Título")).toHaveValue("Artigo");
  expect(button("Tarefas")).toHaveAttribute("aria-current", "page");
  await user.click(button("Fechar"));
  await user.click(button("Brain Dump"));
  await user.type(screen.getByRole("searchbox"), "outro");
  await user.keyboard("{Control>}k{/Control}anot");
  await user.click(await screen.findByRole("button", { name: "Nota Anotações" }));
  expect(await screen.findByRole("article", { name: "Anotações" })).toHaveFocus();
  expect(screen.getByRole("searchbox")).toHaveValue("");
  expect(screen.getByLabelText("Mostrar arquivadas")).toBeChecked();
});

it("mantém o rascunho se a captura falhar e abre o foco com a tarefa editada", async () => {
  vi.spyOn(ipc, "createTask").mockRejectedValueOnce(new Error("Indisponível"));
  const user = start("tarefas");
  const title = screen.getByPlaceholderText("Nova tarefa ou entrega...");
  await user.type(title, "Revisar{Enter}");
  expect(await screen.findByRole("alert")).toHaveTextContent("Seu texto continua aqui");
  expect(title).toHaveValue("Revisar");
  await user.click(button("Adicionar"));
  await user.click(await screen.findByText("Revisar"));
  const drawer = within(screen.getByRole("dialog"));
  await user.type(drawer.getByLabelText("Próxima ação"), "Abrir o caderno");
  const update = vi.spyOn(ipc, "updateTask");
  await user.click(drawer.getByRole("button", { name: "Iniciar Foco" }));
  await waitFor(() => expect(useFocusStore.getState().task?.nextAction).toBe("Abrir o caderno"));
  expect(within(screen.getByRole("dialog", { name: "Modo Foco" })).getByText("Abrir o caderno")).toBeVisible();
  expect(update).toHaveBeenCalledWith(expect.any(String), { nextAction: "Abrir o caderno" });
});

it("mantém a varredura aberta se o lote falhar e permite tentar novamente", async () => {
  await ipc.createTask({ title: "Rever texto", dueAt: endOfDay(-1) });
  vi.spyOn(ipc, "sweepOverdueTasks").mockRejectedValueOnce(new Error("Indisponível"));
  const user = start("inicio");
  await user.click(await screen.findByText("Fazer varredura"));
  await user.click(await screen.findByText("Próxima semana"));
  expect(await screen.findByRole("alert")).toHaveTextContent("Confira a seleção");
  expect(screen.getByLabelText("Rever texto")).toBeChecked();
  await user.click(button("Remover"));
  expect(await ipc.listTasks({ view: "overdue" })).toHaveLength(1);
  await user.click(button("Confirmar remoção"));
  await screen.findByText("Tudo certo. Lista atualizada.");
  expect(await ipc.listTasks()).toHaveLength(0);
});
