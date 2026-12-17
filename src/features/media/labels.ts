import type { MediaKind, MediaStatus } from "@/lib/tauri";

export const kindName = { book: "livro", series: "série", movie: "filme" };
export const statusLabels = {
  book: { active: "Lendo", queue: "Quero ler", paused: "Pausado", done: "Lido" },
  series: { active: "Assistindo", queue: "Quero ver", paused: "Pausada", done: "Finalizada" },
  movie: { active: "Assistindo", queue: "Quero ver", paused: "Pausado", done: "Assistido" },
};
export const statuses: Record<MediaKind, MediaStatus[]> = {
  book: ["active", "queue", "paused", "done"],
  series: ["active", "queue", "paused", "done"],
  movie: ["done", "queue"],
};
