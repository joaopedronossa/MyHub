import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { useDataMutation } from "@/lib/queryKeys";
import { createMedia, searchBooks, searchSeries, type MediaItem } from "@/lib/tauri";
import { MediaCover } from "./MediaCover";
import { statusLabels } from "./labels";

type CatalogKind = "book" | "series";

async function search(kind: CatalogKind, query: string) {
  if (kind === "series") return (await searchSeries(query)).map((hit) => ({ ...hit, progressTotal: null }));
  return (await searchBooks(query)).map(({ author, pages, ...hit }) => ({
    ...hit, creator: author, progressTotal: pages,
  }));
}

export function CatalogSearch({ kind, items, onAdded }: {
  kind: CatalogKind; items: MediaItem[]; onAdded: (item: MediaItem) => void;
}) {
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<"active" | "queue">("active");
  const catalog = useMutation({ mutationFn: (term: string) => search(kind, term), networkMode: "always" });
  const add = useDataMutation(createMedia, "media");
  const label = kind === "book" ? "Buscar livros na Open Library" : "Buscar séries no TVMaze";
  const existing = new Set(items.map((item) => item.externalId));
  return (
    <div>
      <form className="flex gap-2" role="search" aria-label={label} onSubmit={(event) => {
        event.preventDefault();
        if (query.trim() && !catalog.isPending) {
          if (add.isError) add.reset();
          catalog.mutate(query.trim());
        }
      }}>
        <input type="search" className="entry h-10 min-w-0 flex-1" aria-label={label} placeholder={label}
          value={query} onChange={(event) => { setQuery(event.target.value); catalog.reset(); }} />
        <button className="action action-primary" disabled={!query.trim() || catalog.isPending}>
          {catalog.isPending ? "Buscando…" : "Buscar"}
        </button>
      </form>
      {catalog.isError && <p role="alert" className="mt-3">Busca indisponível. Você pode adicionar manualmente.</p>}
      {catalog.data?.length === 0 && <p role="status" className="mt-3">Nenhum resultado encontrado. Você pode adicionar manualmente.</p>}
      {!!catalog.data?.length && <>
        <div className="my-3 flex items-center justify-between gap-2">
          <label className="flex items-center gap-2 text-[13px] text-secondary">Adicionar como
            <select className="rounded-lg border border-subtle bg-elevated px-2 py-1.5 text-primary" value={status}
              onChange={(event) => setStatus(event.target.value === "active" ? "active" : "queue")}>
              <option value="active">{statusLabels[kind].active}</option>
              <option value="queue">{statusLabels[kind].queue}</option>
            </select>
          </label>
          <button className="text-action" onClick={() => { catalog.reset(); setQuery(""); }}>Fechar resultados</button>
        </div>
        <ul className="max-h-80 divide-y divide-subtle overflow-y-auto" aria-label="Resultados da busca">
          {catalog.data.map((hit) => (
            <li key={hit.externalId} className="flex items-center gap-3 py-3 pr-2">
              <MediaCover {...hit} compact />
              <div className="min-w-0 flex-1">
                <h3 className="font-semibold wrap-anywhere">{hit.title}</h3>
                <p className="truncate text-[13px]">{hit.creator}</p>
                <p className="font-mono text-xs tabular-nums">
                  {[hit.year, hit.progressTotal && `${hit.progressTotal} pág`].filter(Boolean).join(" · ")}
                </p>
              </div>
              {existing.has(hit.externalId)
                ? <span className="text-xs text-ok">Já na biblioteca</span>
                : <button className="action" disabled={add.isPending}
                    onClick={() => add.mutate({ kind, status, ...hit }, { onSuccess: onAdded })}>Adicionar</button>}
            </li>
          ))}
        </ul>
        {add.isError && <p role="alert" className="mt-2">
          {String(add.error).includes("já está na sua biblioteca") ? "Este item já está na sua biblioteca." : "Não foi possível adicionar. Tente novamente."}
        </p>}
      </>}
    </div>
  );
}
