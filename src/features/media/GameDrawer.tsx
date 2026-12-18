import { useState, type FormEvent } from "react";
import { Modal } from "@/components/Modal";
import { useDataMutation } from "@/lib/queryKeys";
import {
  createGame, deleteGame, updateGame,
  type GameItem, type MediaStatus, type UpdateGameInput,
} from "@/lib/tauri";

export const gameStatusLabels: Record<MediaStatus, string> = {
  active: "Jogando",
  queue: "Quero jogar",
  paused: "Pausado",
  done: "Zerado",
};

export const gameStatuses: MediaStatus[] = ["active", "queue", "paused", "done"];

interface GameDrawerProps {
  item?: GameItem;
  onClose: () => void;
  onSaved: (item: GameItem) => void;
}

export function GameDrawer({ item, onClose, onSaved }: GameDrawerProps) {
  const [confirming, setConfirming] = useState(false);
  const save = useDataMutation((input: UpdateGameInput & { title: string }) =>
    item ? updateGame(item.id, input) : createGame(input), "games");
  const remove = useDataMutation(deleteGame, "games");
  const busy = save.isPending || remove.isPending;
  const playedDay = item?.lastPlayedAt?.slice(0, 10) ?? "";
  const defaultHours = item && item.playtimeMinutes > 0
    ? Number((item.playtimeMinutes / 60).toFixed(1))
    : "";

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || confirming) return;
    const data = new FormData(event.currentTarget);
    const text = (name: string) => String(data.get(name) ?? "").trim();
    const num = (name: string) => {
      const raw = text(name).replace(",", ".");
      return raw ? Number(raw) : null;
    };
    const hours = num("playtimeHours");
    const playtimeMinutes = hours != null && Number.isFinite(hours) && hours >= 0
      ? Math.round(hours * 60)
      : 0;
    const day = text("lastPlayedAt");
    const input = {
      title: text("title"),
      platform: text("platform") || null,
      status: text("status") as MediaStatus,
      playtimeMinutes,
      rating: num("rating"),
      lastPlayedAt: day === playedDay ? item?.lastPlayedAt ?? null : day ? day + "T12:00:00Z" : null,
      coverUrl: text("coverUrl") || null,
    };
    save.mutate(input, { onSuccess: onSaved });
  }

  return (
    <Modal drawer title={item ? "Editar jogo" : "Adicionar jogo"} onClose={onClose}>
      <form className="grid gap-4" onSubmit={submit}>
        <label className="field">Título
          <input className="entry" name="title" data-initial-focus required pattern=".*\S.*" defaultValue={item?.title} />
        </label>
        <div className="grid grid-cols-2 gap-3">
          <label className="field">Plataforma
            <input className="entry" name="platform" placeholder="Steam, Xbox, PC…" defaultValue={item?.platform ?? ""} />
          </label>
          <label className="field">Status
            <select className="entry" name="status" defaultValue={item?.status ?? "active"}>
              {gameStatuses.map((status) => (
                <option key={status} value={status}>{gameStatusLabels[status]}</option>
              ))}
            </select>
          </label>
          <label className="field">Tempo jogado (horas)
            <input className="entry font-mono tabular-nums" name="playtimeHours" type="number"
              min={0} step="any" defaultValue={defaultHours} />
          </label>
          <label className="field">Nota (0 a 5)
            <input className="entry font-mono tabular-nums" name="rating" type="number"
              min={0} max={5} step="any" defaultValue={item?.rating ?? ""} />
          </label>
          <label className="field col-span-2">Jogado em
            <input className="entry font-mono tabular-nums" type="date" name="lastPlayedAt" defaultValue={playedDay} />
          </label>
        </div>
        <label className="field">URL da capa
          <input className="entry" name="coverUrl" type="url" placeholder="https://" defaultValue={item?.coverUrl ?? ""} />
        </label>
        {item && item.source !== "manual" && (
          <p className="text-xs">Alterações de status e nota são preservadas nas próximas sincronizações.</p>
        )}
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
