import { create } from 'zustand';
import { persist } from 'zustand/middleware';

interface AuthState {
  tokenId: string | null;
  tokenSecret: string | null;
  setCredentials: (tokenId: string, tokenSecret: string) => void;
  clearCredentials: () => void;
  getToken: () => string | null;
}

export const useAuthStore = create<AuthState>()(
  persist(
    (set, get) => ({
      tokenId: null,
      tokenSecret: null,
      setCredentials: (tokenId, tokenSecret) => set({ tokenId, tokenSecret }),
      clearCredentials: () => set({ tokenId: null, tokenSecret: null }),
      getToken: () => {
        const { tokenId, tokenSecret } = get();
        return tokenId && tokenSecret ? `${tokenId}:${tokenSecret}` : null;
      },
    }),
    { name: 'modal-auth' }
  )
);
