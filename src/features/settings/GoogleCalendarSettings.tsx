import { useRef } from "react";
import { useGoogleCalendarStatus } from "@/lib/queryKeys";
import { googleCalendarConnect, googleCalendarDisconnect, googleCalendarSync } from "@/lib/tauri";
import { OAuthPanel, type AuthorizationProps } from "./OAuthPanel";

export function GoogleCalendarSettings(props: AuthorizationProps) {
  const status = useGoogleCalendarStatus();
  const secret = useRef<HTMLInputElement>(null);
  const calendar = useRef<HTMLInputElement>(null);

  function connect(clientId: string) {
    // O segredo só passa pelo campo e pelo IPC, sem entrar no estado ou no cache de mutações.
    try {
      return googleCalendarConnect(clientId, secret.current?.value.trim() || undefined,
        calendar.current?.value.trim() || "primary");
    } finally {
      if (secret.current) secret.current.value = "";
    }
  }

  return (
    <OAuthPanel {...props} name="Google Calendar" entity="calendar" status={status.data} isError={status.isError}
      connectLabel="Conectar Google" connect={connect}
      fields={<div className="grid gap-3 lg:grid-cols-2">
        <label className="field">Client Secret (opcional)
          <input ref={secret} type="password" autoComplete="off" className="entry" disabled={props.authorizing} />
        </label>
        <label className="field">ID da agenda
          <input ref={calendar} defaultValue={status.data?.calendarId || "primary"}
            className="entry" disabled={props.authorizing} />
        </label>
      </div>}
      syncLabel="Sincronizar agora" sync={async () => {
        const result = await googleCalendarSync();
        return <>Agenda sincronizada. Atualizações <span className="font-mono tabular-nums">{result.upsertedCount}</span>,
          exclusões <span className="font-mono tabular-nums">{result.deletedCount}</span>.</>;
      }}
      disconnect={googleCalendarDisconnect}
      disconnectNotice="As cópias da agenda Google serão removidas deste computador. Seus eventos locais e os do Google serão preservados." />
  );
}
