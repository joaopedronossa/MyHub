import { useState } from "react";
import { Choices } from "@/components/Choices";
import {
  useDataMutation, useGameNow, useGames, useGamesNowPlaying, useSteamStatus, useXboxStatus,
} from "@/lib/queryKeys";
import {
  steamSync, xboxSync,
  type GameItem, type GameNowPlaying, type GameSource, type GameSyncSummary, type MediaStatus,
} from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { GameDrawer, gameStatusLabels } from "./GameDrawer";
import { MediaCover } from "./MediaCover";

const playedDate = new Intl.DateTimeFormat("pt-BR", { dateStyle: "short" });

type GameStatusFilter = "all" | Exclude<MediaStatus, "done">;

const statusFilterOptions: readonly GameStatusFilter[] = ["all", "active", "queue", "paused"];

const statusFilterLabels: Record<GameStatusFilter, string> = {
  all: "Todos",
  active: "Jogando",
  queue: "Quero jogar",
  paused: "Pausados",
};

const sourceLabels: Record<GameSource | "all", string> = {
  all: "Todas",
  steam: "Steam",
  xbox: "Xbox",
  manual: "Manual",
};

function formatPlaytime(minutes: number) {
  if (minutes < 60) return `${minutes} min`;
  return `${(minutes / 60).toLocaleString("pt-BR", { maximumFractionDigits: 1 })} h`;
}

function formatSyncMessage(label: string, summary: GameSyncSummary) {
  const plural = summary.fetchedCount === 1 ? "jogo sincronizado" : "jogos sincronizados";
  const added = summary.insertedCount === 1 ? "1 novo" : `${summary.insertedCount} novos`;
  return `${label}: ${summary.fetchedCount} ${plural} (${added}).`;
}

function LiveGameRow({ playing, compact = false }: { playing: GameNowPlaying; compact?: boolean }) {
  return (
    <div className="flex min-w-0 items-center gap-4">
      <MediaCover title={playing.title} coverUrl={playing.coverUrl} compact={compact} />
      <div className="min-w-0 flex-1">
        <p className="text-xs text-ok">
          Jogando agora · {playing.source === "steam" ? "Steam" : "Xbox"}
        </p>
        <h3 className="truncate font-semibold" title={playing.title}>{playing.title}</h3>
        {playing.platform && <p className="truncate text-[13px]">{playing.platform}</p>}
        {playing.detail && <p className="mt-0.5 truncate text-xs">{playing.detail}</p>}
      </div>
    </div>
  );
}

function GameCard({ item, onEdit }: { item: GameItem; onEdit?: () => void }) {
  const compact = !onEdit;
  const {
    title, source, platform, status, playtimeMinutes, playtimeRecentMinutes,
    achievementsUnlocked, achievementsTotal, gamerscoreCurrent, gamerscoreTotal,
    rating, lastPlayedAt,
  } = item;
  const hasAchievements = achievementsUnlocked != null && achievementsTotal != null && achievementsTotal > 0;
  const achievementPct = hasAchievements ? Math.round((achievementsUnlocked / achievementsTotal) * 100) : 0;

  return (
    <article aria-label={title} className={`flex min-w-0 gap-4 ${compact ? "mt-4" : "panel"}`}>
      <MediaCover title={title} coverUrl={item.coverUrl} compact={compact} />
      <div className="min-w-0 flex-1">
        {!compact && (
          <div className="mb-1.5 flex flex-wrap items-center gap-2 text-xs">
            <span className={status === "active" ? "text-ok" : "text-secondary"}>{gameStatusLabels[status]}</span>
            <span className="rounded-md bg-elevated px-2 py-0.5 text-secondary">{sourceLabels[source]}</span>
          </div>
        )}
        <h3 title={title} className="line-clamp-2 font-semibold wrap-anywhere">{title}</h3>
        {platform && (
          <p className="mt-0.5 truncate text-[13px]">
            {compact ? `${sourceLabels[source]} · ${platform}` : platform}
          </p>
        )}
        <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
          {playtimeMinutes > 0 && (
            <span className="font-mono tabular-nums">{formatPlaytime(playtimeMinutes)}</span>
          )}
          {playtimeRecentMinutes > 0 && (
            <span className="font-mono text-focus tabular-nums">
              +{formatPlaytime(playtimeRecentMinutes)} (2 sem)
            </span>
          )}
          {gamerscoreCurrent != null && gamerscoreTotal != null && gamerscoreTotal > 0 && (
            <span className="font-mono text-ok tabular-nums">
              {gamerscoreCurrent.toLocaleString("pt-BR")} / {gamerscoreTotal.toLocaleString("pt-BR")} G
            </span>
          )}
          {rating != null && (
            <span className="font-mono text-warn tabular-nums">{rating.toLocaleString("pt-BR")} / 5</span>
          )}
          {lastPlayedAt && (
            <time dateTime={lastPlayedAt}>{playedDate.format(new Date(lastPlayedAt))}</time>
          )}
        </div>
        {hasAchievements && (
          <div className="mt-2 w-full max-w-xs">
            <div className="mb-1 h-1 overflow-hidden rounded-full bg-elevated">
              <div className="h-full rounded-full bg-focus" style={{ width: `${Math.min(achievementPct, 100)}%` }} />
            </div>
            <span className="font-mono text-xs tabular-nums">
              {achievementsUnlocked} / {achievementsTotal} conquistas · {achievementPct}%
            </span>
          </div>
        )}
        {onEdit && (
          <div className="mt-2 flex items-center justify-end">
            <button className="text-action" onClick={onEdit}>Editar</button>
          </div>
        )}
      </div>
    </article>
  );
}

export function GameNow() {
  const navigate = useUIStore((state) => state.navigate);
  const steam = useSteamStatus();
  const xbox = useXboxStatus();
  const anyConnected = steam.data?.connected === true || xbox.data?.connected === true;
  const live = useGamesNowPlaying(anyConnected, false);
  const game = useGameNow();
  const active = live.data?.[0];

  if (active) {
    return <div className="mt-4"><LiveGameRow playing={active} compact /></div>;
  }
  if (game.isPending) return <p className="mt-5">Carregando jogos…</p>;
  if (game.isError) return <p className="mt-5">Jogos indisponíveis no momento.</p>;
  if (game.data) return <GameCard key={game.data.id} item={game.data} />;
  return (
    <div className="mt-4 flex flex-wrap items-center gap-3">
      <p>Nenhum jogo registrado.</p>
      {!anyConnected && (
        <button className="action" onClick={() => navigate("ajustes")}>Conectar Steam ou Xbox</button>
      )}
    </div>
  );
}

export function GamesSection() {
  const navigate = useUIStore((state) => state.navigate);
  const [statusFilter, setStatusFilter] = useState<GameStatusFilter>("all");
  const [sourceFilter, setSourceFilter] = useState<GameSource | "all">("all");
  const [drawer, setDrawer] = useState<GameItem | "new" | null>(null);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");

  const steam = useSteamStatus();
  const xbox = useXboxStatus();
  const steamConnected = steam.data?.connected === true;
  const xboxConnected = xbox.data?.connected === true;
  const live = useGamesNowPlaying(steamConnected || xboxConnected, false);
  const library = useGames();

  const syncSteam = useDataMutation(() => steamSync(), "games");
  const syncXbox = useDataMutation(() => xboxSync(), "games");

  const items = library.data ?? [];
  const visible = items.filter((item) =>
    (statusFilter === "all" || item.status === statusFilter)
    && (sourceFilter === "all" || item.source === sourceFilter));

  function reveal(item: GameItem) {
    if (statusFilter !== "all" && statusFilter !== item.status) setStatusFilter("all");
    if (sourceFilter !== "all" && sourceFilter !== item.source) setSourceFilter("all");
  }

  function handleSync(provider: "steam" | "xbox") {
    setNotice("");
    setError("");
    if (provider === "steam") {
      syncSteam.mutate(undefined, {
        onSuccess: (summary) => setNotice(formatSyncMessage("Steam", summary)),
        onError: () => setError("Não foi possível sincronizar a Steam agora. Seus jogos locais foram preservados."),
      });
    } else {
      syncXbox.mutate(undefined, {
        onSuccess: (summary) => setNotice(formatSyncMessage("Xbox", summary)),
        onError: () => setError("Não foi possível sincronizar o Xbox agora. Seus jogos locais foram preservados."),
      });
    }
  }

  return (
    <div className="grid min-w-0 gap-5">
      <section className="panel grid min-w-0 gap-4" aria-label="Contas de jogos">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="grid gap-1 text-[13px]">
            {!steamConnected && !xboxConnected ? (
              <p>Conecte sua conta Steam ou Xbox nos Ajustes para puxar jogos, tempo jogado e conquistas.</p>
            ) : (
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
                {steamConnected && (
                  <span>
                    <span className="text-ok">Steam</span> · {steam.data?.personaName ?? steam.data?.steamId}
                  </span>
                )}
                {xboxConnected && (
                  <span>
                    <span className="text-ok">Xbox</span> · {xbox.data?.gamertag ?? xbox.data?.xuid}
                    {xbox.data?.gamerscore != null && (
                      <> · <span className="font-mono tabular-nums">{xbox.data.gamerscore.toLocaleString("pt-BR")} G</span></>
                    )}
                  </span>
                )}
              </div>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {steamConnected && (
              <button className="action" disabled={syncSteam.isPending} onClick={() => handleSync("steam")}>
                {syncSteam.isPending ? "Sincronizando Steam…" : "Sincronizar Steam"}
              </button>
            )}
            {xboxConnected && (
              <button className="action" disabled={syncXbox.isPending} onClick={() => handleSync("xbox")}>
                {syncXbox.isPending ? "Sincronizando Xbox…" : "Sincronizar Xbox"}
              </button>
            )}
            {(!steamConnected || !xboxConnected) && (
              <button className="action" onClick={() => navigate("ajustes")}>
                {steamConnected || xboxConnected ? "Configurar contas" : "Conectar Steam ou Xbox"}
              </button>
            )}
            <button className="action" onClick={() => setDrawer("new")}>Adicionar manualmente</button>
          </div>
        </div>
        {live.data && live.data.length > 0 && (
          <div className="grid gap-3 border-t border-subtle pt-4 md:grid-cols-2">
            {live.data.map((playing) => (
              <LiveGameRow key={`${playing.source}-${playing.externalId ?? playing.title}`} playing={playing} compact />
            ))}
          </div>
        )}
        {notice && <p role="status" className="text-sm text-ok">{notice}</p>}
        {error && <p role="alert" className="text-sm">{error}</p>}
      </section>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <Choices<GameStatusFilter> label="Filtrar jogos por status" options={statusFilterOptions}
          labels={statusFilterLabels} value={statusFilter} onChange={setStatusFilter} />
        <Choices<GameSource | "all"> label="Filtrar jogos por origem" options={["all", "steam", "xbox", "manual"]}
          labels={sourceLabels} value={sourceFilter} onChange={setSourceFilter} />
      </div>

      {library.isPending ? <p>Carregando biblioteca de jogos…</p>
        : library.isError ? <p role="alert">Não foi possível carregar os jogos.</p>
        : !visible.length ? <p>{items.length ? "Nenhum jogo neste filtro." : "Nenhum jogo registrado."}</p>
        : <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            {visible.map((item) => <GameCard key={item.id} item={item} onEdit={() => setDrawer(item)} />)}
          </div>}

      {drawer && (
        <GameDrawer item={drawer === "new" ? undefined : drawer}
          onClose={() => setDrawer(null)}
          onSaved={(item) => { reveal(item); setDrawer(null); }} />
      )}
    </div>
  );
}
