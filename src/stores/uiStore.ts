import { create } from "zustand";

export type Page = "inicio" | "tarefas" | "agenda" | "midia" | "brain-dump" | "ajustes";
export type MediaKind = "book" | "series" | "movie" | "game" | "music";

interface UIState {
  page: Page;
  navigate: (page: Page) => void;
  selectedTaskId: string | null;
  openTask: (id: string) => void;
  closeTask: () => void;
  highlightedNoteId: string | null;
  highlightNote: (id: string) => void;
  clearHighlight: () => void;
  sweepModalOpen: boolean;
  setSweepModalOpen: (open: boolean) => void;
  searchOpen: boolean;
  setSearchOpen: (open: boolean) => void;
  media: MediaKind;
  setMedia: (media: MediaKind) => void;
}

export const useUIStore = create<UIState>((set) => ({
  page: "inicio",
  navigate: (page) => set({ page, selectedTaskId: null, highlightedNoteId: null }),
  selectedTaskId: null,
  openTask: (selectedTaskId) => set({
    page: "tarefas", selectedTaskId, searchOpen: false, highlightedNoteId: null, sweepModalOpen: false,
  }),
  closeTask: () => set({ selectedTaskId: null }),
  highlightedNoteId: null,
  highlightNote: (highlightedNoteId) => set({
    page: "brain-dump", highlightedNoteId, searchOpen: false, selectedTaskId: null, sweepModalOpen: false,
  }),
  clearHighlight: () => set({ highlightedNoteId: null }),
  sweepModalOpen: false,
  setSweepModalOpen: (sweepModalOpen) => set({ sweepModalOpen }),
  searchOpen: false,
  setSearchOpen: (searchOpen) => set({ searchOpen }),
  media: "book",
  setMedia: (media) => set({ media }),
}));
