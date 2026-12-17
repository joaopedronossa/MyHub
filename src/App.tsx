import { useState } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { AppShell } from "@/components/layout/AppShell";
import { DashboardPage } from "@/features/dashboard/DashboardPage";
import { TasksPage } from "@/features/tasks/TasksPage";
import { CalendarPage } from "@/features/calendar/CalendarPage";
import { MediaPage } from "@/features/media/MediaPage";
import { BrainDumpPage } from "@/features/notes/BrainDumpPage";
import { SettingsPage } from "@/features/settings/SettingsPage";
import { useUIStore } from "@/stores/uiStore";
import { useRealtimeSync } from "@/lib/sync";
import { useFocusStore } from "@/stores/focusStore";
import { FocusOverlay } from "@/features/focus/FocusOverlay";
import { DailySweepModal } from "@/features/tasks/DailySweepModal";

const pages = {
  inicio: DashboardPage,
  tarefas: TasksPage,
  agenda: CalendarPage,
  midia: MediaPage,
  "brain-dump": BrainDumpPage,
  ajustes: SettingsPage,
};

export default function App() {
  const [client] = useState(() => new QueryClient({
    defaultOptions: { queries: { retry: false, networkMode: "always" }, mutations: { networkMode: "always" } },
  }));
  return (
    <QueryClientProvider client={client}>
      <Workspace />
    </QueryClientProvider>
  );
}

function Workspace() {
  useRealtimeSync();
  const ActivePage = useUIStore((state) => pages[state.page]);
  const sweep = useUIStore((state) => state.sweepModalOpen);
  const isOpen = useFocusStore((state) => state.isOpen);
  return (
    <>
      <div hidden={isOpen} inert={isOpen}>
        <AppShell>
          <ActivePage />
          {sweep && <DailySweepModal />}
        </AppShell>
      </div>
      {isOpen && <FocusOverlay />}
    </>
  );
}
