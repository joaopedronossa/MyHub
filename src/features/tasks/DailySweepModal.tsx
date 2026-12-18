import { useEffect, useState } from "react";
import { Modal } from "@/components/Modal";
import { formatDateTime } from "@/lib/dates";
import { useDataMutation, useTasks } from "@/lib/queryKeys";
import { sweepOverdueTasks, type SweepAction } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";

const actions: [SweepAction, string][] = [
  ["today", "Mover para hoje"], ["tomorrow", "Amanhã"], ["next_week", "Próxima semana"],
  ["done", "Concluir"], ["delete", "Remover"],
];

export function DailySweepModal() {
  const setOpen = useUIStore((state) => state.setSweepModalOpen);
  const overdue = useTasks({ view: "overdue" });
  const [excluded, setExcluded] = useState<string[]>([]);
  const [removal, setRemoval] = useState<string[]>([]);
  const sweep = useDataMutation(sweepOverdueTasks, "tasks", "notes", "focus");
  const tasks = overdue.data ?? [];
  const selected = tasks.filter((task) => !excluded.includes(task.id));
  const all = tasks.length === selected.length;
  const confirm = removal.length > 0 && removal.length === selected.length && selected.every((task) => removal.includes(task.id));
  useEffect(() => {
    if (overdue.isSuccess && !overdue.isFetching && !tasks.length && sweep.isSuccess) {
      const timer = window.setTimeout(() => setOpen(false), 850);
      return () => window.clearTimeout(timer);
    }
  }, [overdue.isSuccess, overdue.isFetching, tasks.length, sweep.isSuccess, setOpen]);

  function apply(action: SweepAction) {
    if (action === "delete" && !confirm) {
      setRemoval(selected.map((task) => task.id));
      return;
    }
    setRemoval([]);
    sweep.mutate({ action, taskIds: selected.map((task) => task.id) }, {
      onSuccess: () => setExcluded([]),
      onError: () => { void overdue.refetch(); },
    });
  }

  return (
    <Modal title="Varredura do dia" onClose={() => setOpen(false)}>
      {tasks.length > 0 && <p>Escolha o que faz sentido agora. Você pode deixar o restante para depois.</p>}
      {overdue.isPending ? <p>Carregando tarefas…</p>
        : overdue.isError ? <p role="alert">Não foi possível carregar as tarefas.</p>
        : !tasks.length ? !sweep.isSuccess && <p>Nenhuma tarefa atrasada por aqui.</p>
        : (
          <fieldset className="mt-4" disabled={sweep.isPending}>
            <label className="flex items-center gap-3 font-semibold">
              <input type="checkbox" checked={all} onChange={() => {
                setRemoval([]);
                setExcluded(all ? tasks.map((task) => task.id) : []);
              }} />Selecionar todas ({selected.length}/{tasks.length})
            </label>
            <div className="my-4 max-h-[42vh] divide-y divide-subtle overflow-y-auto">
              {tasks.map((task) => (
                <label key={task.id} className="flex items-center gap-3 py-3">
                  <input type="checkbox" aria-label={task.title} checked={!excluded.includes(task.id)}
                    onChange={(event) => {
                      setRemoval([]);
                      setExcluded(event.target.checked ? excluded.filter((id) => id !== task.id) : [...excluded, task.id]);
                    }} />
                  <span className="min-w-0 flex-1 wrap-anywhere">{task.title}</span>
                  {task.dueAt && <time className="text-xs text-warn">{formatDateTime(task.dueAt)}</time>}
                </label>
              ))}
            </div>
            <div className="flex flex-wrap gap-2">
              {actions.map(([action, label]) => (
                <button key={action} disabled={!selected.length} onClick={() => apply(action)}
                  className={action === "delete" ? "text-action" : action === "today" ? "action action-primary" : "action"}>
                  {action === "delete" && confirm ? "Confirmar remoção" : label}
                </button>
              ))}
            </div>
          </fieldset>
        )}
      {sweep.isSuccess && <p role="status" className="mt-3 text-ok">Tudo certo. Lista atualizada.</p>}
      {sweep.isError && <p role="alert" className="mt-3">Não foi possível aplicar a mudança. Confira a seleção e tente novamente.</p>}
    </Modal>
  );
}
