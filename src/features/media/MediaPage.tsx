import { useState } from "react";
import { Choices } from "@/components/Choices";
import { useMedia } from "@/lib/queryKeys";
import type { MediaItem, MediaKind, MediaStatus } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { CatalogSearch } from "./CatalogSearch";
import { LetterboxdSync } from "./LetterboxdSync";
import { MediaCard } from "./MediaCard";
import { MediaDrawer } from "./MediaDrawer";
import { MediaPicker } from "./MediaPicker";
import { statuses, statusLabels } from "./labels";

const filters = {
  book: { ...statusLabels.book, all: "Todos", paused: "Pausados", done: "Lidos" },
  series: { ...statusLabels.series, all: "Todos", paused: "Pausadas", done: "Finalizadas" },
  movie: { ...statusLabels.movie, all: "Todos", done: "Assistidos" },
};
const empty = {
  book: "Nenhum livro na biblioteca.",
  series: "Nenhuma série na biblioteca.",
  movie: "Nenhum filme registrado.",
};

function LibrarySection({ kind }: { kind: MediaKind }) {
  const library = useMedia({ kind });
  const [filter, setFilter] = useState<MediaStatus | "all">("all");
  const [drawer, setDrawer] = useState<MediaItem | "new" | null>(null);
  const items = library.data ?? [];
  const visible = filter === "all" ? items : items.filter((item) => item.status === filter);

  function reveal(item: MediaItem) {
    if (filter !== item.status) setFilter("all");
  }

  return (
    <div className="grid gap-5">
      <div className="panel flex flex-wrap items-start gap-3">
        <div className="min-w-0 flex-[1_1_28rem]">
          {kind === "movie" ? <LetterboxdSync onAddMovie={() => setDrawer("new")} />
            : <CatalogSearch kind={kind} items={items} onAdded={reveal} />}
        </div>
        {kind !== "movie" && <button className="action" onClick={() => setDrawer("new")}>Adicionar manualmente</button>}
      </div>
      <Choices<MediaStatus | "all"> label="Filtrar por status" options={["all", ...statuses[kind]]}
        labels={filters[kind]} value={filter} onChange={setFilter} />
      {library.isPending ? <p>Carregando biblioteca…</p>
        : library.isError ? <p role="alert">Não foi possível carregar a biblioteca.</p>
        : !visible.length ? <p>{items.length ? "Nenhum item neste filtro." : empty[kind]}</p>
        : <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            {visible.map((item) => <MediaCard key={item.id} item={item} onEdit={() => setDrawer(item)} />)}
          </div>}
      {drawer && <MediaDrawer kind={kind} item={drawer === "new" ? undefined : drawer}
        onClose={() => setDrawer(null)} onSaved={(item) => { reveal(item); setDrawer(null); }} />}
    </div>
  );
}

function BooksSection() { return <LibrarySection kind="book" />; }
function SeriesSection() { return <LibrarySection kind="series" />; }
function MoviesSection() { return <LibrarySection kind="movie" />; }
function MusicSection() {
  return <p className="panel">A reprodução atual e o histórico recente do Spotify chegam na Fase 4.</p>;
}

const sections = { book: BooksSection, series: SeriesSection, movie: MoviesSection, music: MusicSection };

export function MediaPage() {
  const media = useUIStore((state) => state.media);
  const Section = sections[media];
  return (
    <>
      <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
        <h1 className="page-heading mb-0">Mídia</h1>
        <MediaPicker />
      </div>
      <Section />
    </>
  );
}
