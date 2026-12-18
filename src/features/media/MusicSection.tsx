import { formatDateTime } from "@/lib/dates";
import { useDataMutation, useRecentTracks, useSpotifyNowPlaying, useSpotifyStatus } from "@/lib/queryKeys";
import { spotifySyncRecent, type SpotifyNowPlaying, type SpotifyTrack } from "@/lib/tauri";
import { useUIStore } from "@/stores/uiStore";
import { MediaCover } from "./MediaCover";

function duration(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return [Math.floor(seconds / 60), seconds % 60].map((n) => String(n).padStart(2, "0")).join(":");
}

// A pílula já atualiza a consulta compartilhada enquanto a janela está visível.
function usePlayback() {
  const status = useSpotifyStatus();
  const connected = status.data?.connected === true;
  const current = useSpotifyNowPlaying(connected, false);
  return { status, current, track: connected && !current.isError ? current.data : null };
}

function ConnectSpotify() {
  const navigate = useUIStore((state) => state.navigate);
  return <button className="action" onClick={() => navigate("ajustes")}>Conectar Spotify</button>;
}

function Track({ track, compact = false }: { track: SpotifyTrack | SpotifyNowPlaying; compact?: boolean }) {
  const { title, artist, album, durationMs } = track;
  const recent = "playedAt" in track;
  return (
    <div className="flex min-w-0 items-center gap-4">
      <MediaCover {...track} square compact={recent && !compact} />
      <div className="min-w-0 flex-1">
        {!recent ? <p className={track.isPlaying ? "text-xs text-ok" : "text-xs"}>
          {track.isPlaying ? "Tocando agora" : "Pausado"}
        </p> : compact && <p className="text-xs">Última ouvida</p>}
        <h3 className="truncate font-semibold" title={title}>{title}</h3>
        <p className="truncate text-[13px]" title={artist}>{artist}</p>
        {!compact && album && <p className="truncate text-xs" title={album}>{album}</p>}
        {compact && recent && <time className="text-xs text-secondary" dateTime={track.playedAt}>
          {formatDateTime(track.playedAt)}
        </time>}
        {!compact && !recent && durationMs != null && <p className="mt-2 font-mono text-xs tabular-nums">
          {track.progressMs != null && `${duration(track.progressMs)} / `}{duration(durationMs)}
        </p>}
      </div>
      {recent && !compact && <div className="text-right font-mono text-xs text-secondary tabular-nums">
        {durationMs != null && <div>{duration(durationMs)}</div>}
        <time dateTime={track.playedAt}>{formatDateTime(track.playedAt)}</time>
      </div>}
    </div>
  );
}

export function MusicNow() {
  const { status, current, track } = usePlayback();
  const history = useRecentTracks(1);
  const item = track ?? history.data?.[0];
  return (
    <div className="mt-4">
      {item ? <Track track={item} compact />
        : status.isPending || current.isLoading || history.isPending ? <p>Carregando música…</p>
        : history.isError ? <p>Histórico indisponível no momento.</p>
        : <div className="flex flex-wrap items-center gap-3">
            <p>Nenhuma música recente.</p>
            {status.data?.connected === false && <ConnectSpotify />}
          </div>}
    </div>
  );
}

export function MusicSection() {
  const { status, current, track } = usePlayback();
  const history = useRecentTracks(20);
  const sync = useDataMutation(() => spotifySyncRecent(), "spotify");
  return (
    <div className="grid min-w-0 gap-5">
      <section className="panel min-w-0" aria-label="Spotify">
        {status.isPending ? <p>Consultando Spotify…</p>
          : status.isError ? <p role="alert">Não foi possível consultar a conexão com o Spotify.</p>
          : !status.data.connected ? <div className="flex flex-wrap items-center justify-between gap-3">
              <p>Conecte o Spotify nos Ajustes para acompanhar suas músicas.</p>
              <ConnectSpotify />
            </div>
          : <>
              <div className="flex items-center justify-between gap-4">
                {track ? <Track track={track} /> : <p>{current.isLoading ? "Consultando reprodução…"
                  : current.isError ? "Reprodução indisponível no momento." : "Nenhuma faixa tocando agora."}</p>}
                <button className="action" disabled={sync.isPending} onClick={() => sync.mutate(undefined)}>
                  {sync.isPending ? "Atualizando…" : "Atualizar recentes"}
                </button>
              </div>
              {sync.isError && <p className="mt-3 text-sm" role="alert">Não foi possível atualizar o histórico agora.</p>}
              {sync.isSuccess && <p className="mt-3 text-sm text-ok" role="status">Histórico atualizado.</p>}
            </>}
      </section>
      <section className="panel min-w-0" aria-label="Histórico recente">
        <h2 className="panel-heading mb-3">Histórico recente</h2>
        {history.isPending ? <p>Carregando histórico…</p>
          : history.isError ? <p role="alert">Não foi possível carregar o histórico local.</p>
          : history.data.length === 0 ? <p>Nenhuma música recente.</p>
          : <ol className="divide-y divide-subtle">
              {history.data.map((item) => <li key={item.playedAt} className="py-3 last:pb-0">
                <Track track={item} />
              </li>)}
            </ol>}
      </section>
    </div>
  );
}
