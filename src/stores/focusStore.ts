import { create } from "zustand";
import type { QueryClient } from "@tanstack/react-query";
import { invalidateData } from "@/lib/queryKeys";
import { finishFocusSession, startFocusSession, updateTask, type Task } from "@/lib/tauri";

export const presets = ["25/5", "45/10", "Livre"] as const;
export type Preset = typeof presets[number];
export const durations = {
  "25/5": { focus: 25, rest: 5 },
  "45/10": { focus: 45, rest: 10 },
  Livre: { focus: undefined, rest: undefined },
};

type Timer =
  | { phase: "ready" | "finished" | "rested" | "done" }
  | { phase: "focus"; sessionId: string; started: number | null; accumulated: number }
  | { phase: "break"; started: number };

export function elapsedMs(timer: Timer, now = Date.now()) {
  if (timer.phase === "break") return Math.max(0, now - timer.started);
  if (timer.phase !== "focus") return 0;
  return timer.accumulated + (timer.started === null ? 0 : Math.max(0, now - timer.started));
}

interface FocusState {
  task: Task | null;
  isOpen: boolean;
  openFocus: (task?: Task | null) => void;
  timer: Timer;
  preset: Preset | null;
  busy: boolean;
  error: string;
  selectPreset: (preset: Preset) => void;
  start: (client: QueryClient, preset: Preset) => Promise<void>;
  togglePause: () => void;
  finish: (client: QueryClient, action: "stop" | "exit" | "complete") => Promise<void>;
  startBreak: () => void;
  endBreak: () => void;
}

const initial = {
  task: null, isOpen: false, preset: null, timer: { phase: "ready" }, busy: false, error: "",
} as const;

export const useFocusStore = create<FocusState>((set, get) => ({
  ...initial,
  openFocus: (task = null) => {
    if (!get().isOpen) set({ ...initial, task, isOpen: true });
  },
  selectPreset: (preset) => set({ preset }),
  async start(client, preset) {
    const { busy, timer, task } = get();
    if (busy || timer.phase === "focus") return;
    set({ busy: true, error: "", preset });
    try {
      const session = await startFocusSession(task?.id, durations[preset].focus);
      set({ timer: { phase: "focus", sessionId: session.id, accumulated: 0, started: Date.now() } });
      void invalidateData(client, "tasks", "focus");
    } catch {
      set({ error: "Não foi possível iniciar o foco. Tente novamente." });
    } finally {
      set({ busy: false });
    }
  },
  togglePause() {
    const { timer, busy } = get();
    if (timer.phase !== "focus" || busy) return;
    set({ timer: timer.started === null ? { ...timer, started: Date.now() }
      : { ...timer, started: null, accumulated: elapsedMs(timer) } });
  },
  async finish(client, action) {
    const { timer, busy, task, preset } = get();
    // O relógio, Esc e os botões podem pedir o encerramento no mesmo instante.
    if (busy) return;
    set({ busy: true, error: "" });
    try {
      if (timer.phase === "focus") {
        const ms = elapsedMs(timer);
        const planned = durations[preset!].focus;
        const completed = planned !== undefined && ms >= planned * 60_000;
        set({ timer: { ...timer, started: null, accumulated: ms } });
        await finishFocusSession(timer.sessionId, completed ? planned : Math.round(ms / 60_000), completed);
        // Se concluir a tarefa falhar, repetir só a edição, sem contabilizar a sessão de novo.
        set({ timer: { phase: completed ? "finished" : "ready" } });
        void invalidateData(client, "tasks", "focus");
      }
      if (action === "exit") set(initial);
      if (action === "complete" && task) {
        const updated = await updateTask(task.id, { status: "done" });
        set({ task: updated, timer: { phase: "done" } });
        void invalidateData(client, "tasks");
      }
    } catch {
      set({ error: get().timer.phase === "focus"
        ? "A sessão está pausada. Tente encerrar novamente para salvar."
        : "Não foi possível concluir a tarefa. Tente novamente." });
    } finally {
      set({ busy: false });
    }
  },
  startBreak: () => set({ timer: { phase: "break", started: Date.now() }, error: "" }),
  endBreak: () => set({ timer: { phase: "rested" } }),
}));
