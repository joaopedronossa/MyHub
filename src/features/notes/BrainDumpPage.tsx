import { useEffect, useRef, useState } from "react";
import { Search } from "lucide-react";
import { formatDateTime } from "@/lib/dates";
import { useDataMutation, useNotes } from "@/lib/queryKeys";
import { createNote, deleteNote, promoteNoteToTask, updateNote, type Note, type UpdateNoteInput } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";

function Composer() {
  const [content, setContent] = useState("");
  const ref = useRef<HTMLTextAreaElement>(null);
  const create = useDataMutation(createNote, "notes");
  const save = () => {
    if (!content.trim() || create.isPending) return;
    create.mutate({ content: content.trim() }, { onSuccess: () => {
      setContent("");
      ref.current?.focus();
    } });
  };
  return (
    <div className="panel">
      <textarea className="entry min-h-24 resize-y" autoFocus ref={ref} aria-label="Nova nota"
        placeholder="Tirar da cabeça..." value={content} readOnly={create.isPending}
        onChange={(event) => setContent(event.target.value)} aria-keyshortcuts="Control+Enter"
        onKeyDown={(event) => {
          if (event.ctrlKey && event.key === "Enter") {
            event.preventDefault();
            save();
          }
        }} />
      <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
        <p className="text-xs"><kbd>Ctrl+Enter</kbd> para salvar</p>
        {create.isError && <p role="alert">Não foi possível salvar. Seu texto continua aqui.</p>}
        {create.isSuccess && !content && <p role="status" className="text-xs text-ok">Nota salva.</p>}
        <button className="action action-primary" onClick={save} disabled={!content.trim() || create.isPending}>Salvar nota</button>
      </div>
    </div>
  );
}

function NoteEntry({ note, highlighted }: { note: Note; highlighted: boolean }) {
  const [draft, setDraft] = useState<string | null>(null);
  const article = useRef<HTMLElement>(null);
  const openTask = useUIStore((state) => state.openTask);
  const change = useDataMutation((input: UpdateNoteInput) => updateNote(note.id, input), "notes");
  const promote = useDataMutation(() => promoteNoteToTask(note.id), "tasks", "notes");
  const remove = useDataMutation(() => deleteNote(note.id), "notes");
  const busy = change.isPending || promote.isPending || remove.isPending;
  const save = () => {
    if (draft?.trim() && !busy) change.mutate({ content: draft.trim() }, { onSuccess: () => setDraft(null) });
  };

  useEffect(() => {
    if (!highlighted) return;
    article.current?.focus({ preventScroll: true });
    article.current?.scrollIntoView?.({ block: "center" });
  }, [highlighted]);

  return (
    <article ref={article} tabIndex={-1} aria-label={note.content.slice(0, 80)}
      className={`rounded-2xl border p-5 ${highlighted ? "border-focus bg-focus/8" : "border-subtle bg-surface"}`}>
      <div className="mb-3 flex flex-wrap items-center gap-3 text-xs text-secondary">
        <time dateTime={note.createdAt}>{formatDateTime(note.createdAt)}</time>
        {note.pinned && <span className="text-warn">Fixada</span>}
        {note.archived && <span>Arquivada</span>}
        {note.promotedTaskId && (
          <button className="inline-flex items-center gap-1 text-ok hover:underline" onClick={() => openTask(note.promotedTaskId!)}>
            Promovida
          </button>
        )}
      </div>
      {draft === null ? (
        <>
          <p className="whitespace-pre-wrap wrap-anywhere text-primary">{note.content}</p>
          <fieldset className="mt-3 -ml-2 flex flex-wrap gap-1" disabled={busy}>
            <button className="text-action" onClick={() => change.mutate({ pinned: !note.pinned })}>
              {note.pinned ? "Desafixar" : "Fixar"}
            </button>
            {!note.promotedTaskId && <button className="text-action" onClick={() => promote.mutate()}>
              Promover para tarefa
            </button>}
            <button className="text-action" onClick={() => setDraft(note.content)}>Editar</button>
            <button className="text-action" onClick={() => change.mutate({ archived: !note.archived })}>
              {note.archived ? "Restaurar" : "Arquivar"}
            </button>
            <button className="text-action" onClick={() => remove.mutate()}>Excluir</button>
          </fieldset>
        </>
      ) : (
        <>
          <textarea className="entry min-h-24" aria-label="Editar nota" autoFocus readOnly={busy} value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.ctrlKey && event.key === "Enter") { event.preventDefault(); save(); }
              if (event.key === "Escape") setDraft(null);
            }} />
          <div className="mt-2 flex gap-2">
            <button className="action" disabled={busy || !draft.trim()} onClick={save}>Salvar alterações</button>
            <button className="text-action" disabled={busy} onClick={() => setDraft(null)}>Cancelar</button>
          </div>
        </>
      )}
      {(change.isError || promote.isError || remove.isError) && <p role="alert">Não foi possível alterar a nota. Tente novamente.</p>}
    </article>
  );
}

export function BrainDumpPage() {
  const highlighted = useUIStore((state) => state.highlightedNoteId);
  const clearHighlight = useUIStore((state) => state.clearHighlight);
  const [input, setInput] = useState("");
  const [search, setSearch] = useState("");
  const [includeArchived, setIncludeArchived] = useState(false);

  useEffect(() => {
    const timer = window.setTimeout(() => setSearch(input.trim()), 150);
    return () => window.clearTimeout(timer);
  }, [input]);

  useEffect(() => {
    if (highlighted) {
      setInput("");
      setSearch("");
    }
  }, [highlighted]);

  const list = useNotes({ search: highlighted ? "" : search, includeArchived: !!highlighted || includeArchived });
  const targetArchived = highlighted && list.data?.some((note) => note.id === highlighted && note.archived);
  const showArchived = includeArchived || !!targetArchived;
  const visible = list.data?.filter((note) => showArchived || !note.archived);
  return (
    <div className="mx-auto max-w-3xl">
      <h1 className="page-heading">Brain Dump</h1>
      <Composer />
      <div className="my-5 flex flex-wrap items-center justify-between gap-4">
        <label className="flex min-w-48 flex-1 items-center gap-2 rounded-xl border border-subtle bg-surface px-4 text-secondary">
          <Search size={16} />
          <input className="w-full rounded-lg p-2 text-primary" type="search" aria-label="Buscar notas"
            placeholder="Buscar notas..." value={input} onChange={(event) => {
              clearHighlight();
              setInput(event.target.value);
            }} />
        </label>
        <label className="flex items-center gap-2 text-[13px] text-secondary">
          <input type="checkbox" checked={showArchived} onChange={(event) => {
            clearHighlight();
            setIncludeArchived(event.target.checked);
          }} />Mostrar arquivadas
        </label>
      </div>
      <div className="space-y-3">
        {list.isPending ? <p>Carregando notas…</p>
          : list.isError ? <p role="alert">Não foi possível carregar as notas.</p>
          : visible?.length ? visible.map((note) => (
            <NoteEntry key={note.id} note={note} highlighted={note.id === highlighted} />
          )) : <p>{search ? "Nenhuma nota encontrada." : "Suas notas aparecerão aqui."}</p>}
      </div>
    </div>
  );
}
