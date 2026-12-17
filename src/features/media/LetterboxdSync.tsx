import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { invalidateData, queryKeys } from "@/lib/queryKeys";
import { listSettings, syncLetterboxd } from "@/lib/tauri";

function lastSync(value: unknown) {
  if (typeof value !== "string" || !Number.isFinite(Date.parse(value))) return "Ainda não realizada";
  return <time dateTime={value}>{new Date(value).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" })}</time>;
}

export function LetterboxdSync({ onAddMovie }: { onAddMovie?: () => void }) {
  const client = useQueryClient();
  const settings = useQuery({ queryKey: queryKeys.settings, queryFn: listSettings, networkMode: "always" });
  const [draft, setDraft] = useState<string>();
  const saved = settings.data?.["integrations.letterboxd.username"];
  const username = draft ?? (typeof saved === "string" ? saved : "");
  const sync = useMutation({
    networkMode: "always",
    mutationFn: (name: string) => syncLetterboxd(name),
    onSuccess: () => invalidateData(client, "media"),
    // O Rust grava o usuário antes de consultar o feed, mesmo se a rede falhar.
    onError: () => client.invalidateQueries({ queryKey: queryKeys.settings }),
  });
  const result = sync.data;
  const valid = /^[A-Za-z0-9_-]{1,64}$/.test(username.trim());
  return (
    <div>
      <h3 className="mb-3 font-semibold">Letterboxd RSS</h3>
      <form className="flex flex-wrap items-center gap-2" onSubmit={(event) => {
        event.preventDefault();
        if (valid && !sync.isPending) sync.mutate(username.trim(), { onSuccess: (data) => setDraft(data.username) });
      }}>
        <input className="entry h-10 min-w-48 flex-1" aria-label="Usuário do Letterboxd" placeholder="Usuário do Letterboxd"
          value={username} readOnly={sync.isPending} onChange={(event) => { setDraft(event.target.value); sync.reset(); }} />
        <button className="action action-primary" disabled={!valid || sync.isPending}>
          {sync.isPending ? "Sincronizando…" : onAddMovie ? "Sincronizar" : "Sincronizar agora"}
        </button>
        {onAddMovie && <button type="button" className="action" onClick={onAddMovie}>Adicionar filme manualmente</button>}
      </form>
      <p className="mt-2 text-xs">Última sincronização · {lastSync(result?.syncedAt ?? settings.data?.["integrations.letterboxd.lastSyncedAt"])}</p>
      {username && !valid && <p className="mt-2 text-xs">Use até 64 letras, números, traços ou sublinhados, sem o endereço do perfil.</p>}
      {settings.isError && <p role="alert">Não foi possível carregar as preferências.</p>}
      {sync.isError && <p role="alert" className="mt-2 text-sm">
        {sync.error instanceof Error && sync.error.message.startsWith("Abra o aplicativo")
          ? sync.error.message : "Não foi possível sincronizar. Confira o usuário e a conexão. Sua biblioteca foi preservada."}
      </p>}
      {result && <p role="status" className="mt-2 text-ok">
        <span className="font-mono tabular-nums">{result.fetchedCount}</span>
        {result.fetchedCount === 1 ? " filme sincronizado" : " filmes sincronizados"}
        {" ("}<span className="font-mono tabular-nums">{result.insertedCount}</span>
        {result.insertedCount === 1 ? " novo)" : " novos)"}
      </p>}
    </div>
  );
}
