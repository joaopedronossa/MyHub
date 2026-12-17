import { formatDateTime } from "@/lib/dates";
import { useDataMutation } from "@/lib/queryKeys";
import { updateTask, type Task } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { useFocusStore } from "@/stores/focusStore";
import { contexts, kinds, priorities } from "./labels";

export function SweepBanner({ count }: { count: number }) {
  const setOpen = useUIStore((state) => state.setSweepModalOpen);
  if (!count) return null;
  return (
    <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl bg-warn/8 px-4 py-3 text-[13px] text-warn">
      <span>Varredura do dia · {count === 1 ? "1 tarefa para rever" : `${count} tarefas para rever`}</span>
      <button className="font-semibold hover:underline" onClick={() => setOpen(true)}>Fazer varredura</button>
    </div>
  );
}

function TaskRow({ task, compact }: { task: Task; compact?: boolean }) {
  const openTask = useUIStore((state) => state.openTask);
  const openFocus = useFocusStore((state) => state.openFocus);
  const done = task.status === "done";
  const toggle = useDataMutation(() => updateTask(task.id, { status: done ? "todo" : "done" }), "tasks");
  const overdue = !done && task.dueAt && Date.parse(task.dueAt) < new Date().setHours(0, 0, 0, 0);
  return (
    <li className="flex items-start gap-3 py-3">
      <input type="checkbox" className="mt-1 size-4 shrink-0" checked={done} disabled={toggle.isPending}
        aria-label={`${done ? "Reabrir" : "Concluir"} ${task.title}`} onChange={() => toggle.mutate()} />
      <div className="min-w-0 flex-1">
        <button className="block w-full rounded-lg text-left wrap-anywhere hover:text-focus"
          aria-label={`Editar ${task.title}`} onClick={() => openTask(task.id)}>
          <span className={done ? "text-secondary line-through" : "font-semibold"}>{task.title}</span>
          {task.nextAction && (
            <span className="mt-1 block border-l-2 border-focus/45 pl-2.5 text-[13px] text-focus">
              {task.nextAction}
            </span>
          )}
          {!compact && (
            <span className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-secondary">
              <span>{contexts[task.context]}</span>
              {task.kind !== "tarefa" && <span>{kinds[task.kind]}</span>}
              {task.subject && <span>{task.subject}</span>}
              <span className={task.priority === "alta" ? "text-warn" : ""}>{priorities[task.priority]}</span>
              {task.dueAt && <time className={overdue ? "text-warn" : ""} dateTime={task.dueAt}>{formatDateTime(task.dueAt)}</time>}
              {task.status === "doing" && <span className="text-ok">Em andamento</span>}
              {task.focusMinutesSpent > 0 && <span>{task.focusMinutesSpent} min de foco</span>}
            </span>
          )}
        </button>
        {toggle.isError && <p role="alert">Não foi possível atualizar a tarefa. Tente novamente.</p>}
      </div>
      <button className="nav-item h-8 text-xs" aria-label={`Iniciar foco em ${task.title}`}
        onClick={() => openFocus(task)}>Foco</button>
    </li>
  );
}

export function TaskList({ tasks, compact }: { tasks: Task[]; compact?: boolean }) {
  return (
    <ul className="divide-y divide-subtle">
      {tasks.map((task) => <TaskRow key={task.id} task={task} compact={compact} />)}
    </ul>
  );
}
