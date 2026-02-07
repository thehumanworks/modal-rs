import { create } from 'zustand';
import { persist } from 'zustand/middleware';

interface AuthState {
  tokenId: string | null;
  tokenSecret: string | null;
  source: 'manual' | 'config' | null;
  setCredentials: (tokenId: string, tokenSecret: string, source?: 'manual' | 'config') => void;
  clearCredentials: () => void;
  getToken: () => string | null;
}

export const useAuthStore = create<AuthState>()(
  persist(
    (set, get) => ({
      tokenId: null,
      tokenSecret: null,
      source: null,
      setCredentials: (tokenId, tokenSecret, source = 'manual') =>
        set({ tokenId, tokenSecret, source }),
      clearCredentials: () => set({ tokenId: null, tokenSecret: null, source: null }),
      getToken: () => {
        const { tokenId, tokenSecret } = get();
        return tokenId && tokenSecret ? `${tokenId}:${tokenSecret}` : null;
      },
    }),
    { name: 'modal-auth' }
  )
);
