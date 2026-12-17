import { useDataMutation } from "@/lib/queryKeys";
import { advanceMediaProgress, type AdvanceMediaInput, type MediaItem } from "@/lib/tauri";
import { statusLabels } from "./labels";
import { MediaCover } from "./MediaCover";

const watchedDate = new Intl.DateTimeFormat("pt-BR", { dateStyle: "short" });

function Progress({ item }: { item: MediaItem }) {
  const { kind, progressCurrent: current, progressTotal: total, watchedAt, rating } = item;
  const percent = total ? Math.round(current / total * 100) : 0;
  return (
    <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
      {kind === "book" && (
        <div className="w-full max-w-xs">
          {total && <div className="mb-1.5 h-1 overflow-hidden rounded-full bg-elevated">
            <div className="h-full rounded-full bg-focus" style={{ width: Math.min(percent, 100) + "%" }} />
          </div>}
          <span className="font-mono tabular-nums">{total ? `${current} / ${total} · ${percent}%` : `${current} pág`}</span>
        </div>
      )}
      {kind === "series" && <span className="font-mono tabular-nums">
        T{item.seasonCurrent ?? 1} · E{String(current).padStart(2, "0")}
      </span>}
      {rating != null && <span className="font-mono text-warn tabular-nums">{rating.toLocaleString("pt-BR")} / 5</span>}
      {kind === "movie" && watchedAt && <time dateTime={watchedAt}>{watchedDate.format(new Date(watchedAt))}</time>}
      {kind === "movie" && item.rewatch && <span className="text-secondary">Rewatch</span>}
    </div>
  );
}

export function MediaCard({ item, onEdit }: { item: MediaItem; onEdit?: () => void }) {
  const compact = !onEdit;
  const { kind, creator, title, year } = item;
  const advance = useDataMutation((input: AdvanceMediaInput) => advanceMediaProgress(item.id, input), "media");
  return (
    <article aria-label={title} className={`flex min-w-0 gap-4 ${compact ? "mt-4" : "panel"}`}>
      <MediaCover {...item} compact={compact} />
      <div className="min-w-0 flex-1">
        {!compact && <div className="mb-1.5 flex flex-wrap items-center gap-2 text-xs">
          <span className={item.status === "active" ? "text-ok" : "text-secondary"}>{statusLabels[kind][item.status]}</span>
          {kind === "movie" && <span className="rounded-md bg-elevated px-2 py-0.5 text-secondary">
            {item.source === "letterboxd" ? "Letterboxd" : "Manual"}
          </span>}
        </div>}
        <h3 title={title} className="line-clamp-2 font-semibold wrap-anywhere">{title}</h3>
        {(creator || year != null) && <p className="mt-0.5 truncate text-[13px]">
          {creator}{creator && year != null && " · "}{year != null && <span className="font-mono tabular-nums">{year}</span>}
        </p>}
        <Progress item={item} />
        {(!compact || kind !== "movie") && <div className="mt-2 flex flex-wrap items-center gap-1">
          {kind !== "movie" && <>
            <button className="text-action bg-focus/10 font-mono text-focus tabular-nums" disabled={advance.isPending}
              onClick={() => advance.mutate(kind === "book" ? { deltaPages: 10 } : { deltaEpisodes: 1 })}>
              {kind === "book" ? "+10 pág" : "+1 ep"}
            </button>
            {!compact && <button className="text-action" disabled={advance.isPending}
              onClick={() => advance.mutate(kind === "book" ? { deltaPages: 25 } : { nextSeason: true })}>
              {kind === "book" ? <span className="font-mono tabular-nums">+25 pág</span> : "Próx. temp"}
            </button>}
          </>}
          {onEdit && <button className="text-action ml-auto" disabled={advance.isPending} onClick={onEdit}>Editar</button>}
        </div>}
        {advance.isError && <p className="mt-1 text-xs" role="alert">Não foi possível atualizar o progresso.</p>}
      </div>
    </article>
  );
}
