import { useMemo } from "react";
import { kinds } from "@/features/tasks/labels";
import { localDay } from "@/lib/dates";
import { useCalendarEvents, useTasks } from "@/lib/queryKeys";
import type { CalendarEvent, Task } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";

export const weekdays = ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"];
export const dayFormat = new Intl.DateTimeFormat("pt-BR", { dateStyle: "full" });
const hour = new Intl.DateTimeFormat("pt-BR", { hour: "2-digit", minute: "2-digit" });

type Block =
  | { event: CalendarEvent; at: number }
  | { task: Task; at: number };
export type AgendaDay = { date: Date; blocks: Block[] };

export function useAgendaDays(anchor: Date, monthly = false) {
  const first = monthly ? new Date(anchor.getFullYear(), anchor.getMonth(), 1) : anchor;
  const start = localDay(first, -first.getDay());
  const last = new Date(first.getFullYear(), first.getMonth() + 1, 0);
  const count = monthly ? Math.ceil((first.getDay() + last.getDate()) / 7) * 7 : 7;
  const startAt = start.toISOString();
  const endAt = localDay(start, count).toISOString();
  const events = useCalendarEvents(startAt, endAt);
  const tasks = useTasks({ view: "all" });
  const days = useMemo(() => {
    const from = new Date(startAt);
    const until = Date.parse(endAt);
    const result = new Map<number, AgendaDay>();
    for (let date = from; date.getTime() < until; date = localDay(date, 1)) {
      result.set(date.getTime(), { date, blocks: [] });
    }
    for (const event of events.data ?? []) {
      const at = Date.parse(event.startAt);
      const end = Math.min(until, Date.parse(event.endAt));
      let date = localDay(new Date(Math.max(from.getTime(), at)));
      while (date.getTime() < end) {
        result.get(date.getTime())?.blocks.push({ event, at });
        date = localDay(date, 1);
      }
    }
    for (const task of tasks.data ?? []) {
      if (!task.dueAt || task.status === "done") continue;
      const at = Date.parse(task.dueAt);
      if (at >= from.getTime() && at < until) {
        result.get(localDay(new Date(at)).getTime())?.blocks.push({ task, at });
      }
    }
    const allDay = (block: Block) => Number("event" in block && block.event.allDay);
    for (const day of result.values()) day.blocks.sort((a, b) => allDay(b) - allDay(a) || a.at - b.at);
    return Array.from(result.values());
  }, [startAt, endAt, events.data, tasks.data]);

  const message = events.isError || tasks.isError ? "Não foi possível carregar toda a agenda."
    : events.isPending || tasks.isPending ? "Carregando agenda…" : null;
  return { days, message };
}

export function DayButton({ day, today, selected, onSelect, compact, muted }: {
  day: AgendaDay; today: boolean; selected: boolean; onSelect: (date: Date) => void;
  compact?: boolean; muted?: boolean;
}) {
  const events = day.blocks.some((item) => "event" in item);
  const deadlines = day.blocks.some((item) => "task" in item);
  const date = day.date;
  const label = [dayFormat.format(date), events && "com compromissos", deadlines && "com prazos"].filter(Boolean).join(", ");
  return (
    <button aria-label={label} aria-pressed={selected} aria-current={today ? "date" : undefined}
      onClick={() => onSelect(date)}
      className={`flex w-full flex-col items-center justify-center gap-1 rounded-xl hover:bg-elevated
        ${compact ? "py-2" : "h-24 lg:h-28 xl:h-32"} ${today ? "ring-1 ring-inset ring-focus/70" : ""}
        ${selected ? "bg-focus/15 font-semibold text-focus" : muted ? "text-muted" : "text-primary"}`}>
      {compact && <span className="text-xs text-secondary">{weekdays[date.getDay()]}</span>}
      <time className="text-base">{date.getDate()}</time>
      <span className="flex h-1.5 gap-1" aria-hidden="true">
        {events && <span className="size-1.5 rounded-full bg-ok" />}
        {deadlines && <span className="size-1.5 rounded-full bg-warn" />}
      </span>
    </button>
  );
}

export function DayBlocks({ day, onEvent, limit }: {
  day: AgendaDay; onEvent: (event: CalendarEvent) => void; limit?: number;
}) {
  const openTask = useUIStore((state) => state.openTask);
  return (
    <ul className="space-y-2">
      {day.blocks.slice(0, limit).map((block) => {
        const item = "event" in block ? block.event : block.task;
        const event = "event" in block ? block.event : null;
        const label = "task" in block ? kinds[block.task.kind] : block.event.source === "google" ? "Google" : "Local";
        return (
          <li key={label + item.id}>
            <button className="w-full rounded-xl bg-canvas/45 p-2.5 text-left text-[13px] hover:bg-elevated"
              onClick={() => event ? onEvent(event) : openTask(item.id)}>
              <span className="flex flex-wrap items-center justify-between gap-x-2 text-xs">
                {event?.allDay ? <span className="text-secondary">Dia inteiro</span> :
                  <time className="text-secondary">{hour.format(block.at)}{event && "–" + hour.format(Date.parse(event.endAt))}</time>}
                <span className={event ? "text-secondary" : "text-warn"}>{label}</span>
              </span>
              <span className={`mt-1 block wrap-anywhere ${limit ? "truncate" : ""} ${"task" in block && block.task.kind !== "tarefa" ? "font-semibold text-warn" : ""}`}>
                {item.title}
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}
