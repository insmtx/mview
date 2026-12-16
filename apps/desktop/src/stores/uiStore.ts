import { create } from "zustand";

/** 仅存放临时 UI 状态；业务数据由 TanStack Query 缓存，运行状态以 Rust Runtime 为准。 */
interface UiState {
  selectedSessionId: string | null;
  selectedSessionIds: string[];
  selectSession: (id: string | null) => void;
  toggleBatchSelection: (id: string) => void;
  clearBatchSelection: () => void;
}

export const useUiStore = create<UiState>((set) => ({
  selectedSessionId: null,
  selectedSessionIds: [],
  selectSession: (id) => set({ selectedSessionId: id }),
  toggleBatchSelection: (id) =>
    set((state) => ({
      selectedSessionIds: state.selectedSessionIds.includes(id)
        ? state.selectedSessionIds.filter((item) => item !== id)
        : [...state.selectedSessionIds, id],
    })),
  clearBatchSelection: () => set({ selectedSessionIds: [] }),
}));
