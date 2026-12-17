import { useEffect, type ReactNode } from "react";
import { Search, Settings } from "lucide-react";
import { useUIStore } from "@/stores/uiStore";
import { useFocusStore } from "@/stores/focusStore";
import { useHealth } from "@/lib/health";
import { QuickSearchDialog } from "./QuickSearchDialog";

const navigation = [
  ["inicio", "Início"],
  ["tarefas", "Tarefas"],
  ["agenda", "Agenda"],
  ["midia", "Mídia"],
  ["brain-dump", "Brain Dump"],
] as const;

function Brand() {
  return (
    <div className="flex items-center gap-1.5 text-xl font-bold tracking-tight">
      <svg aria-hidden="true" width="32" height="32" viewBox="0 0 32 32" className="text-focus">
        <path d="M7 23V9l9 9 9-9v14" fill="none" stroke="currentColor"
          strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" />
        <circle cx="16" cy="24" r="2" fill="currentColor" />
      </svg>
      <span className="hidden sm:inline">MyHub</span>
    </div>
  );
}

export function AppShell({ children }: { children: ReactNode }) {
  const page = useUIStore((state) => state.page);
  const navigate = useUIStore((state) => state.navigate);
  const searchOpen = useUIStore((state) => state.searchOpen);
  const setSearchOpen = useUIStore((state) => state.setSearchOpen);
  const health = useHealth();

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (useFocusStore.getState().isOpen) return;
      if (event.ctrlKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setSearchOpen(true);
      } else if (event.key === "Escape" && !event.isComposing) {
        setSearchOpen(false);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setSearchOpen]);

  return (
    <>
      <header className="border-b border-subtle">
        <div className="frame flex h-[72px] items-center gap-3 lg:gap-6 xl:gap-10">
          <Brand />
          <nav aria-label="Principal" className="flex gap-1 overflow-x-auto p-1.5">
            {navigation.map(([id, label]) => (
              <button key={id} className="nav-item" onClick={() => navigate(id)}
                aria-current={page === id ? "page" : undefined}>
                {label}
              </button>
            ))}
          </nav>
          <div className="ml-auto flex items-center gap-3 lg:gap-4">
            <button className="nav-item border border-subtle bg-surface text-[13px]"
              aria-label="Buscar" aria-keyshortcuts="Control+k" onClick={() => setSearchOpen(true)}>
              <Search size={16} />
              <span className="hidden md:inline">Buscar</span>
              <kbd className="ml-2 hidden rounded-md border border-strong px-1.5 text-[11px] md:inline">Ctrl+K</kbd>
            </button>
            <span role="status" aria-label={health.status} title={health.status}
              className={`size-2 rounded-full ${health.connected ? "bg-ok" : health.isError ? "bg-warn" : "bg-muted"}`} />
            <button className="icon-button" aria-label="Ajustes" title="Ajustes"
              aria-current={page === "ajustes" ? "page" : undefined} onClick={() => navigate("ajustes")}>
              <Settings size={19} />
            </button>
          </div>
        </div>
      </header>
      <main className="frame py-8">{children}</main>
      {searchOpen && <QuickSearchDialog />}
    </>
  );
}
