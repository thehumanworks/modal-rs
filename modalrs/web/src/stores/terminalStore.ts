import { create } from 'zustand';

interface TerminalTab {
  id: string;
  sandboxId: string;
  name: string;
  status: 'connecting' | 'connected' | 'disconnected' | 'reconnecting';
}

interface TerminalState {
  tabs: TerminalTab[];
  activeTabId: string | null;
  addTab: (sandboxId: string, name: string) => string;
  removeTab: (id: string) => void;
  setActiveTab: (id: string) => void;
  updateTabStatus: (id: string, status: TerminalTab['status']) => void;
}

let tabCounter = 0;

export const useTerminalStore = create<TerminalState>((set) => ({
  tabs: [],
  activeTabId: null,

  addTab: (sandboxId, name) => {
    const id = `tab-${++tabCounter}`;
    set(state => ({
      tabs: [...state.tabs, { id, sandboxId, name, status: 'connecting' }],
      activeTabId: id,
    }));
    return id;
  },

  removeTab: (id) => {
    set(state => {
      const newTabs = state.tabs.filter(t => t.id !== id);
      const newActive = state.activeTabId === id
        ? newTabs[newTabs.length - 1]?.id ?? null
        : state.activeTabId;
      return { tabs: newTabs, activeTabId: newActive };
    });
  },

  setActiveTab: (id) => set({ activeTabId: id }),

  updateTabStatus: (id, status) => {
    set(state => ({
      tabs: state.tabs.map(t => t.id === id ? { ...t, status } : t),
    }));
  },
}));
