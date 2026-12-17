import { useEffect, useState } from "react";
import { Modal } from "@/components/Modal";
import { localDateTime } from "@/lib/dates";
import { useDataMutation, useTasks } from "@/lib/queryKeys";
import { deleteTask, updateTask, type Task, type UpdateTaskInput } from "@/lib/tauri";
import { useFocusStore } from "@/stores/focusStore";
import { useUIStore } from "@/stores/uiStore";
import { contexts, kinds, priorities, statuses } from "./labels";

function TaskSelect({ label, name, value, options }: {
  label: string; name: string; value: string; options: Record<string, string>;
}) {
  return (
    <label className="field">{label}
      <select className="entry" name={name} defaultValue={value}>
        {Object.entries(options).map(([key, text]) => <option key={key} value={key}>{text}</option>)}
      </select>
    </label>
  );
}

function TaskForm({ task }: { task: Task }) {
  const close = useUIStore((state) => state.closeTask);
  const openFocus = useFocusStore((state) => state.openFocus);
  const [confirm, setConfirm] = useState(false);
  const [due, setDue] = useState(() => localDateTime(task.dueAt));
  const save = useDataMutation((input: UpdateTaskInput) => updateTask(task.id, input), "tasks");
  const remove = useDataMutation(() => deleteTask(task.id), "tasks", "notes", "focus");
  const busy = save.isPending || remove.isPending;
  return (
    <form onSubmit={(event) => {
      event.preventDefault();
      if (busy) return;
      const data = new FormData(event.currentTarget);
      const read = (name: string) => String(data.get(name) ?? "").trim();
      const title = read("title");
      if (!title) return;
      const input: UpdateTaskInput = {
        title, nextAction: read("nextAction") || null, subject: read("subject") || null,
        context: read("context") as Task["context"], kind: read("kind") as Task["kind"],
        priority: read("priority") as Task["priority"], status: read("status") as Task["status"],
        estimateMin: read("estimateMin") ? Number(read("estimateMin")) : null,
        dueAt: due === localDateTime(task.dueAt) ? task.dueAt : due ? new Date(due).toISOString() : null,
      };
      const start = (event.nativeEvent as SubmitEvent).submitter?.getAttribute("value") === "focus";
      // Uma atualização em outra janela não deve ser desfeita por campos intactos.
      for (const key of Object.keys(input) as (keyof UpdateTaskInput)[]) {
        if (input[key] === task[key]) delete input[key];
      }
      if (!Object.keys(input).length) {
        close();
        if (start) openFocus(task);
        return;
      }
      save.mutate(input, { onSuccess: (updated) => {
        close();
        if (start) openFocus(updated);
      } });
    }}>
      <fieldset className="grid grid-cols-2 gap-4" disabled={busy}>
        <label className="field col-span-2">Título
          <input className="entry" name="title" defaultValue={task.title} required pattern=".*\S.*" data-initial-focus />
        </label>
        <label className="field col-span-2 text-focus">Próxima ação
          <input className="entry" name="nextAction" defaultValue={task.nextAction ?? ""} placeholder="Primeiro passo de 2 min..." />
        </label>
        <label className="field col-span-2">Disciplina / Projeto
          <input className="entry" name="subject" defaultValue={task.subject ?? ""} />
        </label>
        <TaskSelect label="Contexto" name="context" value={task.context} options={contexts} />
        <TaskSelect label="Tipo" name="kind" value={task.kind} options={kinds} />
        <TaskSelect label="Prioridade" name="priority" value={task.priority} options={priorities} />
        <TaskSelect label="Status" name="status" value={task.status} options={statuses} />
        <label className="field col-span-2">Prazo
          <input className="entry tabular-nums" type="datetime-local" value={due} onChange={(event) => setDue(event.target.value)} />
        </label>
        <button type="button" disabled={!due} className="text-action justify-self-start" onClick={() => setDue("")}>Limpar prazo</button>
        <label className="field">Estimativa (min)
          <input className="entry" name="estimateMin" type="number" min="0" step="1" defaultValue={task.estimateMin ?? ""} />
        </label>
        <div className="col-span-2 flex flex-wrap gap-2 border-t border-subtle pt-5">
          <button className="action action-primary">Salvar alterações</button>
          <button className="action" value="focus">Iniciar Foco</button>
        </div>
        <div className="col-span-2 flex flex-wrap items-center gap-2">
          {confirm ? <>
            <button className="action text-warn" type="button" onClick={() => remove.mutate(undefined, { onSuccess: close })}>
              Confirmar exclusão
            </button>
            <button className="text-action" type="button" onClick={() => setConfirm(false)}>Cancelar</button>
          </> : <button className="text-action" type="button" onClick={() => setConfirm(true)}>Excluir tarefa</button>}
        </div>
      </fieldset>
      {(save.isError || remove.isError) && <p role="alert">Não foi possível atualizar a tarefa. Tente novamente.</p>}
    </form>
  );
}

export function TaskDrawer({ id, task }: { id: string; task?: Task }) {
  const close = useUIStore((state) => state.closeTask);
  // Mantenha o formulário montado mesmo se a gravação tirar a tarefa da visão atual.
  const [initial, setInitial] = useState(task);
  // A busca global e as notas podem apontar para itens fora da visão atual.
  const open = useTasks({ view: "all" }, !initial && !task);
  const found = initial ?? task ?? open.data?.find((item) => item.id === id);
  const done = useTasks({ view: "done" }, !found && open.isSuccess);
  const selected = found ?? done.data?.find((item) => item.id === id);
  useEffect(() => {
    if (!initial && selected) setInitial(selected);
  }, [initial, selected]);
  return (
    <Modal title="Editar tarefa" drawer onClose={close}>
      {selected ? <TaskForm task={selected} />
        : open.isError || done.isError || done.isSuccess ? <p role="alert">Tarefa indisponível.</p>
        : <p>Carregando tarefa…</p>}
    </Modal>
  );
}
