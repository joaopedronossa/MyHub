import { Choices } from "@/components/Choices";
import { useMediaNow } from "@/lib/queryKeys";
import { MediaCard } from "./MediaCard";
import { useUIStore } from "@/stores/uiStore";

const kinds = ["book", "series", "movie", "music"] as const;
const singular = { book: "Livro", series: "Série", movie: "Filme", music: "Música" };
const plural = { ...singular, book: "Livros", series: "Séries", movie: "Filmes" };

const empty = {
  book: "Nenhum livro em leitura.",
  series: "Nenhuma série em andamento.",
  movie: "Nenhum filme registrado.",
  music: "Nenhuma música recente.",
} as const;

function MediaNow({ kind }: { kind: typeof kinds[number] }) {
  const summary = useMediaNow();
  if (kind !== "music" && summary.isPending) return <p className="mt-5">Carregando mídia…</p>;
  if (kind !== "music" && summary.isError) return <p className="mt-5">Mídia indisponível no momento.</p>;
  const item = kind === "music" ? null : summary.data?.[kind];
  return item ? <MediaCard key={item.id} item={item} /> : <p className="mt-5">{empty[kind]}</p>;
}

export function MediaPicker({ compact = false }: { compact?: boolean }) {
  const media = useUIStore((state) => state.media);
  const setMedia = useUIStore((state) => state.setMedia);
  return (
    <>
      <Choices label="Tipo de mídia" options={kinds} labels={compact ? singular : plural}
        value={media} onChange={setMedia} />
      {compact && <div aria-live="polite"><MediaNow kind={media} /></div>}
    </>
  );
}
