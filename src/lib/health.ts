import { useQuery } from "@tanstack/react-query";
import { healthCheck } from "@/lib/tauri";

export function useHealth() {
  const query = useQuery({
    queryKey: ["health"],
    queryFn: healthCheck,
    staleTime: 30_000,
  });
  const preview = query.data?.mode === "preview";
  const connected = !query.isError && !preview && query.data?.ok;
  const status = query.isPending ? "Verificando banco local…"
    : preview ? "Modo prévia"
    : connected ? "Conectado localmente"
    : "Banco local indisponível";

  return { ...query, preview, connected, status };
}
