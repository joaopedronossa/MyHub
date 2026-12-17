# MyHub · Contratos IPC até a Fase 4, parte 1

Cada linha representa uma chamada `invoke(comando, argumentos)`. As assinaturas abaixo usam a notação do TypeScript para descrever o JSON. Campos com `?` podem ser omitidos. Os identificadores são strings e os minutos são inteiros não negativos. Datas de entrada usam ISO 8601 com fuso, por exemplo `2026-12-17T18:30:00-03:00`. As saídas usam UTC com milissegundos e sufixo `Z`.

## Tarefas e entregas

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `list_tasks` | `{ filter?: { view?: TaskView, context?: TaskContext } }` | `Task[]` |
| `list_today_focus` | `{ limit?: number }` | `{ tasks: Task[], overdueCount: number, todayTotal: number }` |
| `create_task` | `{ input: CreateTaskInput }` | `Task` |
| `update_task` | `{ id: string, input: Partial<CreateTaskInput> }` | `Task` |
| `delete_task` | `{ id: string }` | `null` |
| `sweep_overdue_tasks` | `{ input: { taskIds: string[], action: SweepAction } }` | `Task[]` |

```ts
type TaskContext = "faculdade" | "trabalho" | "pessoal"
type TaskKind = "tarefa" | "entrega" | "prova"
type TaskPriority = "alta" | "media" | "baixa"
type TaskStatus = "todo" | "doing" | "done"
type TaskView = "today" | "upcoming" | "overdue" | "all" | "done"
type SweepAction = "today" | "tomorrow" | "next_week" | "done" | "delete"

type CreateTaskInput = {
  title: string
  nextAction?: string | null
  context?: TaskContext
  subject?: string | null
  kind?: TaskKind
  priority?: TaskPriority
  status?: TaskStatus
  dueAt?: string | null
  estimateMin?: number | null
}

type Task = Required<CreateTaskInput> & {
  id: string
  focusMinutesSpent: number
  createdAt: string
  completedAt: string | null
}
```

- A criação usa `pessoal`, `tarefa`, `media` e `todo` por padrão. O título deve ter texto após remover os espaços nas pontas.
- Na edição, omitir um campo preserva o valor. Enviar `null` limpa `nextAction`, `subject`, `dueAt` e `estimateMin`. A conclusão registra `completedAt` e a reabertura limpa essa data.
- A visão padrão `all` lista as abertas. `done` lista as concluídas, da mais recente à mais antiga. As demais visões usam o calendário local e só incluem abertas.
- `today` inclui os prazos de hoje, mesmo que a hora já tenha passado, e as tarefas em andamento sem prazo. A ordenação usa prioridade, prazo crescente e criação decrescente. `overdue` inclui prazos anteriores ao início de hoje. `upcoming` cobre amanhã até o sétimo dia, inclusive.
- O resumo usa o conjunto de `today`, prioriza as tarefas em andamento, depois as com prazo hoje e a prioridade. O limite padrão é 5, ajustado ao intervalo de 3 a 5. As contagens incluem todos os itens das respectivas visões antes do limite.
- A varredura exige que todos os IDs ainda sejam de tarefas atrasadas. Uma falha desfaz o lote. O reagendamento usa 23h59 locais de hoje, amanhã ou daqui a sete dias. A exclusão retorna `[]`. As demais ações retornam as tarefas atualizadas na ordem dos IDs.

## Brain Dump

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `list_notes` | `{ includeArchived?: boolean, search?: string, limit?: number }` | `Note[]` |
| `create_note` | `{ input: { content: string, tags?: string[], pinned?: boolean } }` | `Note` |
| `update_note` | `{ id: string, input: { content?: string, tags?: string[], pinned?: boolean, archived?: boolean } }` | `Note` |
| `delete_note` | `{ id: string }` | `null` |
| `promote_note_to_task` | `{ noteId: string, input?: PromoteNoteInput }` | `{ note: Note, task: Task }` |

```ts
type Note = {
  id: string
  content: string
  tags: string[]
  pinned: boolean
  archived: boolean
  promotedTaskId: string | null
  createdAt: string
  updatedAt: string
}
type PromoteNoteInput = Partial<Omit<CreateTaskInput, "status" | "estimateMin">>
```

As notas fixadas vêm primeiro, seguidas das mais recentes. A listagem exclui as arquivadas por padrão e não aplica limite se omitido. A busca usa prefixos literais no FTS5 e ignora acentos. O conteúdo deve incluir texto. Para limpar as etiquetas, envie `tags: []`.

Sem título explícito, a promoção usa até 120 caracteres Unicode da primeira linha com texto. A operação preserva a nota e vincula a nova tarefa na mesma transação. Uma nota já vinculada rejeita outra promoção. Excluir a tarefa libera o vínculo.

## Sessões de foco

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `start_focus_session` | `{ taskId?: string, plannedMin?: number }` | `FocusSession` |
| `finish_focus_session` | `{ sessionId: string, actualMin: number, completed: boolean }` | `{ session: FocusSession, task: Task \| null }` |
| `list_focus_sessions` | `{ limit?: number }` | `FocusSession[]` |

```ts
type FocusSession = {
  id: string
  taskId: string | null
  plannedMin: number | null
  actualMin: number
  startedAt: string
  endedAt: string | null
  completed: boolean
}
```

Iniciar uma sessão muda a tarefa de `todo` para `doing`. Encerrar registra os minutos realizados mesmo em uma sessão interrompida, sem concluir a tarefa. Uma segunda tentativa de encerrar a mesma sessão retorna erro. A listagem começa pela sessão mais recente, sem limite por padrão.

## Captura rápida

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `quick_capture_submit` | `{ input: QuickCaptureInput }` | `QuickCaptureResult` |
| `show_quick_capture` | `{}` | `null` |
| `hide_quick_capture` | `{}` | `null` |
| `toggle_quick_capture` | `{}` | `null` |

```ts
type QuickCaptureInput =
  | { mode: "task", text: string, nextAction?: string, dueAt?: string }
  | { mode: "note", text: string }
  | { mode: "event", text: string, startAt?: string, endAt?: string, allDay?: boolean }

type QuickCaptureResult =
  | { mode: "task", task: Task }
  | { mode: "note", note: Note }
  | { mode: "event", event: LocalEvent }

type LocalEvent = {
  id: string
  source: "local"
  title: string
  startAt: string
  endAt: string
  allDay: boolean
}
```

Em tarefas, os tokens separados por espaços podem aparecer em qualquer posição. Por exemplo, `Revisar @faculdade #cálculo-1 !média /prova` gera o título “Revisar”. O último token de cada categoria prevalece. Notas e eventos preservam os tokens no texto. O início padrão do evento é a próxima hora cheia local. O término padrão é 60 minutos após o início e `allDay` começa como `false`.

## Biblioteca e Mídia Agora

O banco local usa o esquema 2. As operações da biblioteca funcionam offline. Apenas as duas buscas externas e a sincronização consultam serviços na internet, pelo Rust.

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `list_media` | `{ filter?: MediaFilter }` | `MediaItem[]` |
| `get_media_now` | `{}` | `MediaNowSummary` |
| `create_media` | `{ input: CreateMediaInput }` | `MediaItem` |
| `update_media` | `{ id: string, input: UpdateMediaInput }` | `MediaItem` |
| `advance_media_progress` | `{ id: string, input: AdvanceMediaInput }` | `MediaItem` |
| `delete_media` | `{ id: string }` | `null` |
| `search_books` | `{ query: string, limit?: number }` | `BookSearchHit[]` |
| `search_series` | `{ query: string, limit?: number }` | `SeriesSearchHit[]` |
| `sync_letterboxd` | `{ username?: string }` | `LetterboxdSyncSummary` |

```ts
type MediaKind = "book" | "series" | "movie"
type MediaStatus = "active" | "queue" | "paused" | "done"
type MediaSource = "manual" | "letterboxd"
type MediaFilter = { kind?: MediaKind, status?: MediaStatus }

type CreateMediaInput = {
  kind: MediaKind
  title: string
  status?: MediaStatus
  creator?: string | null
  externalId?: string | null
  coverUrl?: string | null
  progressCurrent?: number
  progressTotal?: number | null
  seasonCurrent?: number | null
  rating?: number | null
  year?: number | null
  watchedAt?: string | null
  rewatch?: boolean
  externalUrl?: string | null
}
type UpdateMediaInput = Partial<Omit<CreateMediaInput, "kind" | "externalId">>
type AdvanceMediaInput =
  | { deltaPages: number }
  | { deltaEpisodes: number }
  | { nextSeason: true }

type MediaItem = Required<CreateMediaInput> & {
  id: string
  source: MediaSource
  updatedAt: string
}
type MediaNowSummary = {
  book: MediaItem | null
  series: MediaItem | null
  movie: MediaItem | null
}
```

- Os filtros são cumulativos. Sem filtro, a lista traz livros e séries juntos por status (`active`, `queue`, `paused`, `done`) e atualização decrescente. Em seguida vêm os filmes por `watchedAt ?? updatedAt` decrescente, com desempate pela atualização mais recente.
- O resumo escolhe o livro e a série ativos de atualização mais recente. Para filmes, usa a mesma ordem da lista, dando preferência aos concluídos. Se nenhum estiver concluído, usa o primeiro disponível. Cada posição vazia retorna `null`.
- A criação usa origem `manual`, status `queue`, progresso 0, `rewatch: false` e temporada 1 para séries. O título precisa ter texto após remover espaços nas pontas. O identificador externo é aparado e um valor vazio equivale a `null`. Repetir um identificador na mesma origem e tipo retorna “Este item já está na sua biblioteca.”.
- Progresso, total, temporada e ano são inteiros. O progresso mínimo é 0, o total e a temporada mínimos são 1. A nota admite decimais de 0 a 5. A data de exibição segue a convenção ISO 8601 com fuso.
- Na edição, omitir preserva o valor. Enviar `null` limpa os campos anuláveis editáveis. Tipo, origem e identificador externo ficam fixos. A edição manual permite corrigir progresso e status independentemente, inclusive informar progresso superior ao total.
- O avanço rápido é atômico e aceita uma ação por vez. Os deltas são inteiros com sinal e o progresso tem piso 0. Em livros, o teto é o total conhecido, atingido o qual o status passa a `done`. Recuar abaixo do total reabre o livro como `active`. Em séries, use episódios ou avance para o episódio 1 da próxima temporada. Se a temporada foi limpa, o avanço parte da primeira. Ambas as ações promovem séries de `queue` a `active`. Filmes não aceitam avanço rápido.

### Buscas e sincronização

```ts
type BookSearchHit = {
  externalId: string
  title: string
  author: string | null
  year: number | null
  pages: number | null
  coverUrl: string | null
  externalUrl: string
}
type SeriesSearchHit = {
  externalId: string
  title: string
  creator: string | null
  year: number | null
  coverUrl: string | null
  externalUrl: string | null
}
type LetterboxdSyncSummary = {
  username: string
  fetchedCount: number
  insertedCount: number
  updatedCount: number
  syncedAt: string
}
```

- As buscas removem espaços nas pontas, usam limite inteiro padrão 10 e máximo 20. Consulta vazia ou limite 0 retorna `[]`. Cada fonte mantém até 64 buscas em memória por 10 minutos, diferenciando consulta e limite. O timeout HTTP é de 12 segundos.
- Para adicionar um resultado da Open Library, atribua `author` a `creator` e `pages` a `progressTotal`. O TVMaze usa a emissora ou o canal de streaming como `creator`. Informe o `kind` correspondente ao criar o item.
- O usuário do Letterboxd deve corresponder a `^[A-Za-z0-9_-]{1,64}$`. Se enviado, fica salvo em `integrations.letterboxd.username` antes da consulta. Se omitido, a sincronização usa o valor salvo e o valida novamente. Um erro de rede ou usuário inexistente preserva a biblioteca e a data da última sincronização bem-sucedida.
- O RSS importa filmes com título e identificador (`guid` ou, na ausência, `link`). Cada registro recebe `source: "letterboxd"`, `kind: "movie"` e `status: "done"`. A data assistida usa meio-dia UTC. Na ausência de data válida, usa a publicação convertida para UTC ou `null`. Uma nova exibição com outro identificador aparece separadamente.
- O lote e `integrations.letterboxd.lastSyncedAt` são gravados na mesma transação. `fetchedCount` conta entradas importáveis. `insertedCount` conta novas entradas e `updatedCount` inclui todas as reaplicações de identificadores existentes, mesmo sem mudanças nos metadados. A sincronização preserva os filmes que saíram do feed.

## Agenda local e Google Calendar

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `list_calendar_events` | `{ startAt: string, endAt: string }` | `CalendarEvent[]` |
| `create_calendar_event` | `{ input: CreateCalendarEventInput }` | `CalendarEvent` |
| `update_calendar_event` | `{ id: string, input: UpdateCalendarEventInput }` | `CalendarEvent` |
| `delete_calendar_event` | `{ id: string }` | `null` |
| `google_calendar_status` | `{}` | `GoogleCalendarStatus` |
| `google_calendar_connect` | `{ clientId: string, clientSecret?: string, calendarId?: string }` | `GoogleCalendarStatus` |
| `google_calendar_sync` | `{}` | `CalendarSyncSummary` |
| `google_calendar_disconnect` | `{}` | `null` |

```ts
type CreateCalendarEventInput = {
  title: string
  startAt: string
  endAt: string
  description?: string | null
  allDay?: boolean
  color?: string | null
  syncToGoogle?: boolean
}
type UpdateCalendarEventInput = Partial<Omit<CreateCalendarEventInput, "syncToGoogle">>
type CalendarEvent = Required<Omit<CreateCalendarEventInput, "syncToGoogle">> & {
  id: string
  externalId: string | null
  source: "local" | "google"
  calendarId: string | null
  syncedAt: string | null
}
type GoogleCalendarStatus = {
  connected: boolean
  hasClientId: boolean
  hasClientSecret: boolean
  calendarId: string
  lastSyncedAt: string | null
  redirectUri: string
}
type CalendarSyncSummary = {
  upsertedCount: number
  deletedCount: number
  syncedAt: string
  fullSync: boolean
}
```

- A consulta local inclui eventos com fim posterior a `startAt` e início anterior a `endAt`. Eventos de dia inteiro aparecem primeiro, seguidos por horário crescente dentro de cada grupo. Os prazos das tarefas continuam em `list_tasks`.
- O título deve ter texto e o fim precisa ser posterior ao início. Os dois booleanos começam em `false`. Para dias inteiros, envie meia-noite local com fuso e fim exclusivo na manhã seguinte ou depois. No Google, o Rust converte essas datas civis para `date` e usa `dateTime` nos demais eventos. Para eventos Google, `color` corresponde ao `colorId` do provedor.
- Com `syncToGoogle: true` e uma conta conectada, a criação grava primeiro no Google. Sem conta ou sem essa opção, cria um evento local, sem envio posterior automático. A captura rápida também é local. Omitir campos na edição preserva os valores. Enviar `null` limpa `description` ou `color`. A origem é fixa.
- Edição e exclusão de eventos Google aguardam o PATCH ou DELETE remoto. Na exclusão, 404 e 410 contam como sucesso. Uma falha de rede durante a escrita remota retorna erro e não gera uma segunda cópia local.
- A conexão usa a agenda `primary` por padrão, aceita o segredo de cliente do aplicativo desktop e executa a sincronização inicial. Se a autorização passar e a primeira leitura falhar, consulte o status e tente `google_calendar_sync` novamente.
- A sincronização lê todas as páginas antes de gravar os eventos, cancelamentos, cursor `integrations.google.syncToken` e horário `integrations.google.lastSyncedAt` na mesma transação. O cursor é um marcador de dados sem poder de autenticação. Em HTTP 410, o Rust descarta as páginas parciais e recomeça sem cursor. A leitura completa remove as cópias ausentes e preserva os IDs locais ainda presentes. As contagens representam entradas reaplicadas e exclusões efetivas.
- Desconectar apaga credenciais locais, cursor, horário e cópias da agenda Google. Preserva os eventos locais, os IDs públicos do cliente e da agenda e os dados remotos. Uma nova autorização substitui a conta anterior.

## Spotify

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `spotify_status` | `{}` | `SpotifyStatus` |
| `spotify_connect` | `{ clientId: string }` | `SpotifyStatus` |
| `spotify_disconnect` | `{}` | `null` |
| `spotify_now_playing` | `{}` | `SpotifyNowPlaying \| null` |
| `spotify_sync_recent` | `{}` | `SpotifyTrack[]` |
| `list_recent_tracks` | `{ limit?: number }` | `SpotifyTrack[]` |

```ts
type SpotifyStatus = {
  connected: boolean
  clientId: string | null
  lastSyncedAt: string | null
  redirectUri: string
}
type SpotifyTrack = {
  playedAt: string
  trackId: string
  title: string
  artist: string
  album: string | null
  coverUrl: string | null
  durationMs: number | null
}
type SpotifyNowPlaying = Omit<SpotifyTrack, "playedAt"> & {
  progressMs: number | null
  isPlaying: boolean
  externalUrl: string | null
}
```

- A conexão pede acesso à faixa atual, estado da reprodução e histórico recente. Tenta baixar as últimas 20 reproduções. Uma falha nessa leitura permite tentar novamente com `spotify_sync_recent`, que retorna o lote remoto e atualiza o histórico por `playedAt`.
- `list_recent_tracks` consulta o histórico local em ordem decrescente, sem limite por padrão. Desconectar remove tokens, histórico local e horário da sincronização, preservando o ID público. A troca de conta também limpa o histórico.
- A consulta da faixa atual retorna `null` sem conta, em HTTP 204, sem item, para podcast ou sem ID de faixa. Uma faixa pausada mantém os metadados com `isPlaying: false`.

## Autorização e sincronização em segundo plano

Use o navegador do sistema aberto pelos comandos de conexão. Cadastre o endereço exato de retorno de cada serviço.

- Google Calendar · `http://127.0.0.1:43821/oauth/google/callback`
- Spotify · `http://127.0.0.1:43821/oauth/spotify/callback`

O backend usa PKCE S256 e valida o caminho e o `state`. Uma nova conexão cancela a autorização pendente, inclusive de outro serviço. O prazo é de 180 segundos. O navegador confirma o retorno da autorização. Aguarde a resolução do comando para atualizar a interface. Cancelamento, tempo esgotado e falhas rejeitam o invoke com mensagem em português.

Passe o segredo opcional do Google exclusivamente a `google_calendar_connect`, sem registrá-lo em logs ou persistir o formulário. O Rust guarda os tokens e o segredo apenas no Gerenciador de Credenciais do Windows e renova o acesso automaticamente. `connected` indica credenciais locais presentes, sem consultar a rede. As chaves `integrations.google.*`, `integrations.spotify.*` e `notifications.config` são reservadas aos comandos específicos e não aceitam escrita por `set_setting`.

Na inicialização e a cada dez minutos, o Rust sincroniza as contas conectadas. Sem rede, os dados locais continuam disponíveis e o agendador tenta novamente no próximo ciclo.

O cursor interno do Google também é omitido de `get_setting` e `list_settings`.

## Notificações nativas

| Comando | Argumentos | Retorno |
| --- | --- | --- |
| `get_notification_settings` | `{}` | `NotificationConfig` |
| `update_notification_settings` | `{ config: NotificationConfig }` | `NotificationConfig` |
| `send_test_notification` | `{}` | `null` |

```ts
type NotificationConfig = { enabled: boolean, taskReminders: boolean, eventLeadMin: number }
```

O padrão é `{ enabled: true, taskReminders: true, eventLeadMin: 15 }`. Envie a configuração completa. O intervalo aceito é de 5 a 120 minutos inteiros. O teste envia imediatamente “MyHub” e “Notificações nativas ativas neste computador.”, mesmo com o agendamento desligado.

Enquanto o aplicativo estiver aberto, inclusive na bandeja, a verificação roda ao iniciar e a cada 60 segundos. Com lembretes ativos, entregas e provas abertas recebem um aviso quando faltam mais de 2 e até 24 horas e outro quando faltam mais de zero e até 2 horas. Compromissos futuros com hora marcada recebem o aviso dentro da antecedência escolhida. O registro em `notification_log` ocorre antes do envio, uma vez por tipo, ID e chave (`24h`, `2h`, `15m` etc.). Se o Windows bloquear o aviso, essa mesma chave não será reenviada.

## Eventos Tauri

- `myhub://data-changed` envia `{ entity: "tasks" | "notes" | "calendar" | "focus" | "media" | "spotify" }` após a gravação. Uma operação pode invalidar mais de uma entidade, com um evento por entidade. A exclusão de uma tarefa também invalida notas e sessões por causa dos vínculos.
- Criar, editar ou excluir eventos, conectar, sincronizar ou desconectar a agenda emite `calendar`. Conectar, desconectar ou sincronizar recentes do Spotify emite `spotify`. O agendador emite a entidade correspondente ao aplicar eventos ou exclusões da agenda ou alterações nas faixas. As preferências de notificação usam o retorno do próprio comando.
- `create_media`, `update_media`, `advance_media_progress`, `delete_media` e `sync_letterboxd` emitem `{ entity: "media" }` após sucesso para atualizar a biblioteca e o resumo do painel.
- `myhub://quick-capture-opened` envia `null` para a janela `quick-capture` após exibi-la e dar foco. O frontend pode focar o campo ao receber o evento e invocar `hide_quick_capture` após salvar ou ao receber Esc. O backend oculta a janela ao perder foco ou receber um pedido de fechamento.
