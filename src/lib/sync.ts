import { useEffect, useState } from "react";
import { localDay } from "./dates";
import { useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./tauri";
import { invalidateData, type Entity } from "./queryKeys";

type DataChanged = { entity: Entity };

export function useToday() {
  const [today, setToday] = useState(() => localDay(new Date()));
  useEffect(() => {
    let timer: number;
    function refresh() {
      window.clearTimeout(timer);
      const day = localDay(new Date());
      setToday(day);
      timer = window.setTimeout(refresh, Math.max(1, localDay(day, 1).getTime() - Date.now()));
    }
    refresh();
    document.addEventListener("visibilitychange", refresh);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, []);
  return today;
}

export function useRealtimeSync() {
  const client = useQueryClient();
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const subscription = listen<DataChanged>("myhub://data-changed", ({ payload }) => {
      void invalidateData(client, payload.entity);
    }).catch((error) => console.error("Não foi possível acompanhar as alterações.", error));
    return () => { void subscription.then((unlisten) => unlisten?.()); };
  }, [client]);

  // As visões usam o calendário local mesmo quando o app passa a noite na bandeja.
  useEffect(() => {
    let timer: number;
    function schedule() {
      const midnight = new Date().setHours(24, 0, 0, 0);
      timer = window.setTimeout(() => {
        void invalidateData(client, "tasks");
        schedule();
      }, Math.max(1, midnight - Date.now()));
    }
    schedule();
    return () => window.clearTimeout(timer);
  }, [client]);
}
