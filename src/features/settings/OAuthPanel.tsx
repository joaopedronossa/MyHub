import { useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { formatDateTime } from "@/lib/dates";
import { invalidateData } from "@/lib/queryKeys";
import type { GoogleCalendarStatus, SpotifyStatus } from "@/lib/tauri";

function RedirectUri({ uri }: { uri: string }) {
  const [message, setMessage] = useState("");
  async function copy() {
    try {
      await navigator.clipboard.writeText(uri);
      setMessage("URI copiada.");
    } catch {
      setMessage("Selecione o endereço e copie manualmente.");
    }
  }
  return (
    <div className="rounded-xl bg-canvas/50 px-3 py-2 text-xs">
      <div className="flex items-center justify-between">
        <p>URI de retorno</p>
        <button className="text-action" onClick={copy}>Copiar URI</button>
      </div>
      <code className="select-all wrap-anywhere">{uri}</code>
      {message && <p role="status" className="mt-1">{message}</p>}
    </div>
  );
}

export interface AuthorizationProps {
  authorizing: boolean;
  setAuthorizing: (pending: boolean) => void;
}

interface OAuthPanelProps extends AuthorizationProps {
  name: string;
  entity: "calendar" | "spotify";
  status?: GoogleCalendarStatus | SpotifyStatus;
  isError: boolean;
  fields?: ReactNode;
  connectLabel: string;
  connect: (clientId: string) => Promise<unknown>;
  syncLabel: string;
  sync: () => Promise<ReactNode>;
  disconnect: () => Promise<null>;
  disconnectNotice: string;
}

export function OAuthPanel({
  name, entity, status, isError, fields, connectLabel, connect, syncLabel, sync, disconnect,
  disconnectNotice, authorizing, setAuthorizing,
}: OAuthPanelProps) {
  const client = useQueryClient();
  const [pending, setPending] = useState<"connect" | "sync" | "disconnect" | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [feedback, setFeedback] = useState<ReactNode>();
  const [error, setError] = useState<"connect" | "sync" | "disconnect" | "preview" | null>(null);

  async function run(action: "connect" | "sync" | "disconnect", clientId = "") {
    if (pending || (action === "connect" && authorizing)) return;
    setPending(action);
    setError(null);
    setFeedback(null);
    if (action === "connect") setAuthorizing(true);
    try {
      if (action === "connect") await connect(clientId);
      else if (action === "sync") setFeedback(await sync());
      else await disconnect();
    } catch (reason) {
      setError(reason instanceof Error && reason.message.startsWith("Abra o aplicativo") ? "preview" : action);
    } finally {
      // A autorização pode ter sido concluída mesmo se a primeira sincronização falhar.
      await invalidateData(client, entity);
      if (action === "connect") setAuthorizing(false);
      setConfirming(false);
      setPending(null);
    }
  }

  return (
    <section className="panel grid min-w-0 content-start gap-4" aria-label={name}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="panel-heading">{name}</h2>
        {status && <span className={status.connected ? "text-sm text-ok" : "text-sm text-secondary"}>
          {status.connected ? "Conectado" : "Não conectado"}
        </span>}
      </div>
      {isError ? <p role="alert">Não foi possível consultar a conexão.</p>
        : !status ? <p>Consultando conexão…</p>
        : <>
            <div className="grid gap-1 text-[13px]">
              {status.connected && "calendarId" in status && <p className="wrap-anywhere">
                Agenda <code className="text-primary">{status.calendarId}</code>
              </p>}
              <p>Última sincronização {status.lastSyncedAt
                ? <time dateTime={status.lastSyncedAt}>{formatDateTime(status.lastSyncedAt)}</time>
                : "ainda não realizada"}</p>
            </div>
            <RedirectUri uri={status.redirectUri} />
            {!status.connected ? (
              <form className="grid gap-3" onSubmit={(event) => {
                event.preventDefault();
                const id = event.currentTarget.elements.namedItem("clientId") as HTMLInputElement;
                if (id.value.trim()) void run("connect", id.value.trim());
              }}>
                <label className="field">Client ID
                  <input name="clientId" required pattern=".*\S.*" className="entry" autoComplete="off"
                    disabled={!!pending} defaultValue={"clientId" in status ? status.clientId ?? "" : ""} />
                </label>
                {fields}
                <button className="action action-primary w-fit" disabled={!!pending || authorizing}>
                  {pending === "connect" ? "Aguardando autorização no navegador…" : connectLabel}
                </button>
              </form>
            ) : confirming ? (
              <div className="grid gap-3">
                <p>{disconnectNotice}</p>
                <div className="flex flex-wrap gap-2">
                  <button className="action" disabled={!!pending} onClick={() => setConfirming(false)}>Cancelar</button>
                  <button className="action text-warn" disabled={!!pending} onClick={() => run("disconnect")}>
                    Confirmar desconexão
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex flex-wrap gap-2">
                <button className="action" disabled={!!pending} onClick={() => run("sync")}>
                  {pending === "sync" ? "Sincronizando…" : syncLabel}
                </button>
                <button className="action" disabled={!!pending} onClick={() => setConfirming(true)}>Desconectar</button>
              </div>
            )}
            {feedback && <p role="status" className="text-sm text-ok">{feedback}</p>}
            {error && !pending && <p role="alert">
              {error === "preview" ? "Abra o aplicativo para usar este recurso."
                : error === "disconnect" ? "Não foi possível desconectar agora."
                : error === "sync" ? "Não foi possível sincronizar agora. Tente novamente mais tarde."
                : status.connected ? "A conta foi conectada, mas a primeira sincronização falhou. Tente sincronizar novamente."
                : "Não foi possível concluir a conexão. Confira a autorização e tente novamente."}
            </p>}
          </>}
    </section>
  );
}
