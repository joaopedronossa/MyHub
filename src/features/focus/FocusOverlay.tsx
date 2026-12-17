import { useEffect, useReducer, useRef } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CornerDownLeft, X } from "lucide-react";
import { Choices } from "@/components/Choices";
import { contexts } from "@/features/tasks/labels";
import { useDataMutation } from "@/lib/queryKeys";
import { createNote, listSettings, updateTask, type Task } from "@/lib/tauri";
import { durations, elapsedMs, presets, useFocusStore, type Preset } from "@/stores/focusStore";

function NextAction({ task }: { task: Task }) {
  const save = useDataMutation((nextAction: string) => updateTask(task.id, { nextAction }), "tasks");
  if (task.nextAction) {
    return (
      <div className="w-full rounded-2xl border border-focus/30 bg-focus/5 px-5 py-4 text-left">
        <div className="min-w-0">
          <h2 className="text-xs font-semibold text-focus">Próxima ação</h2>
          <div className="mt-1 text-base wrap-anywhere">{task.nextAction}</div>
        </div>
      </div>
    );
  }
  return (
    <form className="w-full" onSubmit={(event) => {
      event.preventDefault();
      const value = String(new FormData(event.currentTarget).get("action")).trim();
      if (value && !save.isPending) {
        save.mutate(value, { onSuccess: (updated) => useFocusStore.setState({ task: updated }) });
      }
    }}>
      <div className="relative">
        <input className="entry pr-24" name="action" readOnly={save.isPending} aria-label="Próxima ação"
          placeholder="Próxima ação (opcional)" />
        <button className="text-action absolute top-1/2 right-2 -translate-y-1/2" disabled={save.isPending}>
          Definir
        </button>
      </div>
      {save.isError && <p role="alert">Não foi possível salvar a próxima ação. Tente novamente.</p>}
    </form>
  );
}

function CaptureDistraction() {
  const input = useRef<HTMLInputElement>(null);
  const save = useDataMutation((content: string) => createNote({ content }), "notes");
  const { reset, isSuccess, isPending } = save;
  useEffect(() => {
    if (!isSuccess) return;
    const timeout = window.setTimeout(reset, 2500);
    return () => window.clearTimeout(timeout);
  }, [isSuccess, reset]);

  return (
    <footer className="mx-auto w-full max-w-xl px-5 pt-3 pb-4">
      <form className="relative" onSubmit={(event) => {
        event.preventDefault();
        const content = input.current!.value.trim();
        if (!content || isPending) return;
        save.mutate(content, { onSuccess: () => { input.current!.value = ""; } });
      }}>
        <input ref={input} className="entry bg-surface pr-14" readOnly={isPending} aria-label="Capturar distração"
          placeholder="Capturar distração sem sair do foco..." />
        <button className="icon-button absolute top-1/2 right-2 -translate-y-1/2" disabled={isPending}
          aria-label="Salvar no Brain Dump"><CornerDownLeft size={17} /></button>
      </form>
      <p role="status" className="mt-2 h-5 text-center text-xs">
        {isSuccess ? <span className="text-ok">Salvo no Brain Dump</span>
          : save.isError ? "Não foi possível salvar. Seu texto continua aqui." : null}
      </p>
    </footer>
  );
}

function Timer({ preset }: { preset: Preset }) {
  const client = useQueryClient();
  const { timer, finish, endBreak } = useFocusStore();
  const [, tick] = useReducer((n) => n + 1, 0);
  const resting = timer.phase === "break";
  const minutes = resting ? durations[preset].rest : durations[preset].focus;
  const duration = minutes && minutes * 60_000;
  const paused = timer.phase === "focus" && timer.started === null;
  const elapsed = elapsedMs(timer);
  const seconds = duration ? Math.max(0, Math.ceil((duration - elapsed) / 1000)) : Math.floor(elapsed / 1000);
  const clock = [Math.floor(seconds / 60), seconds % 60].map((n) => String(n).padStart(2, "0")).join(":");

  useEffect(() => {
    if (paused || (timer.phase !== "focus" && !resting)) return;
    // Recalcula a partir dos timestamps mesmo se a WebView suspender os callbacks.
    let timeout: number;
    function refresh() {
      const ms = elapsedMs(timer);
      if (duration && ms >= duration) {
        if (resting) endBreak();
        else void finish(client, "stop");
        return;
      }
      tick();
      timeout = window.setTimeout(refresh, 1000 - (ms % 1000));
    }
    refresh();
    return () => window.clearTimeout(timeout);
  }, [client, duration, endBreak, finish, paused, resting, timer]);

  return (
    <div className="w-full max-w-sm">
      <p className="text-sm font-medium">{resting ? "Pausa" : paused ? "Foco pausado" : "Foco"}</p>
      <div role="timer" className="my-2 font-mono text-[clamp(4rem,14vh,7.5rem)] leading-none tracking-tighter tabular-nums">
        {clock}
      </div>
      {duration && (
        <div className="mt-5 h-1 overflow-hidden rounded-full bg-elevated">
          <div className={resting ? "h-full bg-ok" : "h-full bg-focus"}
            style={{ width: `${Math.min(100, elapsed / duration * 100)}%` }} />
        </div>
      )}
    </div>
  );
}

export function FocusOverlay() {
  const client = useQueryClient();
  const { task, timer, busy, error, preset, selectPreset, start, finish, startBreak, togglePause } = useFocusStore();
  const settings = useQuery({ queryKey: ["settings"], queryFn: listSettings });
  const selected = preset ?? presets.find((item) => item === settings.data?.["focus.preset"]) ?? "25/5";
  const { phase } = timer;
  const paused = phase === "focus" && timer.started === null;

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.isComposing) return;
      if (document.activeElement instanceof HTMLInputElement) {
        document.activeElement.blur();
        return;
      }
      void finish(client, "exit");
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [client, finish]);

  return (
    <div role="dialog" aria-modal="true" aria-label="Modo Foco"
      className="fixed inset-0 z-50 flex flex-col bg-canvas">
      <header className="flex items-center justify-between gap-4 px-6 py-5 [@media(max-height:700px)]:py-2">
        <span className="truncate rounded-full border border-subtle bg-surface px-3 py-1.5 text-xs text-secondary">
          {task ? [contexts[task.context], task.subject].filter(Boolean).join(" · ") : "Foco livre"}
        </span>
        <button className="nav-item shrink-0 text-[13px]" disabled={busy} onClick={() => finish(client, "exit")}>
          <X size={16} />Sair do foco
        </button>
      </header>
      <main className="flex flex-1 overflow-y-auto px-5">
        <div className="m-auto flex w-full max-w-xl flex-col items-center gap-[clamp(1rem,calc(5vh-1rem),1.5rem)] py-2 text-center">
          <h1 className="max-w-full text-3xl font-semibold tracking-tight wrap-anywhere">
            {task?.title ?? "Sessão de foco livre"}
          </h1>
          {task && phase !== "done" && <NextAction task={task} />}
          {phase === "ready" && (
            <div className="font-mono tabular-nums">
              <Choices label="Duração do foco e da pausa" options={presets} value={selected}
                onChange={selectPreset} disabled={busy} />
            </div>
          )}
          {phase === "finished" || phase === "rested" || phase === "done" ? (
            <p role="status" className="py-6 text-xl text-ok">
              {phase === "done" ? "Tarefa concluída. Bom trabalho!"
                : phase === "finished" ? "Bloco concluído. Que tal uma pausa?" : "Pausa concluída. Volte no seu ritmo."}
            </p>
          ) : <Timer preset={selected} />}
          <div className="flex flex-wrap items-center justify-center gap-3">
            {phase === "finished" && (
              <button className="action action-primary" disabled={busy} onClick={startBreak}>
                Iniciar pausa ({durations[selected].rest} min)
              </button>
            )}
            {phase === "focus" ? (
              <>
                <button className="action action-primary" disabled={busy} onClick={togglePause}>
                  {paused ? "Retomar" : "Pausar"}
                </button>
                <button className="action" disabled={busy} onClick={() => finish(client, "stop")}>Encerrar sessão</button>
              </>
            ) : phase !== "done" && (
              <button className={phase === "finished" ? "action" : "action action-primary"}
                autoFocus={phase === "ready"} disabled={busy || (!preset && settings.isPending)}
                onClick={() => start(client, selected)}>
                {phase === "ready" ? "Iniciar foco" : phase === "break" ? "Pular pausa" : "Novo bloco"}
              </button>
            )}
            {task && task.status !== "done" && phase !== "break" && (
              <button className="action text-ok" disabled={busy} onClick={() => finish(client, "complete")}>
                Concluir tarefa
              </button>
            )}
          </div>
          {error && <p role="alert" className="text-warn">{error}</p>}
        </div>
      </main>
      <CaptureDistraction />
    </div>
  );
}
