import {
  useGamesNowPlaying, useSpotifyNowPlaying, useSpotifyStatus, useSteamStatus, useXboxStatus,
} from "@/lib/queryKeys";

export type LiveActivityKind = "game" | "music" | null;

export function useLiveActivity(poll = false) {
  const steam = useSteamStatus();
  const xbox = useXboxStatus();
  const spotify = useSpotifyStatus();

  const gamingConnected = steam.data?.connected === true || xbox.data?.connected === true;
  const spotifyConnected = spotify.data?.connected === true;

  const games = useGamesNowPlaying(gamingConnected, poll);
  const music = useSpotifyNowPlaying(spotifyConnected, poll);

  const activeGame = gamingConnected && !games.isError ? (games.data?.[0] ?? null) : null;
  const activeTrack = spotifyConnected && !music.isError ? (music.data ?? null) : null;

  // Em caso de conflito (jogando e ouvindo música ao mesmo tempo), prioridade ao jogo.
  const liveKind: LiveActivityKind = activeGame
    ? "game"
    : activeTrack?.isPlaying
      ? "music"
      : null;

  return {
    activeGame,
    activeTrack,
    liveKind,
    gamingConnected,
    spotifyConnected,
  };
}
