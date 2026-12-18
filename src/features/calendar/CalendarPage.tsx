import { useState } from "react";
import { Choices } from "@/components/Choices";
import { localDay } from "@/lib/dates";
import { useDataMutation, useGoogleCalendarStatus } from "@/lib/queryKeys";
import { useToday } from "@/lib/sync";
import { googleCalendarSync, type CalendarEvent } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { DayBlocks, DayButton, dayFormat, useAgendaDays, weekdays } from "./AgendaDays";
import { EventDrawer } from "./EventDrawer";

const views = ["Semana", "Mês"] as const;
const monthLabel = new Intl.DateTimeFormat("pt-BR", { month: "long", year: "numeric" });
const weekLabel = new Intl.DateTimeFormat("pt-BR", { day: "numeric", month: "short", year: "numeric" });

export function CalendarPage() {
  const [view, setView] = useState<typeof views[number]>("Semana");
  const [selection, select] = useState<Date | null>(null);
  const [drawer, setDrawer] = useState<{ date: Date; event?: CalendarEvent } | null>(null);
  const today = useToday();
  const selected = selection ?? today;
  const monthly = view === "Mês";
  const { days, message } = useAgendaDays(selected, monthly);
  const active = days.find((day) => day.date.getTime() === selected.getTime())!;
  const google = useGoogleCalendarStatus();
  const sync = useDataMutation(googleCalendarSync, "calendar");
  const navigate = useUIStore((state) => state.navigate);
  const period = monthly ? monthLabel.format(selected) : weekLabel.formatRange(days[0].date, days[6].date);
  const edit = (event: CalendarEvent) => setDrawer({ date: new Date(event.startAt), event });

  function move(offset: number) {
    const target = monthly ? new Date(selected.getFullYear(), selected.getMonth() + offset, 1)
      : localDay(selected, offset * 7);
    const currentMonth = target.getMonth() === today.getMonth() && target.getFullYear() === today.getFullYear();
    select(monthly && currentMonth ? null : target);
  }

  return (
    <>
      <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
        <h1 className="page-heading mb-0">Agenda</h1>
        <div className="flex items-center gap-3">
          {google.data?.connected ?
            <button className="action" disabled={sync.isPending} onClick={() => sync.mutate(undefined)}>
              {sync.isPending ? "Sincronizando…" : "Sincronizar"}
            </button> :
            <button className="text-action" onClick={() => navigate("ajustes")}>Conectar Google</button>}
          <button className="action action-primary" onClick={() => setDrawer({ date: selected })}>Novo evento</button>
        </div>
      </div>
      {sync.isSuccess && <p className="mb-3 text-ok" role="status">Agenda sincronizada. Atualizações
        {" "}<span className="font-mono tabular-nums">{sync.data.upsertedCount}</span>, exclusões
        {" "}<span className="font-mono tabular-nums">{sync.data.deletedCount}</span>.</p>}
      {sync.isError && <p className="mb-3" role="alert">Não foi possível sincronizar agora. Seus eventos locais continuam disponíveis.</p>}
      <section className="panel">
        <div className="mb-5 flex flex-wrap items-center justify-between gap-3">
          <Choices label="Período" options={views} value={view} onChange={setView} />
          <h2 className="font-mono text-base font-medium tabular-nums first-letter:uppercase" aria-live="polite">{period}</h2>
          <div className="flex gap-1">
            <button className="text-action" onClick={() => move(-1)}>Anterior</button>
            <button className="text-action bg-elevated text-primary" onClick={() => select(null)}>Hoje</button>
            <button className="text-action" onClick={() => move(1)}>Próximo</button>
          </div>
        </div>
        {message && <p role="status" className="mb-3 text-[13px]">{message}</p>}
        {monthly ? (
          <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_18rem]">
            <div className="grid grid-cols-7 content-start gap-1 text-center">
              {weekdays.map((name) => <span key={name} className="pb-2 text-xs text-secondary">{name}</span>)}
              {days.map((day) => (
                <DayButton key={day.date.getTime()} day={day} today={day.date.getTime() === today.getTime()}
                  muted={day.date.getMonth() !== selected.getMonth()} selected={day === active} onSelect={select} />
              ))}
            </div>
            <div className="min-w-0 border-t border-subtle pt-5 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-5">
              <h3 className="mb-3 font-mono text-sm tabular-nums first-letter:uppercase">{dayFormat.format(selected)}</h3>
              <DayBlocks day={active} onEvent={edit} />
              {!message && !active.blocks.length && <p className="text-[13px]">Nenhum bloco para este dia.</p>}
              <button className="action mt-4" onClick={() => setDrawer({ date: selected })}>Novo evento neste dia</button>
            </div>
          </div>
        ) : (
          <div className="overflow-x-auto p-1">
            <div className="grid min-h-[34rem] min-w-[840px] grid-cols-7 divide-x divide-subtle xl:min-h-[40rem]">
              {days.map((day, index) => {
                const current = day.date.getTime() === today.getTime();
                const label = "Novo evento em " + dayFormat.format(day.date);
                return (
                  <div key={day.date.getTime()} className={`flex min-w-0 flex-col px-1.5 pb-3 xl:px-2 ${current ? "rounded-xl bg-focus/5" : ""}`}>
                    <button className={`mb-3 flex w-full items-center justify-between rounded-xl px-2 py-2 hover:bg-elevated
                      ${current ? "bg-focus/15 text-focus" : "text-secondary"}`}
                      aria-label={label} title={label} aria-current={current ? "date" : undefined}
                      onClick={() => setDrawer({ date: day.date })}>
                      <span className="text-xs">{weekdays[index]}</span>
                      <time className="text-lg font-semibold">{day.date.getDate()}</time>
                    </button>
                    <DayBlocks day={day} onEvent={edit} />
                    <button className="mt-2 w-full rounded-lg text-lg text-muted hover:bg-elevated hover:text-primary"
                      aria-label={"Adicionar evento em " + dayFormat.format(day.date)}
                      onClick={() => setDrawer({ date: day.date })}>+</button>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </section>
      {drawer && <EventDrawer {...drawer} connected={!!google.data?.connected} onClose={() => setDrawer(null)} />}
    </>
  );
}
