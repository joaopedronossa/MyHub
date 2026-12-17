import { useEffect, useEffectEvent, useRef, useState, type FormEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { contexts, kinds, priorities } from "@/features/tasks/labels";
import { hideQuickCapture, isTauriRuntime, quickCaptureSubmit, type QuickCaptureInput } from "@/lib/tauri";
import { parseQuickTask } from "./parseQuickTask";

const modes = [
  { id: "task", label: "Tarefa", placeholder: "O que você quer fazer?" },
  { id: "note", label: "Nota", placeholder: "Tirar da cabeça..." },
  { id: "event", label: "Evento", placeholder: "Qual é o compromisso?" },
] as const;
type Mode = QuickCaptureInput["mode"];

function TaskPreview({ task }: { task: ReturnType<typeof parseQuickTask> }) {
  const { context, priority, kind, subject } = task;
  if (!context && !priority && !kind && !subject) return <>Dica: @faculdade · !alta · #disciplina · /entrega</>;
  return (
    <div className="flex min-w-0 gap-2 font-medium *:rounded-lg *:bg-elevated *:px-2.5 *:py-1">
      {context && <span className="text-focus">{contexts[context]}</span>}
      {priority && <span className={priority === "alta" ? "text-warn" : ""}>{priorities[priority]}</span>}
      {subject && <span className="truncate" title={subject}>#{subject}</span>}
      {kind && <span className="text-primary">{kinds[kind]}</span>}
    </div>
  );
}

export function QuickCaptureApp() {
  const [mode, setMode] = useState<Mode>("task");
  const [text, setText] = useState("");
  const [message, setMessage] = useState("");
  const [saving, setSaving] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const task = mode === "task" ? parseQuickTask(text) : null;
  const current = modes.find((item) => item.id === mode)!;

  function select(id: Mode) {
    if (saving) return;
    setMode(id);
    setMessage("");
    input.current?.focus();
  }

  async function hide(saved: boolean) {
    setMessage("");
    try {
      await hideQuickCapture();
      if (saved && !isTauriRuntime()) setMessage("Salvo.");
    } catch {
      setMessage(saved ? "Salvo. Use Esc para tentar fechar novamente." : "Tente fechar novamente com Esc.");
    }
  }

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (event.isComposing) return;
    if (event.key === "Escape") {
      event.preventDefault();
      void hide(false);
    } else if (event.altKey && !event.ctrlKey && /^[123]$/.test(event.key)) {
      event.preventDefault();
      select(modes[Number(event.key) - 1].id);
    }
  });

  useEffect(() => {
    const focus = () => input.current?.focus();
    const keydown = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("focus", focus);
    window.addEventListener("keydown", keydown);
    const listener = isTauriRuntime()
      ? listen("myhub://quick-capture-opened", focus).catch(() => undefined)
      : undefined;
    return () => {
      window.removeEventListener("focus", focus);
      window.removeEventListener("keydown", keydown);
      void listener?.then((unlisten) => unlisten?.());
    };
  }, []);

  useEffect(() => {
    if (message !== "Salvo.") return;
    const timeout = window.setTimeout(() => setMessage(""), 1800);
    return () => window.clearTimeout(timeout);
  }, [message]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (saving) return;
    if (!(task ? task.title : text.trim())) {
      setMessage(mode === "note" ? "Escreva algo para salvar a nota." : "Inclua um título para salvar.");
      input.current?.focus();
      return;
    }
    setSaving(true);
    try {
      await quickCaptureSubmit({ mode, text });
      setText("");
      await hide(true);
    } catch {
      setMessage("Não foi possível salvar. Seu texto continua aqui.");
      input.current?.focus();
    } finally {
      setSaving(false);
    }
  }

  return (
    <main aria-label="Captura rápida"
      className="flex h-screen w-screen flex-col justify-center gap-5 overflow-hidden border border-strong bg-surface px-6">
      <header className="flex items-center justify-between">
        <div className="choices" role="group" aria-label="Tipo de captura">
          {modes.map(({ id, label }, index) => (
            <button key={id} aria-pressed={id === mode} aria-keyshortcuts={`Alt+${index + 1}`}
              title={`Alt+${index + 1}`} disabled={saving} onClick={() => select(id)}>
              {label}
            </button>
          ))}
        </div>
        <button className="text-action" onClick={() => void hide(false)}><kbd>Esc</kbd> para fechar</button>
      </header>
      <form onSubmit={submit} className="relative">
        <input ref={input} autoFocus autoComplete="off" aria-label={current.label} placeholder={current.placeholder}
          className="entry h-16 pr-28 text-lg" value={text} readOnly={saving}
          onChange={(event) => { setText(event.target.value); setMessage(""); }} />
        <button className="action action-primary absolute top-3 right-3" disabled={saving}>
          Salvar
        </button>
      </form>
      <div className="flex h-8 items-center text-[13px] text-secondary">
        {message ? <span role="status" className={message === "Salvo." ? "text-ok" : "text-warn"}>{message}</span>
          : task ? <TaskPreview task={task} />
          : mode === "note" ? "Salva direto no Brain Dump · Enter para enviar"
          : "Cria bloco local na próxima hora cheia (1h) · Enter para enviar"}
      </div>
    </main>
  );
}
