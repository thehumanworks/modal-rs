import { useAuthStore } from '../stores/authStore';

const API_BASE = '/api';

async function fetchWithAuth(path: string, options: RequestInit = {}) {
  const token = useAuthStore.getState().getToken();
  if (!token) throw new Error('Not authenticated');

  const res = await fetch(`${API_BASE}${path}`, {
    ...options,
    headers: {
      'Authorization': `Bearer ${token}`,
      'Content-Type': 'application/json',
      ...options.headers,
    },
  });

  if (!res.ok) {
    const error = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(error.error || 'Request failed');
  }

  return res.json();
}

export interface Sandbox {
  id: string;
  name: string | null;
  created_at: number;
  status: 'running' | 'finished';
}

export interface LocalConfig {
  token_id: string;
  token_secret: string;
  source: string;
}

async function fetchLocalConfig(): Promise<LocalConfig | null> {
  const res = await fetch(`${API_BASE}/auth/local-config`);
  if (res.status === 204) return null;
  if (!res.ok) {
    const error = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(error.error || 'Failed to load local config');
  }
  return res.json();
}

export const api = {
  listSandboxes: (): Promise<Sandbox[]> => fetchWithAuth('/sandboxes'),

  getSandbox: (id: string) => fetchWithAuth(`/sandboxes/${id}`),

  terminateSandbox: (id: string) => fetchWithAuth(`/sandboxes/${id}/terminate`, { method: 'POST' }),

  validateToken: () => fetchWithAuth('/auth/validate', { method: 'POST' }),

  getLocalConfig: (): Promise<LocalConfig | null> => fetchLocalConfig(),

  getWebSocketUrl: (sandboxId: string, cols: number, rows: number): string => {
    const token = useAuthStore.getState().getToken();
    const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    return `${protocol}//${window.location.host}/api/sandboxes/${sandboxId}/shell?token=${encodeURIComponent(token!)}&cols=${cols}&rows=${rows}`;
  },
};
