import { useMemo, useState } from "react";
import { ArrowUpRight, Plus } from "lucide-react";
import { DayBlocks, DayButton, dayFormat, useAgendaDays } from "@/features/calendar/AgendaDays";
import { useToday } from "@/lib/sync";
import { MediaPicker } from "@/features/media/MediaPicker";
import { SweepBanner, TaskList } from "@/features/tasks/TaskList";
import { useDataMutation, useNotes, useTodayFocus } from "@/lib/queryKeys";
import { createNote, promoteNoteToTask } from "@/lib/tauri";
import { useFocusStore } from "@/stores/focusStore";
import { useUIStore, type Page } from "@/stores/uiStore";
import { Landscape } from "./Landscape";

function DayHeader({ now }: { now: Date }) {
  return (
    <div className="mb-6 flex flex-wrap items-baseline justify-between gap-3">
      <h1 className="text-3xl font-semibold tracking-tight text-primary sm:text-[34px]">
        Olá, João Pedro
      </h1>
      <time className="text-[13px] text-secondary first-letter:uppercase">{dayFormat.format(now)}</time>
    </div>
  );
}

function CardHeading({ title, page, label }: {
  title: string; page: Page; label: string;
}) {
  const navigate = useUIStore((state) => state.navigate);
  return (
    <div className="mb-4 flex items-center justify-between">
      <h2 className="panel-heading">{title}</h2>
      <button className="icon-button -my-1.5 -mr-2" aria-label={label} title={label} onClick={() => navigate(page)}>
        <ArrowUpRight size={18} />
      </button>
    </div>
  );
}

function Briefing({ summary }: { summary: ReturnType<typeof useTodayFocus> }) {
  const navigate = useUIStore((state) => state.navigate);
  const openFocus = useFocusStore((state) => state.openFocus);
  const total = summary.data?.todayTotal ?? 0;
  return (
    <section className="panel relative isolate overflow-hidden md:col-span-2" aria-labelledby="briefing">
      <Landscape />
      <div className="relative">
        <h2 id="briefing" className="panel-heading">Briefing do Dia</h2>
        <p className="mt-2" role="status">
          {summary.isPending ? "Preparando seu dia…" : summary.isError ? "Resumo indisponível no momento."
            : total ? `${total} ${total === 1 ? "prioridade" : "prioridades"} para hoje.`
            : "Nenhuma prioridade para hoje."}
          {!!summary.data?.overdueCount && " Há tarefas de outros dias para rever quando quiser."}
        </p>
        <div className="mt-5 flex flex-wrap gap-2.5">
          <button className="action" onClick={() => navigate("tarefas")}>Tarefa</button>
          <button className="action" onClick={() => navigate("agenda")}>Evento</button>
          <button className="action" onClick={() => navigate("brain-dump")}>Nota</button>
          <button className="action action-primary" onClick={() => openFocus()}>
            Iniciar Foco
          </button>
        </div>
      </div>
    </section>
  );
}

function Week({ now }: { now: Date }) {
  const navigate = useUIStore((state) => state.navigate);
  const [selected, select] = useState(now);
  const { days, message } = useAgendaDays(now);
  const active = days[selected.getDay()];
  return (
    <>
      <ol className="mb-4 grid grid-cols-7 gap-1 text-center" aria-label="Semana atual">
        {days.map((day, index) => (
          <li key={index} aria-current={index === now.getDay() ? "date" : undefined}>
            <DayButton compact day={day} today={index === now.getDay()} selected={day === active} onSelect={select} />
          </li>
        ))}
      </ol>
      {message && <p className="text-[13px]" role="status">{message}</p>}
      <DayBlocks day={active} limit={5} onEvent={() => navigate("agenda")} />
      {!message && !active.blocks.length && <p className="text-[13px]">
        {selected.getDay() === now.getDay() ? "Nenhum bloco para hoje." : "Nenhum bloco para este dia."}
      </p>}
    </>
  );
}

function QuickNotes() {
  const [content, setContent] = useState("");
  const notes = useNotes();
  const create = useDataMutation(createNote, "notes");
  const promote = useDataMutation((id: string) => promoteNoteToTask(id), "notes", "tasks");
  const highlight = useUIStore((state) => state.highlightNote);
  const recent = useMemo(() => notes.data?.filter((note) => !note.archived && !note.promotedTaskId)
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt)).slice(0, 3), [notes.data]);
  return (
    <>
      <form onSubmit={(event) => {
        event.preventDefault();
        if (content.trim() && !create.isPending) {
          create.mutate({ content: content.trim() }, { onSuccess: () => setContent("") });
        }
      }}>
        <input className="entry" aria-label="Tirar da cabeça" placeholder="Tirar da cabeça..."
          value={content} onChange={(event) => setContent(event.target.value)} readOnly={create.isPending} />
      </form>
      <p role="status" className="mt-2 text-xs">
        {create.isError ? "Não foi possível salvar. Tente novamente."
          : create.isSuccess && !content ? <span className="text-ok">Nota salva.</span> : "Enter para salvar"}
      </p>
      {promote.isError && <p role="alert">Não foi possível promover a nota.</p>}
      {notes.isError ? <p>Não foi possível carregar as notas.</p>
        : recent?.length ? (
          <ul className="mt-2 divide-y divide-subtle">
            {recent.map((note) => (
              <li key={note.id} className="flex items-center gap-2 py-1">
                <button className="min-w-0 flex-1 truncate rounded-lg text-left text-[13px] hover:text-focus"
                  onClick={() => highlight(note.id)}>{note.content}</button>
                <button className="icon-button" title="Promover para tarefa" disabled={promote.isPending}
                  aria-label={`Promover para tarefa · ${note.content.slice(0, 60)}`} onClick={() => promote.mutate(note.id)}>
                  <Plus size={16} />
                </button>
              </li>
            ))}
          </ul>
        ) : !notes.isPending && <p className="mt-3 text-[13px]">Sem notas recentes.</p>}
    </>
  );
}

export function DashboardPage() {
  const now = useToday();
  const summary = useTodayFocus();
  return (
    <>
      <DayHeader now={now} />
      <div className="grid grid-cols-1 gap-4 md:grid-cols-[minmax(0,1.14fr)_minmax(0,1fr)] xl:gap-5">
        <Briefing summary={summary} />
        <section className="panel flex flex-col" aria-label="Foco de Hoje">
          <CardHeading title="Foco de Hoje" page="tarefas" label="Abrir tarefas" />
          <SweepBanner count={summary.data?.overdueCount ?? 0} />
          {summary.isPending ? <p>Carregando prioridades…</p>
            : summary.isError ? <p role="alert">Não foi possível carregar as prioridades.</p>
            : summary.data.tasks.length ? <TaskList tasks={summary.data.tasks} compact /> : (
          <div className="flex flex-1 items-center py-2">
            <div>
              <h3 className="mb-1 font-semibold">Nenhuma prioridade definida</h3>
              <p className="max-w-sm">Aqui você verá até cinco tarefas e a próxima ação de cada uma.</p>
            </div>
          </div>
          )}
        </section>
        <section className="panel min-w-0" aria-label="Mini Agenda">
          <CardHeading title="Mini Agenda" page="agenda" label="Abrir agenda" />
          <Week key={now.getTime()} now={now} />
        </section>
        <section className="panel min-w-0" aria-label="Mídia Agora">
          <CardHeading title="Mídia Agora" page="midia" label="Abrir mídia" />
          <MediaPicker compact />
        </section>
        <section className="panel" aria-label="Brain Dump rápido">
          <CardHeading title="Brain Dump rápido" page="brain-dump" label="Abrir Brain Dump" />
          <QuickNotes />
        </section>
      </div>
    </>
  );
}
