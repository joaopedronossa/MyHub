import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import * as ipc from "@/lib/tauri";
import { SettingsPage } from "./SettingsPage";

const syncedAt = "2026-05-02T15:00:00Z";

function start(name: string) {
  const user = userEvent.setup();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<QueryClientProvider client={client}><SettingsPage /></QueryClientProvider>);
  const panel = within(screen.getByRole("region", { name }));
  const click = async (name: string) => {
    const button = await panel.findByRole("button", { name });
    await waitFor(() => expect(button).toBeEnabled());
    await user.click(button);
  };
  return { user, client, panel, click };
}

afterEach(() => vi.restoreAllMocks());

it("envia e limpa o segredo do Google antes da autorização, sincroniza e confirma a desconexão", async () => {
  const initial = await ipc.googleCalendarStatus();
  const status = vi.spyOn(ipc, "googleCalendarStatus").mockResolvedValue(initial);
  let authorize!: (result: ipc.GoogleCalendarStatus) => void;
  const pending = new Promise<ipc.GoogleCalendarStatus>((resolve) => { authorize = resolve; });
  const connect = vi.spyOn(ipc, "googleCalendarConnect").mockReturnValue(pending);
  const sync = vi.spyOn(ipc, "googleCalendarSync").mockResolvedValue({
    upsertedCount: 3, deletedCount: 1, syncedAt, fullSync: false,
  });
  const disconnect = vi.spyOn(ipc, "googleCalendarDisconnect").mockImplementation(async () => {
    status.mockResolvedValue(initial);
    return null;
  });
  const { user, panel, click, client } = start("Google Calendar");
  const uri = "http://127.0.0.1:43821/oauth/google/callback";
  expect(await panel.findByText(uri)).toBeVisible();
  await click("Copiar URI");
  expect(await navigator.clipboard.readText()).toBe(uri);
  const secret = panel.getByLabelText("Client Secret (opcional)");
  expect(secret).toHaveAttribute("type", "password");
  expect(secret).toHaveAttribute("autocomplete", "off");
  const calendar = panel.getByLabelText("ID da agenda");
  expect(calendar).toHaveValue("primary");
  await user.clear(calendar);
  await user.type(calendar, "estudos");
  await user.type(panel.getByLabelText("Client ID"), "meu-id");
  await user.type(secret, "valor-temporario");
  await click("Conectar Google");
  expect(connect).toHaveBeenCalledWith("meu-id", "valor-temporario", "estudos");
  expect(secret).toHaveValue("");
  expect(panel.getByText("Aguardando autorização no navegador…")).toBeDisabled();
  expect(screen.getByRole("button", { name: "Conectar Spotify" })).toBeDisabled();
  expect(JSON.stringify(client.getQueriesData({}))).not.toContain("valor-temporario");
  expect(client.getMutationCache().getAll()).toHaveLength(0);
  const connected = { ...initial, connected: true, calendarId: "estudos", lastSyncedAt: syncedAt };
  status.mockResolvedValue(connected);
  authorize(connected);
  expect(await panel.findByText("Conectado")).toBeVisible();
  expect(panel.getByText("estudos")).toBeVisible();
  expect(panel.getByText(/02\/05\/2026/)).toHaveAttribute("datetime", syncedAt);
  await click("Sincronizar agora");
  expect(sync).toHaveBeenCalledOnce();
  expect(await panel.findByText(/Agenda sincronizada/)).toHaveTextContent("Atualizações 3, exclusões 1");
  await click("Desconectar");
  expect(disconnect).not.toHaveBeenCalled();
  await click("Confirmar desconexão");
  expect(disconnect).toHaveBeenCalledOnce();
  expect(await panel.findByText("Não conectado")).toBeVisible();
});

it("atualiza o estado do Google mesmo com falha na primeira leitura e permite repetir a sincronização", async () => {
  const initial = await ipc.googleCalendarStatus();
  const status = vi.spyOn(ipc, "googleCalendarStatus").mockResolvedValue(initial);
  const connect = vi.spyOn(ipc, "googleCalendarConnect").mockImplementation(async () => {
    status.mockResolvedValue({ ...initial, connected: true });
    throw new Error();
  });
  const { user, panel, click } = start("Google Calendar");
  await user.type(await panel.findByLabelText("Client ID"), "meu-id");
  await click("Conectar Google");
  expect(connect).toHaveBeenCalledWith("meu-id", undefined, "primary");
  expect(await panel.findByRole("button", { name: "Sincronizar agora" })).toBeEnabled();
  expect(panel.getByRole("alert")).toHaveTextContent("primeira sincronização");
});

it("reutiliza o Client ID do Spotify com PKCE, atualiza o histórico e permite cancelar a desconexão", async () => {
  const initial = { ...await ipc.spotifyStatus(), clientId: "salvo" };
  const status = vi.spyOn(ipc, "spotifyStatus").mockResolvedValue(initial);
  const connect = vi.spyOn(ipc, "spotifyConnect").mockImplementation(async (clientId) => {
    const connected = { ...initial, connected: true, clientId, lastSyncedAt: syncedAt };
    status.mockResolvedValue(connected);
    return connected;
  });
  const sync = vi.spyOn(ipc, "spotifySyncRecent").mockResolvedValue([]);
  const disconnect = vi.spyOn(ipc, "spotifyDisconnect").mockImplementation(async () => {
    status.mockResolvedValue(initial);
    return null;
  });
  const { panel, click } = start("Spotify");
  expect(await panel.findByText("http://127.0.0.1:43821/oauth/spotify/callback")).toBeVisible();
  expect(panel.getByLabelText("Client ID")).toHaveValue("salvo");
  await click("Conectar Spotify");
  expect(connect).toHaveBeenCalledWith("salvo");
  expect(await panel.findByText("Conectado")).toBeVisible();
  await click("Atualizar recentes");
  expect(sync).toHaveBeenCalledOnce();
  expect(await panel.findByText("Histórico atualizado.")).toBeVisible();
  await click("Desconectar");
  await click("Cancelar");
  await click("Desconectar");
  expect(disconnect).not.toHaveBeenCalled();
  await click("Confirmar desconexão");
  expect(disconnect).toHaveBeenCalledOnce();
  expect(await panel.findByText("Não conectado")).toBeVisible();
});

it("preserva a antecedência personalizada, grava configurações completas e envia um teste com os avisos desligados", async () => {
  const initial = { enabled: true, taskReminders: true, eventLeadMin: 45 };
  const load = vi.spyOn(ipc, "getNotificationSettings").mockResolvedValue(initial);
  const save = vi.spyOn(ipc, "updateNotificationSettings").mockImplementation(async (config) => config);
  const test = vi.spyOn(ipc, "sendTestNotification").mockResolvedValue(null);
  const { user, panel, click } = start("Notificações nativas");
  expect(await panel.findByRole("button", { name: "45 min", pressed: true })).toBeVisible();
  expect(load).toHaveBeenCalledOnce();
  const enabled = panel.getByLabelText("Ativar notificações nativas");
  const reminders = panel.getByLabelText("Lembrar entregas e provas (24h e 2h antes)");
  await user.click(reminders);
  expect(save).toHaveBeenLastCalledWith({ ...initial, taskReminders: false });
  await click("30 min");
  expect(save).toHaveBeenLastCalledWith({ enabled: true, taskReminders: false, eventLeadMin: 30 });
  await panel.findByRole("button", { name: "30 min", pressed: true });
  await user.click(enabled);
  expect(save).toHaveBeenLastCalledWith({ enabled: false, taskReminders: false, eventLeadMin: 30 });
  await waitFor(() => expect(enabled).not.toBeChecked());
  expect(reminders).toBeDisabled();
  expect(panel.getByRole("button", { name: "60 min" })).toBeDisabled();
  await click("Enviar notificação de teste");
  expect(test).toHaveBeenCalledOnce();
  expect(await panel.findByText("Notificação de teste enviada.")).toBeVisible();
});

const local = { configured: false, connected: false, mode: "local", url: null, lastSyncedAt: null } as const;
const url = "libsql://meu-banco.turso.io";
const replica = { configured: true, connected: true, mode: "replica", url, lastSyncedAt: syncedAt } as const;

it("limpa o token do Turso antes da resposta, atualiza a réplica e confirma a desconexão", async () => {
  const status = vi.spyOn(ipc, "tursoStatus").mockResolvedValue(local);
  let resolve!: (result: ipc.TursoStatus) => void;
  const connect = vi.spyOn(ipc, "tursoConnect").mockReturnValue(new Promise((done) => { resolve = done; }));
  const sync = vi.spyOn(ipc, "tursoSync").mockResolvedValue({ mode: "replica", syncedAt });
  const disconnect = vi.spyOn(ipc, "tursoDisconnect").mockImplementation(async () => {
    status.mockResolvedValue(local);
    return null;
  });
  const health = vi.spyOn(ipc, "healthCheck");
  const { user, panel, client, click } = start("Turso");
  expect(await panel.findByText("Somente local")).toBeVisible();
  const field = panel.getByLabelText("Auth Token");
  expect(field).toHaveAttribute("type", "password");
  expect(field).toHaveAttribute("autocomplete", "off");
  await user.type(panel.getByLabelText("URL do banco Turso"), url);
  await user.type(field, "temporario");
  await click("Conectar Turso");
  expect(connect).toHaveBeenCalledExactlyOnceWith(url, "temporario");
  expect(field).toHaveValue("");
  expect(JSON.stringify(client.getQueriesData({}))).not.toContain("temporario");
  expect(client.getMutationCache().getAll()).toHaveLength(0);
  status.mockResolvedValue(replica);
  health.mockResolvedValue({ mode: "replica", ok: true, appVersion: "1", schemaVersion: 3, dbPath: "myhub.db" });
  resolve(replica);
  expect(await panel.findByText("Réplica ativa")).toHaveClass("text-ok");
  expect(panel.getByText(url)).toBeVisible();
  expect(panel.getByText(/02\/05\/2026/)).toHaveAttribute("datetime", syncedAt);
  expect(await screen.findByText("Réplica Turso")).toBeVisible();
  expect(screen.getByText("Conectado localmente · Turso")).toBeVisible();
  client.setQueryData(["tasks", "today"], []);
  await click("Sincronizar agora");
  expect(sync).toHaveBeenCalledOnce();
  expect(await panel.findByText("Sincronização concluída.")).toBeVisible();
  expect(client.getQueryState(["tasks", "today"])?.isInvalidated).toBe(true);
  await click("Desconectar");
  expect(panel.getByText(/serão preservados/)).toBeVisible();
  expect(disconnect).not.toHaveBeenCalled();
  await click("Confirmar desconexão");
  expect(disconnect).toHaveBeenCalledOnce();
  expect(await panel.findByText("Somente local")).toBeVisible();
});

it("permite tentar sincronizar o Turso configurado ao abrir offline", async () => {
  vi.spyOn(ipc, "tursoStatus").mockResolvedValue({ ...local, configured: true, url });
  vi.spyOn(ipc, "tursoSync").mockRejectedValue(new Error("erro interno"));
  const { panel, click } = start("Turso");
  expect(await panel.findByText("Configurado (offline)")).toHaveClass("text-warn");
  await click("Sincronizar agora");
  expect(await panel.findByRole("alert")).toHaveTextContent("Não foi possível sincronizar");
  expect(panel.getByRole("button", { name: "Sincronizar agora" })).toBeEnabled();
});

const counts = {
  tasks: 12, notes: 4, calendarEvents: 7, mediaItems: 9, games: 2, spotifyTracks: 0, focusSessions: 0, settings: 0,
};
const json = '{"formatVersion":1}';
const suggestedFilename = "myhub-backup-2026-05-02.json";

it("gera o download com o nome sugerido, libera a URL e mostra as contagens", async () => {
  vi.spyOn(ipc, "exportBackupJson").mockResolvedValue({ json, suggestedFilename, counts, exportedAt: syncedAt });
  const createObjectURL = vi.fn(() => "blob:backup");
  const revokeObjectURL = vi.fn();
  const download = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe(suggestedFilename);
    expect(this.href).toBe("blob:backup");
    expect(revokeObjectURL).not.toHaveBeenCalled();
  });
  vi.stubGlobal("URL", Object.assign(class extends URL {}, { createObjectURL, revokeObjectURL }));
  try {
    const { panel, click } = start("Backup JSON");
    expect(panel.getByText(/texto simples, sem senhas ou tokens/)).toBeVisible();
    await click("Exportar backup JSON");
    expect(download).toHaveBeenCalledOnce();
    expect(createObjectURL).toHaveBeenCalledWith(expect.objectContaining({ type: "application/json" }));
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:backup");
    const summary = await panel.findByRole("status");
    expect(summary).toHaveTextContent("Backup gerado.");
    for (const count of [12, 4, 7, 9, 2]) expect(within(summary).getByText(String(count))).toBeVisible();
  } finally {
    vi.unstubAllGlobals();
  }
});

it.each(["merge", "replace"] as const)("importa em modo %s, atualiza o cache e limpa o arquivo", async (mode) => {
  vi.spyOn(ipc, "healthCheck").mockResolvedValue({
    mode: "local", ok: true, appVersion: "1", schemaVersion: 3, dbPath: "myhub.db",
  });
  const restore = vi.spyOn(ipc, "importBackupJson").mockResolvedValue({ counts, mode, importedAt: syncedAt });
  const { user, panel, click, client } = start("Backup JSON");
  const field = panel.getByLabelText("Arquivo JSON") as HTMLInputElement;
  expect(field).toHaveAttribute("accept", ".json,application/json");
  client.setQueryData(["notes", "recent"], []);
  await user.upload(field, new File([json], "backup.json", { type: "application/json" }));
  if (mode === "replace") await click("Substituir tudo");
  await click("Importar backup");
  if (mode === "replace") {
    expect(restore).not.toHaveBeenCalled();
    expect(panel.getByText("Substituir todos os dados atuais pelo arquivo?")).toBeVisible();
    await user.upload(field, new File([json], "outro.json"));
    expect(panel.queryByText("Confirmar substituição")).toBeNull();
    await click("Importar backup");
    expect(restore).not.toHaveBeenCalled();
    await click("Confirmar substituição");
  }
  expect(await panel.findByText("Backup importado.")).toBeVisible();
  expect(restore).toHaveBeenCalledExactlyOnceWith(json, mode);
  expect(panel.getByText("12")).toBeVisible();
  expect(field.files).toHaveLength(0);
  expect(client.getQueryState(["notes", "recent"])?.isInvalidated).toBe(true);
  expect(panel.getByRole("button", { name: "Importar backup" })).toBeDisabled();
});

it("recusa arquivos acima de 25 MiB antes do IPC e orienta quando o JSON é inválido", async () => {
  const restore = vi.spyOn(ipc, "importBackupJson");
  const { panel, click, user } = start("Backup JSON");
  const field = panel.getByLabelText("Arquivo JSON");
  const large = new File([], "grande.json");
  Object.defineProperty(large, "size", { value: 25 * 1024 * 1024 + 1 });
  await user.upload(field, large);
  expect(panel.getByRole("alert")).toHaveTextContent("25 MiB");
  expect(panel.getByRole("button", { name: "Importar backup" })).toBeDisabled();
  expect(restore).not.toHaveBeenCalled();
  await user.upload(field, new File(["{"], "invalido.json"));
  await click("Importar backup");
  expect(await panel.findByRole("alert")).toHaveTextContent("backup JSON válido do MyHub");
  expect(restore).toHaveBeenCalledExactlyOnceWith("{", "merge");
});
