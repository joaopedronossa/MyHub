# MyHub — Contexto do Projeto e Guia para Agentes de IA

> **Estado atual do repositório:** Greenfield (fase de planejamento concluída, ambiente de desenvolvimento Windows já instalado e validado, implementação ainda não iniciada).
> **Idioma principal do produto (UI):** Português do Brasil (`pt-BR`).
> **Público-alvo:** Uso pessoal exclusivo (single-user desktop app).

---

## 1. Visão Geral e Motivação

O **MyHub** é um aplicativo desktop pessoal, extremamente rápido e leve, desenvolvido em **Rust (Tauri v2)** para permanecer aberto o dia inteiro no Windows. Ele foi projetado especificamente para ajudar o usuário — que tem **TDAH** — a acompanhar, registrar e priorizar aspectos essenciais da rotina sem sobrecarga cognitiva.

### Por que este projeto existe (Princípios para TDAH)
Todo agente que contribuir neste projeto **deve priorizar estes princípios acima de adicionar mais recursos**:

1. **Anti-bloat rigoroso:** A inspiração visual é um dashboard estilo *Bento Grid* limpo, **porém sem excesso de abas, métricas ou widgets competindo por atenção**. Na v1, a navegação principal tem apenas **5 abas** (`Início`, `Tarefas`, `Agenda`, `Mídia`, `Brain Dump`) + ícone discreto de `Ajustes`.
2. **Fricção zero na captura:** Se levar mais de 3–5 segundos para anotar uma tarefa, entrega da faculdade ou pensamento solto, o usuário esquece ou abandona. Tudo deve priorizar atalhos de teclado, campos mínimos obrigatórios (apenas título) e captura global.
3. **Automação reduz fadiga de manutenção:** Sempre que possível, dados devem ser puxados automaticamente de plataformas que o usuário já usa (Google Calendar, Letterboxd, Spotify) ou enriquecidos automaticamente via busca (Open Library para livros, TVMaze para séries).
4. **Ação concreta sem culpa:**
   - Toda tarefa pode ter uma **"Próxima ação"** (o primeiro passo concreto de 2 minutos) exibida em destaque.
   - Atrasos nunca devem gerar telas agressivas cheias de alertas vermelhos — usamos uma **"Varredura do dia"** gentil para reagendar em lote com 1 clique.
5. **Performance e leveza como recurso de UX:** Abrir instantaneamente, consumir o mínimo possível de RAM na bandeja do sistema (*System Tray*) e funcionar **100% offline** em SQLite local.

---

## 2. Escopo da v1 (MVP) vs. v2

### O que ENTRA na v1 (MVP)
1. **Início (Dashboard Bento Enxuto):**
   - **Briefing do Dia:** saudação contextual + resumo curto (próximos compromissos e entregas importantes, sem listas infinitas) + barra de ações rápidas (`+ Tarefa`, `+ Evento`, `+ Nota`, `Iniciar Foco`).
   - **Foco de Hoje (Tarefas):** no máximo 3–5 itens priorizados, exibindo a `Próxima ação`, botão direto para entrar no Modo Foco e banner gentil de "Varredura do dia" caso existam atrasadas.
   - **Mini Agenda:** faixa horizontal da semana com pontos indicadores + blocos do dia (sincronizados com Google Calendar + locais).
   - **Mídia Agora:** card compacto com abas `Livro | Série | Filme | Música` (progresso rápido, último filme do Letterboxd, faixa atual/recente do Spotify).
   - **Brain Dump rápido:** input de 1 linha ("Tirar da cabeça...") + últimas 2–3 notas não processadas.
2. **Tarefas & Entregas:**
   - Organização em lista inteligente (sem burocracia de Kanban pesado na v1):
     - Contexto: `Faculdade`, `Trabalho`, `Pessoal`.
     - Campos opcionais: `Disciplina / Projeto` (`subject`), `Tipo` (`Tarefa`, `Entrega`, `Prova`), `Prioridade` (`Alta`, `Média`, `Baixa`), `Prazo` (`due_at`) e **`Próxima ação`** (`next_action`).
   - Visões automáticas: `Hoje`, `Próximos 7 dias`, `Atrasadas`, `Todas`, `Concluídas`.
   - **Varredura do dia (Reagendamento sem culpa):** modal/fluxo rápido para puxar tarefas atrasadas para Hoje, Amanhã, Próxima semana ou Arquivar.
3. **Modo Foco (Overlay Pomodoro):**
   - Acionado a partir de qualquer tarefa; oculta o restante da interface para eliminar distrações.
   - Mostra apenas o título da tarefa, a **`Próxima ação`** em destaque, um timer Pomodoro configurável (ex.: 25/5, 45/10 ou livre) e um campo **"Capturar distração"** que salva direto no Brain Dump sem interromper o foco.
   - Registra sessões na tabela `focus_sessions`.
4. **Calendário & Agenda:**
   - Visões **Semanal** e **Mensal**.
   - Sincronização bidirecional (leitura + criação/edição/remoção) com **Google Calendar (OAuth2)**.
   - Exibe eventos do Google Calendar, blocos locais e prazos de entregas/provas sobrepostos.
5. **Entretenimento & Mídia:**
   - **Livros:** status (`Lendo`, `Quero ler`, `Lido`), progresso por páginas (`atual/total`, `%`) e busca automática de capa/autor/páginas via **Open Library API** (sem API key).
   - **Séries:** status (`Assistindo`, `Quero ver`, `Finalizada`), progresso por temporada/episódio (`T2 · E05`) e busca automática de pôster/episódios via **TVMaze API** (sem API key).
   - **Filmes (Letterboxd):** sincronização automática via feed RSS público (`https://letterboxd.com/<usuario>/rss/`) trazendo filmes assistidos, nota, data, rewatch e pôster.
   - **Músicas (Spotify):** integração via **OAuth2 PKCE** exibindo música tocando agora (pílula discreta na barra superior / widget) e histórico de músicas recentes.
6. **Brain Dump / Notas Rápidas:**
   - Fluxo cronológico sem fricção sempre pronto para digitar.
   - Busca full-text instantânea (`FTS5` no SQLite + `Ctrl+K` global no app).
   - Ação de 1 clique para **Promover nota para Tarefa** ou **Fixar no topo**.
7. **Recursos Nativos Desktop (Windows):**
   - **System Tray:** fechar no `X` minimiza para a bandeja do sistema (opção de sair de verdade no menu da bandeja).
   - **Captura Rápida Global (`Ctrl+Shift+Space`):** abre uma mini janela flutuante minimalista (`always_on_top`, sem bordas) em qualquer tela do Windows para salvar tarefa (com prefixos rápidos como `@faculdade`, `!alta`, `#disciplina`), nota ou evento em <3 segundos e fechar automaticamente no `Enter`/`Esc`.
   - **Notificações Nativas do Windows:** alertas agendados em background pelo Rust para entregas/provas (ex.: 24h e 2h antes) e compromissos do calendário (ex.: 15–30 min antes), com deduplicação.

### O que NÃO entra na v1 (Reservado para v2)
> Não adicione estes módulos na v1 para evitar poluição visual e aumento de escopo, mas mantenha a arquitetura modular para encaixá-los depois:
- **Finanças do Mês** (controle de gastos por categoria e barra de orçamento mensal).
- **Hábitos & Humor** (check-in diário de hábitos e mood tracker).
- **Metas / Foco do Mês** (OKRs/objetivos maiores).
- **Tema Claro (Light Mode)** — a v1 é **100% Dark-first**.
- **Companion Mobile (Tauri v2 Mobile)** — preparado indiretamente pela escolha do Turso/libSQL.

---

## 3. Stack Tecnológica e Arquitetura

| Camada | Tecnologia Escolhida | Motivo |
|---|---|---|
| **Shell Desktop & Backend** | **Rust + Tauri v2** | Binário pequeno, uso mínimo de RAM, usa WebView2 nativo do Windows (sem empacotar Chromium), acesso nativo a System Tray, Global Shortcut e Notificações. |
| **Frontend UI** | **React 19 + TypeScript + Tailwind CSS v4 + Vite** | Iteração rápida, ecossistema acessível e tipado sobre comandos IPC do Tauri. |
| **Estado Frontend** | **TanStack Query** (cache sobre IPC Rust) + **Zustand** (estado de UI e timer do Modo Foco) | Separação clara entre dados persistidos no Rust e estado efêmero de interface. |
| **Banco de Dados & Sync** | **libSQL / Turso (`libsql` crate — Embedded Replica)** | Leituras/escritas em SQLite local em sub-milissegundos (100% offline-first) com sync assíncrono em nuvem (`db.sync()`) opcional quando o usuário configurar Turso nos Ajustes. |
| **Busca Local** | **SQLite FTS5** | Busca instantânea em tarefas e notas do Brain Dump (`Ctrl+K`). |
| **HTTP & Parsing (Rust)** | `tokio`, `reqwest` (`rustls-tls`), `quick-xml`, `chrono`, `serde`, `uuid` | Toda comunicação externa, OAuth2 e parsing RSS ocorre no backend Rust (nunca expondo tokens no frontend). |
| **Segredos & Tokens** | **`keyring` crate (Windows Credential Manager)** | Refresh tokens do Google/Spotify e token do Turso nunca são salvos em texto puro ou `localStorage`. |
| **Plugins Tauri v2** | `tauri-plugin-global-shortcut`, `tauri-plugin-notification`, `tauri-plugin-opener` | Atalho global, notificações nativas do Windows e abertura segura do navegador para fluxos OAuth2. |

### Diretrizes de Integrações Externas
- **OAuth2 Loopback Local:** Servidor HTTP efêmero em Rust escutando em `127.0.0.1:43821` com **PKCE (`S256`)** e validação de `state`:
  - Google Calendar callback: `http://127.0.0.1:43821/oauth/google/callback` (sincronização incremental via `syncToken` + escrita bidirecional).
  - Spotify callback: `http://127.0.0.1:43821/oauth/spotify/callback` (o Spotify exige loopback IP explícito `127.0.0.1`, não `localhost`).
- **Letterboxd:** Fetch de `https://letterboxd.com/<username>/rss/` via `reqwest` + `quick-xml`, extraindo título, ano, data assistida, `letterboxd:memberRating`, rewatch e URL do pôster com upsert idempotente.
- **Open Library & TVMaze:** Proxies de busca no backend Rust (sem necessidade de API key) com cache em memória.
- **Zero Backend Terceiro:** O aplicativo é 100% autossuficiente na máquina do usuário; o usuário informa suas próprias credenciais de desenvolvedor (Google/Spotify/Turso) na tela de **Ajustes**.

---

## 4. Modelo de Dados Planejado (`libSQL` / SQLite)

Banco salvo localmente em `%APPDATA%/MyHub/myhub.db` (com suporte a Embedded Replica Turso + Export/Import manual de backup JSON).

- `tasks`: `id`, `title`, `next_action`, `context` (`faculdade | trabalho | pessoal`), `subject`, `kind` (`tarefa | entrega | prova`), `priority` (`alta | media | baixa`), `status` (`todo | doing | done`), `due_at`, `estimate_min`, `focus_minutes_spent`, `created_at`, `completed_at`.
- `calendar_events`: `id`, `external_id`, `source` (`local | google`), `calendar_id`, `title`, `description`, `start_at`, `end_at`, `all_day`, `color`, `synced_at`.
- `media_items`: `id`, `kind` (`book | series | movie`), `status` (`active | queue | done | paused`), `title`, `creator`, `external_id`, `cover_url`, `progress_current`, `progress_total`, `season_current`, `rating`, `source` (`manual | letterboxd`), `updated_at`.
- `spotify_tracks`: `played_at` (PK), `track_id`, `title`, `artist`, `album`, `cover_url`, `duration_ms`.
- `notes`: `id`, `content`, `tags_json`, `pinned`, `archived`, `promoted_task_id` (FK -> `tasks`), `created_at`, `updated_at`.
- `focus_sessions`: `id`, `task_id` (FK -> `tasks`), `planned_min`, `actual_min`, `started_at`, `ended_at`, `completed`.
- `app_settings`: `key` (PK), `value_json`, `updated_at` (preferências não-sensíveis; segredos vão sempre no `keyring`).
- `notification_log`: `entity_type`, `entity_id`, `reminder_key`, `fired_at` (garante envio único por lembrete).
- `search_index` (`FTS5`): índice virtual sincronizado via triggers sobre `tasks (title, next_action, subject)` e `notes (content)`.

---

## 5. Direção Visual (Dark-First Bento)

- **Tema único na v1:** Modo escuro calmo, de baixo cansaço visual para ficar aberto o dia todo.
- **Tokens base:**
  - Fundo da janela (`--bg-canvas`): `#0B0D10`
  - Superfície dos cards Bento (`--bg-surface`): `#13161C`
  - Superfície elevada / hover / modal (`--bg-elevated`): `#1B2029`
  - Bordas sutis (`--border-subtle`): `rgba(255, 255, 255, 0.07)`
  - Texto primário (`--text-primary`): `#F3F5F8`
  - Texto secundário (`--text-secondary`): `#94A0B4`
  - Acento principal / foco (`--accent-focus`): `#7C9BFF`
  - Atenção gentil / prazos (`--accent-warn`): `#F2B866` (evitar vermelho agressivo para tarefas atrasadas)
  - Sucesso / sync / Spotify tocando (`--accent-ok`): `#5ED1A3`
- **Tipografia:**
  - UI principal: `Plus Jakarta Sans`
  - Destaque editorial sutil em títulos (ex.: cabeçalho do dia): `Newsreader` ou `Instrument Serif` (itálico)
  - Números/timers/datas: `JetBrains Mono` / `tabular-nums`
- **Estética dos Cards:** Cantos bem arredondados (`rounded-2xl` / `20–24px`), respiro generoso, hierarquia clara e no máximo 5 cards no Dashboard principal.

---

## 6. Estrutura de Diretórios Planejada

```text
e:\MyHub\
├── AGENTS.md                     # Este arquivo (contexto e regras do projeto)
├── package.json
├── vite.config.ts
├── tsconfig.json
├── index.html                    # Janela principal
├── quick-capture.html            # Entrypoint leve da janela flutuante global
├── src/
│   ├── styles/theme.css          # Tokens Dark-first e tipografia
│   ├── lib/tauri.ts              # Wrappers tipados sobre invoke() e eventos Tauri
│   ├── components/layout/        # AppShell (5 abas + Spotify pill + Ctrl+K), CommandPalette
│   └── features/
│       ├── dashboard/            # DashboardPage (Bento enxuto de 5 cards)
│       ├── tasks/                # TasksPage, TaskDrawer, DailySweepModal
│       ├── focus/                # FocusOverlay (Pomodoro + Próxima Ação + Capturar distração)
│       ├── calendar/             # CalendarPage (Semana/Mês + Google Calendar)
│       ├── media/                # MediaPage (Livros, Séries, Letterboxd, Spotify)
│       ├── notes/                # BrainDumpPage (FTS5 + promover para tarefa)
│       ├── quick-capture/        # QuickCaptureApp (janela Ctrl+Shift+Space)
│       └── settings/             # SettingsPage (OAuth, Letterboxd, Turso, Backup, Atalhos)
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/default.json
    └── src/
        ├── main.rs / lib.rs
        ├── db/                   # libSQL local/Turso replica, migrations.sql, FTS5, backup JSON
        ├── commands/             # IPC commands: tasks, calendar, media, notes, integrations
        ├── integrations/         # oauth (loopback + PKCE + keyring), google_calendar, spotify, letterboxd
        └── desktop/              # tray, quick_capture window, scheduler (sync + notificações)
```

---

## 7. Fases de Implementação Planejadas

Implementar de forma incremental, validando build e testes ao final de cada fase:

1. **Fase 1 — Fundação & Banco:** Scaffold Tauri v2 + React 19 + Tailwind v4, sistema de tema Dark-first, camada `libSQL` local + migrações + `FTS5`, e System Tray básico.
2. **Fase 2 — Núcleo TDAH:** CRUD completo de Tarefas/Entregas (`Próxima ação`, contextos, **Varredura do dia**), Brain Dump com busca `FTS5` e promoção para tarefa, janela flutuante global (`Ctrl+Shift+Space`) e Overlay do **Modo Foco**.
3. **Fase 3 — Dashboard Bento & Mídia:** Dashboard Bento enxuto (5 cards), módulo de Livros (**Open Library**), Séries (**TVMaze**) e sincronização automática de Filmes via **Letterboxd RSS**.
4. **Fase 4 — Integrações OAuth2, Agenda & Notificações:** Servidor loopback OAuth2 + `keyring`, sincronização bidirecional **Google Calendar** (visões Semana/Mês), **Spotify** (tocando agora + recentes) e agendador Rust de notificações nativas.
5. **Fase 5 — Turso Cloud Sync, Backup & Polimento:** Embedded Replica Turso, Export/Import JSON, Command Palette (`Ctrl+K`), testes automatizados completos e validação de performance/memória.

---

## 8. Ambiente Local e Verificação (Windows 11 x64)

O ambiente nesta máquina já foi preparado e validado:
- **OS:** Windows 11 Home (x64) com **WebView2 Runtime** presente.
- **Node.js:** `v22.24.0` (`npm 10.9.9`)
- **pnpm:** `12.29.0` (política PowerShell `CurrentUser` configurada como `RemoteSigned`)
- **Rust:** `1.100.1` (`stable-x86_64-pc-windows-msvc`, `rustc` e `cargo`)
- **MSVC:** Visual Studio C++ Build Tools instalado e validado com compilação/linkagem nativa (`link.exe`).

### Comandos de Verificação Esperados (após scaffold)
- **Backend Rust:** `cargo test` e `cargo clippy` dentro de `src-tauri/`
- **Frontend:** `pnpm typecheck` (`tsc --noEmit`) e `pnpm test` (Vitest)
- **Execução Dev:** `pnpm tauri dev`
- **Build Desktop:** `pnpm tauri build --debug` (ou release)

### Regras para Agentes que Trabalharem Neste Repo
- Nunca armazene tokens OAuth ou chaves do Turso em arquivos JSON, SQLite ou `localStorage` — use sempre o `keyring` do Rust.
- Nunca adicione módulos fora do escopo da v1 (Finanças, Hábitos, Light Mode) sem pedido explícito do usuário.
- Mantenha toda chamada externa de API/RSS/OAuth no backend Rust para preservar segurança, performance e funcionamento offline-first.
- Escreva toda a interface voltada ao usuário em **Português do Brasil (`pt-BR`)** com tom calmo, direto e sem culpa.
