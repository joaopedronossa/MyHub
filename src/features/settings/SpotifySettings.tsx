import { useSpotifyStatus } from "@/lib/queryKeys";
import { spotifyConnect, spotifyDisconnect, spotifySyncRecent } from "@/lib/tauri";
import { OAuthPanel, type AuthorizationProps } from "./OAuthPanel";

export function SpotifySettings(props: AuthorizationProps) {
  const status = useSpotifyStatus();
  return (
    <OAuthPanel {...props} name="Spotify" entity="spotify" status={status.data} isError={status.isError}
      connectLabel="Conectar Spotify" connect={spotifyConnect}
      syncLabel="Atualizar recentes" sync={async () => {
        await spotifySyncRecent();
        return "Histórico atualizado.";
      }}
      disconnect={spotifyDisconnect}
      disconnectNotice="Desconectar o Spotify remove o histórico de músicas deste computador." />
  );
}
