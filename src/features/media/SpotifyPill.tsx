import { useSpotifyNowPlaying, useSpotifyStatus } from "@/lib/queryKeys";
import { useUIStore } from "@/stores/uiStore";

export function SpotifyPill() {
  const status = useSpotifyStatus();
  const connected = status.data?.connected === true;
  const current = useSpotifyNowPlaying(connected);
  const navigate = useUIStore((state) => state.navigate);
  const setMedia = useUIStore((state) => state.setMedia);
  const track = current.data;
  if (!connected || !track || current.isError) return null;

  const label = `${track.title} · ${track.artist}`;
  return (
    <button title={label} className="flex min-w-0 items-center gap-2 rounded-full border border-subtle
      bg-surface px-3 py-1.5 text-xs text-secondary hover:bg-elevated hover:text-primary"
      onClick={() => { setMedia("music"); navigate("midia"); }}>
      <span aria-hidden="true" className={`size-1.5 shrink-0 rounded-full ${track.isPlaying ? "bg-ok" : "bg-muted"}`} />
      <span className="max-w-44 truncate lg:max-w-56">{label}</span>
    </button>
  );
}
