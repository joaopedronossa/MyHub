import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Search, X } from "lucide-react";
import { searchLocal } from "@/lib/tauri";
import { queryKeys } from "@/lib/queryKeys";
import { useUIStore } from "@/stores/uiStore";

export function QuickSearchDialog() {
  const dialog = useRef<HTMLDialogElement>(null);
  const setSearchOpen = useUIStore((state) => state.setSearchOpen);
  const openTask = useUIStore((state) => state.openTask);
  const highlightNote = useUIStore((state) => state.highlightNote);
  const [input, setInput] = useState("");
  const [query, setQuery] = useState("");
  const results = useQuery({
    queryKey: [...queryKeys.search, query],
    queryFn: () => searchLocal(query),
    enabled: query !== "",
    gcTime: 0,
  });

  useLayoutEffect(() => {
    const element = dialog.current!;
    const previous = document.activeElement;
    element.showModal();
    element.querySelector("input")?.focus();
    return () => {
      element.close();
      if (previous instanceof HTMLElement) previous.focus();
    };
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(input.trim()), 150);
    return () => window.clearTimeout(timer);
  }, [input]);

  return (
    <dialog ref={dialog} aria-label="Busca local" onCancel={() => setSearchOpen(false)}
      className="panel fixed inset-0 m-auto max-h-[75vh] w-[560px] max-w-[92vw] text-primary backdrop:bg-black/65">
      <div className="flex items-center gap-3">
        <Search size={19} className="text-secondary" />
        <input type="search" aria-label="Buscar tarefas e notas" placeholder="Buscar tarefas e notas…"
          className="min-w-0 flex-1 rounded-lg p-2 text-base" value={input}
          onChange={(event) => setInput(event.target.value)} />
        <button className="icon-button" aria-label="Fechar busca" onClick={() => setSearchOpen(false)}>
          <X size={18} />
        </button>
      </div>
      <div aria-live="polite" className="mt-4 border-t border-subtle pt-4">
        {!input.trim() ? <p>Digite uma palavra para buscar neste dispositivo.</p>
          : input.trim() !== query || results.isPending ? <p>Buscando…</p>
          : results.isError ? <p>A busca está indisponível agora. Tente de novo em instantes.</p>
          : !results.data.length ? <p>Nenhuma tarefa ou nota encontrada.</p>
          : (
            <ul className="divide-y divide-subtle">
              {results.data.map((item) => (
                <li key={item.entityType + item.entityId} className="py-2 wrap-anywhere">
                  <button className="block w-full rounded-xl p-3 text-left hover:bg-elevated"
                    onClick={() => item.entityType === "task" ? openTask(item.entityId) : highlightNote(item.entityId)}>
                    <span className="text-xs text-focus">
                      {item.entityType === "task" ? "Tarefa" : "Nota"}{item.subject && ` · ${item.subject}`}
                    </span>{" "}
                    {item.title && <span className="block font-semibold">{item.title}</span>}{" "}
                    {item.body && <span className="line-clamp-3 whitespace-pre-wrap text-secondary">{item.body}</span>}
                  </button>
                </li>
              ))}
            </ul>
          )}
      </div>
    </dialog>
  );
}
