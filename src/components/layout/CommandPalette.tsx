import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { X } from "lucide-react";
import {
  invalidateAll, invalidateData, queryKeys, useGoogleCalendarStatus, useSpotifyStatus,
  useSteamStatus, useTursoStatus, useXboxStatus, type Entity,
} from "@/lib/queryKeys";
import {
  googleCalendarSync, searchLocal, showQuickCapture, spotifySyncRecent, steamSync, tursoSync, xboxSync,
} from "@/lib/tauri";
import { useFocusStore } from "@/stores/focusStore";
import { useUIStore } from "@/stores/uiStore";

type Option = {
  id: string;
  title: string;
  label: "Ação" | "Tarefa" | "Nota";
  detail?: string | null;
  run: () => void;
};

const normalize = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function useActions(input: string, notify: (message: string) => void) {
  const client = useQueryClient();
  const google = useGoogleCalendarStatus();
  const spotify = useSpotifyStatus();
  const steam = useSteamStatus();
  const xbox = useXboxStatus();
  const turso = useTursoStatus();
  const { navigate, setMedia, setSweepModalOpen } = useUIStore.getState();
  const actions: Option[] = [];
  const terms = normalize(input).split(/\s+/);
  function add(title: string, aliases: string, run: () => void) {
    const text = normalize(title + " " + aliases);
    if (terms.every((term) => text.includes(term))) {
      actions.push({ id: "action-" + normalize(title).replace(/\W+/g, "-"), title, label: "Ação", run });
    }
  }

  function sync(service: string, request: () => Promise<unknown>, entity?: Entity) {
    add("Sincronizar " + service, "atualizar sync", async () => {
      notify(`Sincronizando com ${service}…`);
      try {
        await request();
        if (entity) await invalidateData(client, entity);
        else await invalidateAll(client);
        notify(`Sincronização com ${service} concluída.`);
      } catch {
        notify(`Não foi possível sincronizar com ${service} agora. Tente novamente mais tarde.`);
      }
    });
  }

  add("Ir para Início", "painel hoje dashboard", () => navigate("inicio"));
  add("Ir para Tarefas", "entregas provas", () => navigate("tarefas"));
  add("Ir para Agenda", "calendário eventos", () => navigate("agenda"));
  add("Ir para Mídia", "biblioteca livros séries filmes", () => navigate("midia"));
  add("Ir para Mídia · Jogos", "games", () => { setMedia("game"); navigate("midia"); });
  add("Ir para Mídia · Música", "faixas", () => { setMedia("music"); navigate("midia"); });
  add("Ir para Brain Dump", "notas ideias", () => navigate("brain-dump"));
  add("Ir para Ajustes", "configurações preferências backup", () => navigate("ajustes"));
  add("Iniciar Modo Foco", "pomodoro temporizador", () => useFocusStore.getState().openFocus());
  add("Abrir Varredura do dia", "atrasadas reagendar", () => setSweepModalOpen(true));
  add("Abrir Captura Rápida", "anotar criar", async () => {
    try {
      await showQuickCapture();
    } catch {
      notify("Não foi possível abrir a captura rápida agora.");
    }
  });
  if (google.data?.connected) sync("Google Calendar", googleCalendarSync, "calendar");
  if (spotify.data?.connected) sync("Spotify", spotifySyncRecent, "spotify");
  if (steam.data?.connected) sync("Steam", steamSync, "games");
  if (xbox.data?.connected) sync("Xbox", xboxSync, "games");
  if (turso.data?.configured) sync("Turso", tursoSync);
  return actions;
}

export function CommandPalette({ onNotice }: { onNotice: (message: string) => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const setSearchOpen = useUIStore((state) => state.setSearchOpen);
  const [input, setInput] = useState("");
  const [query, setQuery] = useState("");
  const [selection, setSelection] = useState("");
  const term = input.trim();
  const actions = useActions(term, onNotice);
  const ready = !!term && term === query;
  const results = useQuery({
    queryKey: [...queryKeys.search, query], queryFn: () => searchLocal(query),
    enabled: ready, networkMode: "always", gcTime: 0,
  });

  const local: Option[] = (ready ? results.data ?? [] : []).map((item) => {
    const task = item.entityType === "task";
    return {
      id: item.entityType + "-" + item.entityId, label: task ? "Tarefa" : "Nota",
      title: item.title ?? item.body ?? "", detail: task ? [item.subject, item.body].filter(Boolean).join(" · ") : null,
      run: () => task ? useUIStore.getState().openTask(item.entityId) : useUIStore.getState().highlightNote(item.entityId),
    };
  });
  const options = [...actions, ...local];
  const index = Math.max(0, options.findIndex((option) => option.id === selection));
  const active = options[index];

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
    const timer = window.setTimeout(() => setQuery(term), 150);
    return () => window.clearTimeout(timer);
  }, [term]);

  useLayoutEffect(() => {
    dialog.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest" });
  }, [active?.id, term]);

  function execute(option: Option) {
    setSearchOpen(false);
    option.run();
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || !active) return;
    if (event.key === "Enter") {
      event.preventDefault();
      execute(active);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      setSelection(options[(index + step + options.length) % options.length].id);
    }
  }

  function group(name: string, entries: Option[]) {
    if (!entries.length) return null;
    return (
      <div role="group" aria-label={name} className="py-2">
        <p className="px-3 py-2 text-xs font-semibold">{name}</p>
        {entries.map((option) => (
          <div key={option.id} id={option.id} role="option" aria-selected={option === active}
            className="flex cursor-pointer items-center gap-4 rounded-xl px-3 py-2 hover:bg-elevated/60 aria-selected:bg-elevated"
            onClick={() => execute(option)}>
            <div className="min-w-0 flex-1">
              <span className="line-clamp-2 wrap-anywhere font-medium">{option.title}</span>
              {option.detail && <p className="truncate text-xs">{option.detail}</p>}
            </div>
            <span className="text-xs text-secondary">{option.label}</span>
          </div>
        ))}
      </div>
    );
  }

  return (
    <dialog ref={dialog} aria-label="Paleta de comandos" onCancel={() => setSearchOpen(false)}
      onClick={(event) => { if (event.target === event.currentTarget) setSearchOpen(false); }}
      className="panel fixed inset-x-0 top-[12vh] mx-auto w-[580px] max-w-[92vw] p-0 text-primary backdrop:bg-black/65">
      <div className="flex items-center gap-3 border-b border-subtle p-4">
        <input role="combobox" aria-label="Buscar tarefas, notas e ações" aria-autocomplete="list"
          aria-controls="command-options" aria-expanded="true" aria-activedescendant={active?.id}
          placeholder="Buscar tarefas, notas e ações…" className="min-w-0 flex-1 rounded-lg p-2 text-base"
          value={input} onChange={(event) => { setInput(event.target.value); setSelection(""); }}
          onKeyDown={onKeyDown} autoComplete="off" />
        <button className="icon-button" aria-label="Fechar busca" onClick={() => setSearchOpen(false)}>
          <X size={18} />
        </button>
      </div>
      <div role="listbox" aria-label="Comandos e resultados" id="command-options" className="max-h-[60vh] overflow-y-auto px-3">
        {group("Ações rápidas", actions)}
        {group("Resultados locais", local)}
      </div>
      {term && <div role="status" className="px-6 pb-4 pt-2 text-secondary empty:hidden">
        {!ready || results.isPending ? "Buscando…"
          : results.isError ? "A busca local está indisponível agora. Tente novamente em instantes."
          : !options.length ? "Nenhuma tarefa, nota ou ação encontrada." : null}
      </div>}
    </dialog>
  );
}
