import { useRef, useState, type ReactNode } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { formatDateTime } from "@/lib/dates";
import { invalidateData, useSteamStatus, useXboxStatus } from "@/lib/queryKeys";
import {
  steamConnect, steamDisconnect, steamSync,
  xboxConnect, xboxDisconnect, xboxSync,
  type GameSyncSummary,
} from "@/lib/tauri";

function syncSummaryText(summary: GameSyncSummary) {
  const plural = summary.fetchedCount === 1 ? "jogo sincronizado" : "jogos sincronizados";
  const added = summary.insertedCount === 1 ? "1 novo" : `${summary.insertedCount} novos`;
  return `${summary.fetchedCount} ${plural} (${added}).`;
}

export function SteamSettings() {
  const client = useQueryClient();
  const status = useSteamStatus();
  const apiKeyRef = useRef<HTMLInputElement>(null);
  const idRef = useRef<HTMLInputElement>(null);
  const [pending, setPending] = useState<"connect" | "sync" | "disconnect" | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [feedback, setFeedback] = useState<ReactNode>();
  const [error, setError] = useState("");

  async function connect() {
    const apiKey = apiKeyRef.current?.value.trim() ?? "";
    const steamId = idRef.current?.value.trim() ?? "";
    if (!apiKey || !steamId || pending) return;
    setPending("connect");
    setError("");
    setFeedback(null);
    // Limpa o campo imediatamente para que a chave não permaneça no DOM nem no estado.
    if (apiKeyRef.current) apiKeyRef.current.value = "";
    try {
      await steamConnect(apiKey, steamId);
      setFeedback("Steam conectada e biblioteca sincronizada.");
    } catch (reason) {
      setError(reason instanceof Error && reason.message
        ? reason.message : "Não foi possível conectar à Steam. Confira a chave e o perfil.");
    } finally {
      await invalidateData(client, "games");
      setPending(null);
    }
  }

  async function sync() {
    if (pending) return;
    setPending("sync");
    setError("");
    setFeedback(null);
    try {
      setFeedback(syncSummaryText(await steamSync()));
    } catch (reason) {
      setError(reason instanceof Error && reason.message
        ? reason.message : "Não foi possível sincronizar a Steam agora.");
    } finally {
      await invalidateData(client, "games");
      setPending(null);
    }
  }

  async function disconnect() {
    if (pending) return;
    setPending("disconnect");
    setError("");
    setFeedback(null);
    try {
      await steamDisconnect();
    } catch {
      setError("Não foi possível desconectar a Steam agora.");
    } finally {
      await invalidateData(client, "games");
      setConfirming(false);
      setPending(null);
    }
  }

  const data = status.data;
  return (
    <section className="panel grid min-w-0 content-start gap-4" aria-label="Steam">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="panel-heading">Steam</h2>
        {data && (
          <span className={data.connected ? "text-sm text-ok" : "text-sm text-secondary"}>
            {data.connected ? "Conectado" : "Não conectado"}
          </span>
        )}
      </div>
      {status.isError ? <p role="alert">Não foi possível consultar a conexão com a Steam.</p>
        : !data ? <p>Consultando conexão…</p>
        : <>
            <div className="grid gap-1 text-[13px]">
              {data.connected && (data.personaName || data.steamId) && (
                <p className="wrap-anywhere">
                  Perfil <span className="text-primary">{data.personaName ?? data.steamId}</span>
                  {data.personaName && data.steamId && <> · <code>{data.steamId}</code></>}
                </p>
              )}
              <p>Última sincronização {data.lastSyncedAt
                ? <time dateTime={data.lastSyncedAt}>{formatDateTime(data.lastSyncedAt)}</time>
                : "ainda não realizada"}</p>
            </div>
            {!data.connected ? (
              <form className="grid gap-3" onSubmit={(event) => { event.preventDefault(); void connect(); }}>
                <p className="text-xs">
                  Gere sua chave em <code>steamcommunity.com/dev/apikey</code> e deixe “Detalhes dos jogos” público no perfil.
                </p>
                <label className="field">SteamID64, URL ou nome do perfil
                  <input ref={idRef} name="steamId" required pattern=".*\S.*" className="entry"
                    autoComplete="off" disabled={!!pending} placeholder="76561198… ou nome-do-perfil"
                    defaultValue={data.steamId ?? ""} />
                </label>
                <label className="field">Steam Web API Key
                  <input ref={apiKeyRef} name="steamApiKey" type="password" required pattern=".*\S.*"
                    className="entry" autoComplete="off" disabled={!!pending} />
                </label>
                <button className="action action-primary w-fit" disabled={!!pending}>
                  {pending === "connect" ? "Conectando…" : "Conectar Steam"}
                </button>
              </form>
            ) : confirming ? (
              <div className="grid gap-3">
                <p>Desconectar a Steam remove a chave e os jogos sincronizados da Steam deste computador.</p>
                <div className="flex flex-wrap gap-2">
                  <button className="action" disabled={!!pending} onClick={() => setConfirming(false)}>Cancelar</button>
                  <button className="action text-warn" disabled={!!pending} onClick={() => void disconnect()}>
                    Confirmar desconexão
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex flex-wrap gap-2">
                <button className="action" disabled={!!pending} onClick={() => void sync()}>
                  {pending === "sync" ? "Sincronizando…" : "Sincronizar agora"}
                </button>
                <button className="action" disabled={!!pending} onClick={() => setConfirming(true)}>Desconectar</button>
              </div>
            )}
            {feedback && <p role="status" className="text-sm text-ok">{feedback}</p>}
            {error && <p role="alert">{error}</p>}
          </>}
    </section>
  );
}

export function XboxSettings() {
  const client = useQueryClient();
  const status = useXboxStatus();
  const apiKeyRef = useRef<HTMLInputElement>(null);
  const [pending, setPending] = useState<"connect" | "sync" | "disconnect" | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [feedback, setFeedback] = useState<ReactNode>();
  const [error, setError] = useState("");

  async function connect() {
    const apiKey = apiKeyRef.current?.value.trim() ?? "";
    if (!apiKey || pending) return;
    setPending("connect");
    setError("");
    setFeedback(null);
    if (apiKeyRef.current) apiKeyRef.current.value = "";
    try {
      await xboxConnect(apiKey);
      setFeedback("Xbox conectado e jogos sincronizados.");
    } catch (reason) {
      setError(reason instanceof Error && reason.message
        ? reason.message : "Não foi possível conectar ao Xbox. Confira sua chave OpenXBL.");
    } finally {
      await invalidateData(client, "games");
      setPending(null);
    }
  }

  async function sync() {
    if (pending) return;
    setPending("sync");
    setError("");
    setFeedback(null);
    try {
      setFeedback(syncSummaryText(await xboxSync()));
    } catch (reason) {
      setError(reason instanceof Error && reason.message
        ? reason.message : "Não foi possível sincronizar o Xbox agora.");
    } finally {
      await invalidateData(client, "games");
      setPending(null);
    }
  }

  async function disconnect() {
    if (pending) return;
    setPending("disconnect");
    setError("");
    setFeedback(null);
    try {
      await xboxDisconnect();
    } catch {
      setError("Não foi possível desconectar o Xbox agora.");
    } finally {
      await invalidateData(client, "games");
      setConfirming(false);
      setPending(null);
    }
  }

  const data = status.data;
  return (
    <section className="panel grid min-w-0 content-start gap-4" aria-label="Xbox">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="panel-heading">Xbox</h2>
        {data && (
          <span className={data.connected ? "text-sm text-ok" : "text-sm text-secondary"}>
            {data.connected ? "Conectado" : "Não conectado"}
          </span>
        )}
      </div>
      {status.isError ? <p role="alert">Não foi possível consultar a conexão com o Xbox.</p>
        : !data ? <p>Consultando conexão…</p>
        : <>
            <div className="grid gap-1 text-[13px]">
              {data.connected && (data.gamertag || data.xuid) && (
                <p className="wrap-anywhere">
                  Gamertag <span className="text-primary">{data.gamertag ?? data.xuid}</span>
                  {data.gamerscore != null && (
                    <> · <span className="font-mono text-ok tabular-nums">{data.gamerscore.toLocaleString("pt-BR")} G</span></>
                  )}
                </p>
              )}
              <p>Última sincronização {data.lastSyncedAt
                ? <time dateTime={data.lastSyncedAt}>{formatDateTime(data.lastSyncedAt)}</time>
                : "ainda não realizada"}</p>
            </div>
            {!data.connected ? (
              <form className="grid gap-3" onSubmit={(event) => { event.preventDefault(); void connect(); }}>
                <p className="text-xs">
                  Entre com sua conta Xbox em <code>xbl.io</code> (OpenXBL) e cole sua chave pessoal de API.
                </p>
                <label className="field">Chave da API OpenXBL
                  <input ref={apiKeyRef} name="xboxApiKey" type="password" required pattern=".*\S.*"
                    className="entry" autoComplete="off" disabled={!!pending} />
                </label>
                <button className="action action-primary w-fit" disabled={!!pending}>
                  {pending === "connect" ? "Conectando…" : "Conectar Xbox"}
                </button>
              </form>
            ) : confirming ? (
              <div className="grid gap-3">
                <p>Desconectar o Xbox remove a chave e os jogos sincronizados do Xbox deste computador.</p>
                <div className="flex flex-wrap gap-2">
                  <button className="action" disabled={!!pending} onClick={() => setConfirming(false)}>Cancelar</button>
                  <button className="action text-warn" disabled={!!pending} onClick={() => void disconnect()}>
                    Confirmar desconexão
                  </button>
                </div>
              </div>
            ) : (
              <div className="flex flex-wrap gap-2">
                <button className="action" disabled={!!pending} onClick={() => void sync()}>
                  {pending === "sync" ? "Sincronizando…" : "Sincronizar agora"}
                </button>
                <button className="action" disabled={!!pending} onClick={() => setConfirming(true)}>Desconectar</button>
              </div>
            )}
            {feedback && <p role="status" className="text-sm text-ok">{feedback}</p>}
            {error && <p role="alert">{error}</p>}
          </>}
    </section>
  );
}
