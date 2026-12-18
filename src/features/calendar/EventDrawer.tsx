import { useState, type FormEvent } from "react";
import { Modal } from "@/components/Modal";
import { localDateTime, localDay, localMidnightISO } from "@/lib/dates";
import { useDataMutation } from "@/lib/queryKeys";
import {
  createCalendarEvent, deleteCalendarEvent, updateCalendarEvent,
  type CalendarEvent, type CreateCalendarEventInput, type UpdateCalendarEventInput,
} from "@/lib/tauri";

function initialPeriod(date: Date, event?: CalendarEvent) {
  if (event) {
    const start = localDateTime(event.startAt);
    const end = localDateTime(event.endAt);
    if (!event.allDay) return { start, end };
    // O último dia visível é o que contém o instante anterior ao fim exclusivo.
    const last = localDateTime(new Date(Date.parse(event.endAt) - 1).toISOString());
    return { start: start.slice(0, 10) + "T09:00", end: last.slice(0, 10) + "T10:00" };
  }
  const start = localDay(date);
  const now = new Date();
  start.setHours(start.getTime() === localDay(now).getTime() ? Math.min(now.getHours() + 1, 23) : 9);
  return {
    start: localDateTime(start.toISOString()),
    end: localDateTime(new Date(start.getTime() + 3_600_000).toISOString()),
  };
}

export function EventDrawer({ date, event, connected, onClose }: {
  date: Date; event?: CalendarEvent; connected: boolean; onClose: () => void;
}) {
  const [initial] = useState(() => initialPeriod(date, event));
  const [start, setStart] = useState(initial.start);
  const [end, setEnd] = useState(initial.end);
  const [allDay, setAllDay] = useState(event?.allDay ?? false);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState("");
  const create = useDataMutation(createCalendarEvent, "calendar");
  const update = useDataMutation((patch: UpdateCalendarEventInput) => updateCalendarEvent(event!.id, patch), "calendar");
  const remove = useDataMutation(() => deleteCalendarEvent(event!.id), "calendar");
  const busy = create.isPending || update.isPending || remove.isPending;

  function submit(form: FormEvent<HTMLFormElement>) {
    form.preventDefault();
    if (busy || !start || !end) return;
    const data = new FormData(form.currentTarget);
    const title = String(data.get("title")).trim();
    const description = String(data.get("description")) || null;
    if (!title) return setError("Informe o título do evento.");
    const startAt = allDay ? localMidnightISO(new Date(start.slice(0, 10) + "T00:00")) : new Date(start).toISOString();
    const endAt = allDay ? localMidnightISO(localDay(new Date(end.slice(0, 10) + "T00:00"), 1)) : new Date(end).toISOString();
    const input: CreateCalendarEventInput = { title, description, startAt, endAt, allDay };
    // Preserve os segundos de horários importados quando o usuário não os editou.
    if (event && allDay === event.allDay) {
      if (start === initial.start) input.startAt = event.startAt;
      if (end === initial.end) input.endAt = event.endAt;
    }
    if (Date.parse(input.endAt) <= Date.parse(input.startAt)) {
      return setError(allDay ? "Escolha o mesmo dia ou uma data posterior ao início." : "Escolha um término após o início.");
    }
    setError("");
    if (!event) {
      create.mutate({ ...input, syncToGoogle: connected && data.has("google") }, { onSuccess: onClose });
      return;
    }
    const patch: UpdateCalendarEventInput = { ...input };
    // O textarea normaliza quebras de linha mesmo sem edição.
    if ((description ?? "") === (event.description ?? "").replace(/\r\n?/g, "\n")) delete patch.description;
    for (const key of Object.keys(patch) as (keyof UpdateCalendarEventInput)[]) {
      if (patch[key] === event[key]) delete patch[key];
    }
    if (Object.keys(patch).length) update.mutate(patch, { onSuccess: onClose });
    else onClose();
  }

  return (
    <Modal title={event ? "Editar evento" : "Novo evento"} drawer onClose={onClose}>
      <form onSubmit={submit}>
        <fieldset className="flex flex-col gap-4" disabled={busy}>
          <label className="field">Título
            <input className="entry" name="title" required defaultValue={event?.title} data-initial-focus />
          </label>
          <label className="flex items-center gap-2">
            <input type="checkbox" checked={allDay} onChange={(e) => {
              const checked = e.target.checked;
              // Meia-noite é exclusiva no horário e o último dia é inclusivo no formulário.
              if (end.endsWith("T00:00") && (!checked || end > start)) {
                setEnd(localDateTime(localDay(new Date(end), checked ? -1 : 1).toISOString()));
              }
              setAllDay(checked);
              setError("");
            }} />
            Dia inteiro
          </label>
          <label className="field">Início
            <input className="entry font-mono tabular-nums" required type={allDay ? "date" : "datetime-local"}
              value={allDay ? start.slice(0, 10) : start} onChange={(e) => {
                const next = e.target.value;
                if (next && !event && start.slice(0, 10) === end.slice(0, 10)) setEnd(next.slice(0, 10) + end.slice(10));
                setStart(allDay && next ? next + (start.slice(10) || "T09:00") : next);
              }} />
          </label>
          <label className="field">Término
            <input className="entry font-mono tabular-nums" required type={allDay ? "date" : "datetime-local"}
              value={allDay ? end.slice(0, 10) : end}
              onChange={(e) => setEnd(allDay && e.target.value ? e.target.value + (end.slice(10) || "T10:00") : e.target.value)} />
          </label>
          {allDay && <p className="-mt-2 text-xs">O dia de término está incluído.</p>}
          <label className="field">Descrição
            <textarea className="entry min-h-24" name="description" defaultValue={event?.description ?? ""} placeholder="Opcional" />
          </label>
          {!event && connected && (
            <label className="flex items-center gap-2"><input type="checkbox" name="google" />Salvar no Google Calendar</label>
          )}
          {event?.source === "google" && <p className="text-[13px]">Alterações e exclusões também serão aplicadas no Google Calendar.</p>}
          <div className="flex flex-wrap items-center gap-2 border-t border-subtle pt-5">
            <button className="action action-primary">{event ? "Salvar alterações" : "Salvar evento"}</button>
            {event && (confirm ? <>
              <button type="button" className="action text-warn" onClick={() => remove.mutate(undefined, { onSuccess: onClose })}>
                Confirmar exclusão
              </button>
              <button type="button" className="text-action" onClick={() => setConfirm(false)}>Cancelar</button>
            </> : <button type="button" className="text-action" onClick={() => setConfirm(true)}>Excluir evento</button>)}
          </div>
        </fieldset>
        {error ? <p className="mt-3" role="alert">{error}</p>
          : (create.isError || update.isError || remove.isError) &&
            <p className="mt-3" role="alert">Não foi possível {remove.isError ? "excluir" : "salvar"} o evento. Tente novamente.</p>}
      </form>
    </Modal>
  );
}
