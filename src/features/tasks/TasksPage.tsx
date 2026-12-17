import { useRef, useState } from "react";
import { Choices } from "@/components/Choices";
import { endOfDay } from "@/lib/dates";
import { useDataMutation, useTasks, useTodayFocus } from "@/lib/queryKeys";
import { createTask, type TaskContext, type TaskView } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { SweepBanner, TaskList } from "./TaskList";
import { contexts } from "./labels";
import { TaskDrawer } from "./TaskDrawer";

const views: TaskView[] = ["today", "upcoming", "overdue", "all", "done"];
const contextOptions = Object.entries(contexts).map(([id, text]) => <option key={id} value={id}>{text}</option>);

export function TasksPage() {
  const [view, setView] = useState<TaskView>("today");
  const [filter, setFilter] = useState<TaskContext | "">("");
  const [context, setContext] = useState<TaskContext>("pessoal");
  const selectedId = useUIStore((state) => state.selectedTaskId);
  const title = useRef<HTMLInputElement>(null);
  const nextAction = useRef<HTMLInputElement>(null);
  const create = useDataMutation(createTask, "tasks");
  const list = useTasks({ view, context: filter || undefined });
  const summary = useTodayFocus();
  const count = summary.data?.overdueCount ?? 0;
  const labels = {
    today: "Hoje", upcoming: "Próximos 7 dias", overdue: count ? `Atrasadas (${count})` : "Atrasadas",
    all: "Todas", done: "Concluídas",
  };

  return (
    <>
      <h1 className="page-heading">Tarefas</h1>
      <section className="panel mb-4" aria-label="Captura de tarefa">
        <form onSubmit={(event) => {
          event.preventDefault();
          const text = title.current!.value.trim();
          if (!text || create.isPending) return;
          create.mutate({
            title: text, nextAction: nextAction.current!.value.trim() || null, context,
            dueAt: view === "today" ? endOfDay() : null,
          }, { onSuccess: () => {
            title.current!.value = "";
            nextAction.current!.value = "";
            if (filter && filter !== context) setFilter(context);
            if (view !== "today") setView("all");
            title.current!.focus();
          } });
        }}>
          <div className="grid items-center gap-3 md:grid-cols-[1.25fr_1fr_auto_auto]">
            <input className="entry" ref={title} autoFocus={!selectedId} required readOnly={create.isPending}
              aria-label="Título da nova tarefa" placeholder="Nova tarefa ou entrega..." />
            <input className="entry" ref={nextAction} readOnly={create.isPending}
              aria-label="Próxima ação" placeholder="Primeiro passo de 2 min..." />
            <select className="entry" aria-label="Contexto da nova tarefa" value={context}
              onChange={(event) => setContext(event.target.value as TaskContext)}>{contextOptions}</select>
            <button className="action action-primary" disabled={create.isPending}>Adicionar</button>
          </div>
          <p className="mt-2 text-xs">Enter para salvar · {view === "today" ? "Para hoje às 23h59" : "Sem prazo, em Todas"}</p>
          {create.isError && <p role="alert">Não foi possível salvar. Seu texto continua aqui.</p>}
        </form>
      </section>
      <section className="panel">
        <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
          <Choices label="Visão de tarefas" options={views} labels={labels} value={view} onChange={setView} />
          <label className="flex items-center gap-2 text-[13px] text-secondary">
            Contexto
            <select aria-label="Filtrar por contexto" className="rounded-lg bg-elevated px-3 py-2 text-primary"
              value={filter} onChange={(event) => {
                const value = event.target.value as TaskContext | "";
                setFilter(value);
                if (value) setContext(value);
              }}>
              <option value="">Todos</option>{contextOptions}
            </select>
          </label>
        </div>
        <SweepBanner count={count} />
        {list.isPending ? <p>Carregando tarefas…</p>
          : list.isError ? <p role="alert">Não foi possível carregar as tarefas.</p>
          : list.data.length ? <TaskList tasks={list.data} /> : <p>Nenhuma tarefa nesta lista.</p>}
      </section>
      {selectedId && <TaskDrawer key={selectedId} id={selectedId} task={list.data?.find((task) => task.id === selectedId)} />}
    </>
  );
}
