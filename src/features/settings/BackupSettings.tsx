import { useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Choices } from "@/components/Choices";
import { invalidateAll } from "@/lib/queryKeys";
import { exportBackupJson, importBackupJson, type BackupCounts, type BackupImportMode } from "@/lib/tauri";

const maxBytes = 25 * 1024 * 1024;
const sizeError = "Escolha um arquivo de até 25 MiB.";

function download(json: string, filename: string) {
  const url = URL.createObjectURL(new Blob([json], { type: "application/json" }));
  try {
    const link = document.createElement("a");
    link.href = url;
    link.download = filename;
    link.click();
  } finally {
    URL.revokeObjectURL(url);
  }
}

function Summary({ label, counts }: { label: string; counts: BackupCounts }) {
  const entries = [
    ["Tarefas", counts.tasks], ["Notas", counts.notes], ["Eventos", counts.calendarEvents],
    ["Mídia", counts.mediaItems], ["Jogos", counts.games],
  ] as const;
  return (
    <div role="status" className="grid gap-2">
      <p className="text-ok">{label}</p>
      <dl className="flex flex-wrap gap-x-4 gap-y-2 text-[13px]">
        {entries.map(([name, count]) => <div key={name} className="flex gap-1.5">
          <dt className="text-secondary">{name}</dt>
          <dd className="font-mono tabular-nums">{count}</dd>
        </div>)}
      </dl>
    </div>
  );
}

export function BackupSettings({ preview }: { preview: boolean }) {
  const client = useQueryClient();
  const input = useRef<HTMLInputElement>(null);
  const [selected, setSelected] = useState(false);
  const [mode, setMode] = useState<BackupImportMode>("merge");
  const [confirming, setConfirming] = useState(false);
  const [pending, setPending] = useState<"export" | "import" | null>(null);
  const [summary, setSummary] = useState<{ label: string; counts: BackupCounts }>();
  const [error, setError] = useState("");

  function reset() {
    setError("");
    setSummary(undefined);
    setConfirming(false);
  }

  async function exportFile() {
    reset();
    setPending("export");
    try {
      const result = await exportBackupJson();
      download(result.json, result.suggestedFilename);
      setSummary({ label: "Backup gerado.", counts: result.counts });
    } catch {
      setError("Não foi possível gerar o backup. Tente novamente.");
    } finally {
      setPending(null);
    }
  }

  async function importFile() {
    const field = input.current!;
    const file = field.files?.[0];
    if (!file || pending) return;
    if (file.size > maxBytes) return setError(sizeError);
    if (mode === "replace" && !confirming) {
      setConfirming(true);
      return;
    }
    reset();
    setPending("import");
    try {
      const result = await importBackupJson(await file.text(), mode);
      field.value = "";
      setSelected(false);
      setMode("merge");
      await invalidateAll(client);
      setSummary({
        label: preview ? "Arquivo verificado na prévia. Nenhum dado foi alterado." : "Backup importado.",
        counts: result.counts,
      });
    } catch {
      setError("Não foi possível importar. Confira se o arquivo é um backup JSON válido do MyHub.");
    } finally {
      setPending(null);
    }
  }

  return (
    <section className="panel grid min-w-0 content-start gap-4" aria-label="Backup JSON">
      <h2 className="panel-heading">Backup JSON</h2>
      <p>O arquivo contém dados pessoais em texto simples, sem senhas ou tokens. Guarde-o em um local seguro.</p>
      <button className="action w-fit" disabled={!!pending} onClick={exportFile}>
        {pending === "export" ? "Gerando backup…" : "Exportar backup JSON"}
      </button>
      <label className="field border-t border-subtle pt-4">Arquivo JSON
        <input type="file" ref={input} accept=".json,application/json" disabled={!!pending}
          className="w-full truncate file:mr-3 file:cursor-pointer file:rounded-xl file:bg-elevated file:px-3 file:py-2 file:text-primary"
          onChange={(event) => {
            reset();
            const field = event.currentTarget;
            const file = field.files?.[0];
            if (file && file.size > maxBytes) {
              field.value = "";
              setError(sizeError);
            }
            setSelected(!!field.files?.length);
          }} />
      </label>
      <Choices<BackupImportMode> label="Modo de importação" options={["merge", "replace"]} value={mode}
        labels={{ merge: "Mesclar", replace: "Substituir tudo" }} disabled={!!pending}
        onChange={(value) => { reset(); setMode(value); }} />
      {confirming ? <>
        <p className="text-warn">Substituir todos os dados atuais pelo arquivo?</p>
        <p>Se o Turso estiver conectado, as mudanças também serão sincronizadas.</p>
        <div className="flex flex-wrap gap-2">
          <button className="action" onClick={() => setConfirming(false)}>Cancelar</button>
          <button className="action text-warn" onClick={importFile}>Confirmar substituição</button>
        </div>
      </> : <button className="action w-fit" disabled={!selected || !!pending} onClick={importFile}>
        {pending === "import" ? "Importando…" : "Importar backup"}
      </button>}
      {error && <p role="alert">{error}</p>}
      {summary && <Summary {...summary} />}
    </section>
  );
}
