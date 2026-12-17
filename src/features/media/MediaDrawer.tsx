import { useState, type FormEvent } from "react";
import { Modal } from "@/components/Modal";
import { useDataMutation } from "@/lib/queryKeys";
import {
  createMedia, deleteMedia, updateMedia,
  type MediaItem, type MediaKind, type MediaStatus, type UpdateMediaInput,
} from "@/lib/tauri";
import { kindName, statuses, statusLabels } from "./labels";

interface DrawerProps {
  kind: MediaKind;
  item?: MediaItem;
  onClose: () => void;
  onSaved: (item: MediaItem) => void;
}

function NumberField({ label, name, value, min, max, step = 1 }: {
  label: string; name: string; value?: number | null; min?: number; max?: number; step?: number | "any";
}) {
  return (
    <label className="field">{label}
      <input className="entry font-mono tabular-nums" name={name} type="number"
        min={min} max={max} step={step} defaultValue={value ?? ""} />
    </label>
  );
}

export function MediaDrawer({ kind, item, onClose, onSaved }: DrawerProps) {
  const [confirming, setConfirming] = useState(false);
  const save = useDataMutation((input: UpdateMediaInput & { title: string }) =>
    item ? updateMedia(item.id, input) : createMedia({ kind, ...input }), "media");
  const remove = useDataMutation(deleteMedia, "media");
  const busy = save.isPending || remove.isPending;
  const movie = kind === "movie";
  const allowed = statuses[kind];
  const options = item && !allowed.includes(item.status) ? [item.status, ...allowed] : allowed;
  const watchedDay = item?.watchedAt?.slice(0, 10) ?? "";

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || confirming) return;
    const data = new FormData(event.currentTarget);
    const text = (name: string) => String(data.get(name) ?? "").trim();
    const number = (name: string) => text(name) ? Number(text(name)) : null;
    const day = text("watchedAt");
    const input = {
      title: text("title"), status: text("status") as MediaStatus, creator: text("creator") || null,
      year: number("year"), coverUrl: text("coverUrl") || null, rating: number("rating"),
      ...(movie ? {
        rewatch: data.has("rewatch"),
        watchedAt: day === watchedDay ? item?.watchedAt ?? null : day ? day + "T12:00:00Z" : null,
      } : {
        progressCurrent: number("progressCurrent") ?? 0,
        ...(kind === "series" ? { seasonCurrent: number("seasonCurrent") } : { progressTotal: number("progressTotal") }),
      }),
    };
    save.mutate(input, { onSuccess: onSaved });
  }

  return (
    <Modal drawer title={`${item ? "Editar" : "Adicionar"} ${kindName[kind]}`} onClose={onClose}>
      <form className="grid gap-4" onSubmit={submit}>
        <label className="field">Título
          <input className="entry" name="title" data-initial-focus required pattern=".*\S.*" defaultValue={item?.title} />
        </label>
        <div className="grid grid-cols-2 gap-3">
          <label className="field">{kind === "book" ? "Autor" : movie ? "Direção" : "Canal ou criador"}
            <input className="entry" name="creator" defaultValue={item?.creator ?? ""} />
          </label>
          <label className="field">Status
            <select className="entry" name="status" defaultValue={item?.status ?? allowed[0]}>
              {options.map((status) => <option key={status} value={status}>{statusLabels[kind][status]}</option>)}
            </select>
          </label>
          {kind === "series" && <NumberField label="Temporada" name="seasonCurrent" min={1} value={item ? item.seasonCurrent : 1} />}
          {!movie && <NumberField label={kind === "book" ? "Página atual" : "Episódio atual"}
            name="progressCurrent" min={0} value={item?.progressCurrent ?? 0} />}
          {kind === "book" && <NumberField label="Total de páginas" name="progressTotal" min={1} value={item?.progressTotal} />}
          <NumberField label="Ano" name="year" value={item?.year} />
          <NumberField label="Nota (0 a 5)" name="rating" min={0} max={5} step="any" value={item?.rating} />
          {movie && <>
            <label className="field">Assistido em
              <input className="entry font-mono tabular-nums" type="date" name="watchedAt" defaultValue={watchedDay} />
            </label>
            <label className="flex items-center gap-2 self-end py-3">
              <input name="rewatch" type="checkbox" defaultChecked={item?.rewatch} />Rewatch
            </label>
          </>}
        </div>
        <div className="field">
          <label htmlFor="media-cover">URL da capa</label>
          <input id="media-cover" className="entry" name="coverUrl" type="url" aria-describedby="cover-hint"
            placeholder="https://" defaultValue={item?.coverUrl ?? ""} />
          <p id="cover-hint" className="text-xs">Use um link de imagem da Open Library, do TVMaze ou do Letterboxd.</p>
        </div>
        {item?.source === "letterboxd" && <p className="text-xs">A próxima sincronização pode substituir alterações e restaurar filmes excluídos.</p>}
        {save.isError && <p role="alert">Não foi possível salvar. Confira os campos e tente novamente.</p>}
        {remove.isError && <p role="alert">Não foi possível excluir. Tente novamente.</p>}
        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-subtle pt-4">
          {confirming && item ? <>
            <p className="mr-auto">Excluir da biblioteca?</p>
            <button type="button" className="action" disabled={busy} onClick={() => setConfirming(false)}>Cancelar</button>
            <button type="button" className="action text-warn" disabled={busy}
              onClick={() => remove.mutate(item.id, { onSuccess: onClose })}>Confirmar exclusão</button>
          </> : <>
            {item && <button type="button" className="text-action mr-auto text-warn" disabled={busy}
              onClick={() => setConfirming(true)}>Excluir</button>}
            <button type="button" className="action" disabled={busy} onClick={onClose}>Cancelar</button>
            <button className="action action-primary" disabled={busy}>{busy ? "Salvando…" : "Salvar"}</button>
          </>}
        </div>
      </form>
    </Modal>
  );
}
