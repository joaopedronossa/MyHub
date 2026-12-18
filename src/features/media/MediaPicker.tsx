import { useEffect, useRef } from "react";
import { Choices } from "@/components/Choices";
import { useMediaNow } from "@/lib/queryKeys";
import { GameNow } from "./GamesSection";
import { MediaCard } from "./MediaCard";
import { MusicNow } from "./MusicSection";
import { useLiveActivity, type LiveActivityKind } from "./useLiveActivity";
import { useUIStore } from "@/stores/uiStore";

const kinds = ["book", "series", "movie", "game", "music"] as const;
const singular = { book: "Livro", series: "Série", movie: "Filme", game: "Jogo", music: "Música" };
const plural = { ...singular, book: "Livros", series: "Séries", movie: "Filmes", game: "Jogos" };

const empty = {
  book: "Nenhum livro em leitura.",
  series: "Nenhuma série em andamento.",
  movie: "Nenhum filme registrado.",
} as const;

function MediaNow({ kind }: { kind: keyof typeof empty }) {
  const summary = useMediaNow();
  if (summary.isPending) return <p className="mt-5">Carregando mídia…</p>;
  if (summary.isError) return <p className="mt-5">Mídia indisponível no momento.</p>;
  const item = summary.data[kind];
  return item ? <MediaCard key={item.id} item={item} /> : <p className="mt-5">{empty[kind]}</p>;
}

export function MediaPicker({ compact = false }: { compact?: boolean }) {
  const media = useUIStore((state) => state.media);
  const setMedia = useUIStore((state) => state.setMedia);
  const { liveKind } = useLiveActivity(false);
  const lastLiveKind = useRef<LiveActivityKind>(null);

  useEffect(() => {
    if (!compact) return;
    if (liveKind && liveKind !== lastLiveKind.current) {
      lastLiveKind.current = liveKind;
      setMedia(liveKind);
    } else if (!liveKind) {
      lastLiveKind.current = null;
    }
  }, [compact, liveKind, setMedia]);

  return (
    <>
      <Choices label="Tipo de mídia" options={kinds} labels={compact ? singular : plural}
        value={media} onChange={setMedia} />
      {compact && (
        <div aria-live="polite">
          {media === "music" ? <MusicNow /> : media === "game" ? <GameNow /> : <MediaNow kind={media} />}
        </div>
      )}
    </>
  );
}
