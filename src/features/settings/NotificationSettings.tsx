import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Choices } from "@/components/Choices";
import { queryKeys, useNotificationSettings } from "@/lib/queryKeys";
import { sendTestNotification, updateNotificationSettings, type NotificationConfig } from "@/lib/tauri";

export function NotificationSettings() {
  const client = useQueryClient();
  const settings = useNotificationSettings();
  const save = useMutation({
    networkMode: "always",
    mutationFn: (config: NotificationConfig) => updateNotificationSettings(config),
    onSuccess: (config) => client.setQueryData(queryKeys.notificationSettings, config),
  });
  const test = useMutation({ networkMode: "always", mutationFn: () => sendTestNotification() });
  const config = settings.data;
  const lead = config?.eventLeadMin ?? 15;
  const options = Array.from(new Set([15, 30, 60, lead])).sort((a, b) => a - b).map(String);
  const disabled = save.isPending || settings.isFetching;

  function update(change: Partial<NotificationConfig>) {
    if (!config || disabled) return;
    test.reset();
    save.mutate({ ...config, ...change });
  }

  return (
    <section className="panel grid content-start gap-4" aria-label="Notificações nativas">
      <h2 className="panel-heading">Notificações nativas</h2>
      {settings.isError ? <p role="alert">Não foi possível carregar as preferências de notificação.</p>
        : !config ? <p>Carregando preferências…</p>
        : <>
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={config.enabled} disabled={disabled}
                onChange={(event) => update({ enabled: event.target.checked })} />
              Ativar notificações nativas
            </label>
            <fieldset className="grid min-w-0 gap-4 disabled:opacity-60" disabled={!config.enabled || disabled}>
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={config.taskReminders}
                  onChange={(event) => update({ taskReminders: event.target.checked })} />
                Lembrar entregas e provas (24h e 2h antes)
              </label>
              <div className="grid gap-2">
                <p>Antecedência para compromissos</p>
                <div className="font-mono tabular-nums">
                  <Choices label="Antecedência para compromissos" options={options} value={String(lead)}
                    labels={Object.fromEntries(options.map((value) => [value, value + " min"]))}
                    onChange={(value) => update({ eventLeadMin: Number(value) })} />
                </div>
              </div>
            </fieldset>
            {save.isError && <p role="alert">Não foi possível salvar a alteração. Tente novamente.</p>}
          </>}
      <button className="action w-fit" disabled={test.isPending || save.isPending}
        onClick={() => test.mutate()}>Enviar notificação de teste</button>
      {test.isSuccess && <p role="status" className="text-ok">Notificação de teste enviada.</p>}
      {test.isError && <p role="alert">Não foi possível enviar o teste. Confira as notificações do MyHub no Windows.</p>}
    </section>
  );
}
