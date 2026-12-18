import { useUIStore } from "@/stores/uiStore";
import { useLiveActivity } from "./useLiveActivity";

export function ActivityPill() {
  const { activeGame, activeTrack } = useLiveActivity(true);
  const navigate = useUIStore((state) => state.navigate);
  const setMedia = useUIStore((state) => state.setMedia);

  if (activeGame) {
    const source = activeGame.source === "steam" ? "Steam" : "Xbox";
    const label = `${activeGame.title} · ${source}`;
    return (
      <button title={label} className="flex min-w-0 items-center gap-2 rounded-full border border-subtle
        bg-surface px-3 py-1.5 text-xs text-secondary hover:bg-elevated hover:text-primary"
        onClick={() => { setMedia("game"); navigate("midia"); }}>
        <span aria-hidden="true" className="size-1.5 shrink-0 rounded-full bg-ok" />
        <span className="max-w-44 truncate lg:max-w-56">{label}</span>
      </button>
    );
  }

  if (activeTrack) {
    const label = `${activeTrack.title} · ${activeTrack.artist}`;
    return (
      <button title={label} className="flex min-w-0 items-center gap-2 rounded-full border border-subtle
        bg-surface px-3 py-1.5 text-xs text-secondary hover:bg-elevated hover:text-primary"
        onClick={() => { setMedia("music"); navigate("midia"); }}>
        <span aria-hidden="true" className={`size-1.5 shrink-0 rounded-full ${activeTrack.isPlaying ? "bg-ok" : "bg-muted"}`} />
        <span className="max-w-44 truncate lg:max-w-56">{label}</span>
      </button>
    );
  }

  return null;
}
