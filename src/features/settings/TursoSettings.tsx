import { useRef, useState, type FormEvent } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { formatDateTime } from "@/lib/dates";
import { invalidateAll, useTursoStatus } from "@/lib/queryKeys";
import { tursoConnect, tursoDisconnect, tursoSync } from "@/lib/tauri";

const errors = {
  connect: "Não foi possível conectar. Confira a URL e o token e tente novamente.",
  sync: "Não foi possível sincronizar agora. Tente novamente mais tarde.",
  disconnect: "Não foi possível desconectar agora. Tente novamente.",
};

export function TursoSettings() {
  const client = useQueryClient();
  const { data, isError } = useTursoStatus();
  const token = useRef<HTMLInputElement>(null);
  const [pending, setPending] = useState<keyof typeof errors | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  async function run(action: keyof typeof errors, request: () => Promise<unknown>) {
    if (pending) return;
    setPending(action);
    setError("");
    setMessage("");
    try {
      await request();
      await invalidateAll(client);
      if (action === "sync") setMessage("Sincronização concluída.");
    } catch (reason) {
      setError(reason instanceof Error && reason.message === "Abra o aplicativo para usar este recurso."
        ? reason.message : errors[action]);
    } finally {
      setPending(null);
      setConfirming(false);
    }
  }

  function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const field = token.current!;
    const url = event.currentTarget.elements.namedItem("url") as HTMLInputElement;
    try {
      void run("connect", () => tursoConnect(url.value.trim(), field.value));
    } finally {
      // A chamada IPC já recebeu o valor. Não aguardar a rede para apagar o campo.
      field.value = "";
    }
  }

  return (
    <section className="panel grid min-w-0 content-start gap-4" aria-label="Turso">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="panel-heading">Turso</h2>
        {data && <span className={data.connected ? "text-ok" : data.configured ? "text-warn" : "text-secondary"}>
          {data.connected ? "Réplica ativa" : data.configured ? "Configurado (offline)" : "Somente local"}
        </span>}
      </div>
      {isError ? <p role="alert">Não foi possível consultar a conexão com o Turso.</p>
        : !data ? <p>Consultando conexão…</p>
        : !data.configured ? (
          <form className="grid gap-3" onSubmit={connect}>
            <p>Sincronize seus dados com a nuvem. A primeira sincronização reúne os dados locais e os do Turso.</p>
            <label className="field">URL do banco Turso
              <input className="entry" name="url" required placeholder="libsql://meu-banco.turso.io"
                autoComplete="off" spellCheck={false} disabled={!!pending} />
            </label>
            <label className="field">Auth Token
              <input className="entry" type="password" required autoComplete="off" ref={token} disabled={!!pending} />
            </label>
            <button className="action action-primary w-fit" disabled={!!pending}>
              {pending ? "Conectando…" : "Conectar Turso"}
            </button>
          </form>
        ) : <>
          <div className="grid gap-1 text-[13px]">
            {data.url && <code className="wrap-anywhere">{data.url}</code>}
            <p>Última sincronização {data.lastSyncedAt
              ? <time className="tabular-nums" dateTime={data.lastSyncedAt}>{formatDateTime(data.lastSyncedAt)}</time>
              : "ainda não realizada"}</p>
          </div>
          {confirming ? <>
            <p>Desconectar do Turso? Os dados locais e os do servidor Turso serão preservados.</p>
            <div className="flex flex-wrap gap-2">
              <button className="action" disabled={!!pending} onClick={() => setConfirming(false)}>Cancelar</button>
              <button className="action text-warn" disabled={!!pending} onClick={() => run("disconnect", tursoDisconnect)}>
                Confirmar desconexão
              </button>
            </div>
          </> : <div className="flex flex-wrap gap-2">
            <button className="action" disabled={!!pending} onClick={() => run("sync", tursoSync)}>
              {pending === "sync" ? "Sincronizando…" : "Sincronizar agora"}
            </button>
            <button className="action" disabled={!!pending} onClick={() => setConfirming(true)}>Desconectar</button>
          </div>}
        </>}
      {error && <p role="alert">{error}</p>}
      {message && <p role="status" className="text-ok">{message}</p>}
    </section>
  );
}
