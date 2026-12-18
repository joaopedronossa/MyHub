import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Choices } from "@/components/Choices";
import { LetterboxdSync } from "@/features/media/LetterboxdSync";
import { queryKeys } from "@/lib/queryKeys";
import { useHealth } from "@/lib/health";
import { listSettings, setSetting } from "@/lib/tauri";
import { presets, type Preset } from "@/stores/focusStore";
import { BackupSettings } from "./BackupSettings";
import { SteamSettings, XboxSettings } from "./GamingSettings";
import { GoogleCalendarSettings } from "./GoogleCalendarSettings";
import { NotificationSettings } from "./NotificationSettings";
import { SpotifySettings } from "./SpotifySettings";
import { TursoSettings } from "./TursoSettings";

const settingsKey = queryKeys.settings;

function FocusPreferences({ preview }: { preview: boolean }) {
  const client = useQueryClient();
  const settings = useQuery({ queryKey: settingsKey, queryFn: listSettings, networkMode: "always" });
  const save = useMutation({
    mutationFn: (preset: Preset) => setSetting("focus.preset", preset),
    onSuccess: (_, preset) => {
      client.setQueryData<Record<string, unknown>>(settingsKey, (current) => ({
        ...current, "focus.preset": preset,
      }));
    },
  });
  const selected = presets.find((preset) => preset === settings.data?.["focus.preset"]) ?? "25/5";

  return (
    <section className="panel">
      <h2 className="panel-heading">Preferências de foco e bandeja</h2>
      <p className="mb-3 mt-5">Modo Foco padrão · minutos de foco e de pausa</p>
      <div className="font-mono tabular-nums">
        <Choices label="Modo Foco padrão" options={presets} value={selected}
          onChange={save.mutate} disabled={!settings.isSuccess || settings.isFetching || save.isPending} />
      </div>
      <p role="status" className="mt-2 min-h-5 text-[13px]">
        {settings.isError ? "Não foi possível carregar a preferência."
          : save.isError ? "Não foi possível salvar. Escolha novamente para tentar."
          : save.isPending ? "Salvando…"
          : save.isSuccess ? (preview ? "Preferência aplicada só nesta prévia." : "Preferência salva.")
          : preview ? "Na prévia, a preferência vale até recarregar a página." : null}
      </p>
      <p className="mt-4 border-t border-subtle pt-4">
        No Windows, fechar no X minimiza o MyHub para a bandeja. Para encerrar, escolha “Sair” no menu do ícone.
      </p>
    </section>
  );
}

export function SettingsPage() {
  const health = useHealth();
  const info = health.data;
  const [authorizing, setAuthorizing] = useState(false);

  return (
    <>
      <h1 className="page-heading">Ajustes</h1>
      <div className="grid gap-5 md:grid-cols-2">
        <GoogleCalendarSettings authorizing={authorizing} setAuthorizing={setAuthorizing} />
        <SpotifySettings authorizing={authorizing} setAuthorizing={setAuthorizing} />
        <SteamSettings />
        <XboxSettings />
        <NotificationSettings />
        <section className="panel">
          <h2 className="panel-heading mb-5">Filmes</h2>
          <LetterboxdSync />
        </section>
        <TursoSettings />
        <BackupSettings preview={health.preview} />
        <FocusPreferences preview={health.preview} />
        <section className="panel">
          <h2 className="panel-heading">Banco local e integridade</h2>
          <p className={health.connected ? "my-5 text-ok" : "my-5"}>{health.status}</p>
          {info && (
            <dl className="grid grid-cols-[auto_1fr] gap-x-5 gap-y-3">
              <dt className="text-secondary">Modo ativo</dt>
              <dd>{health.preview ? "Prévia" : info.mode === "replica" ? "Réplica Turso" : "Local"}</dd>
              <dt className="text-secondary">Versão do app</dt><dd><code>{info.appVersion}</code></dd>
              <dt className="text-secondary">Versão do esquema</dt><dd><code>{health.preview ? "—" : info.schemaVersion}</code></dd>
              <dt className="text-secondary">Arquivo local</dt>
              <dd className="wrap-anywhere"><code>{info.dbPath || "Sem arquivo na prévia"}</code></dd>
            </dl>
          )}
        </section>
      </div>
    </>
  );
}
