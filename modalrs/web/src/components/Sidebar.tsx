import { useCallback, useEffect, useState } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import { api, type Sandbox } from '../api/client';
import { useTerminalStore } from '../stores/terminalStore';
import { useAuthStore } from '../stores/authStore';

export function Sidebar() {
  const [sandboxes, setSandboxes] = useState<Sandbox[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const token = useAuthStore(s => s.getToken());
  const addTab = useTerminalStore(s => s.addTab);

  const refresh = useCallback(async () => {
    if (!token) return;
    setLoading(true);
    setError(null);
    try {
      const data = await api.listSandboxes();
      setSandboxes(data.filter(s => s.status === 'running'));
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to load');
    } finally {
      setLoading(false);
    }
  }, [token]);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const handleConnect = (sandbox: Sandbox) => {
    const name = sandbox.name || sandbox.id.slice(0, 12);
    addTab(sandbox.id, name);
  };

  if (!token) {
    return (
      <div className="flex flex-col items-center justify-center h-full p-6 text-center">
        <motion.div
          initial={{ opacity: 0, y: 10 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.3 }}
        >
          <div className="w-12 h-12 mx-auto mb-4 rounded-xl bg-terminal-elevated flex items-center justify-center">
            <svg
              className="w-6 h-6 text-terminal-subtle"
              fill="none"
              stroke="currentColor"
              viewBox="0 0 24 24"
            >
              <path
                strokeLinecap="round"
                strokeLinejoin="round"
                strokeWidth={1.5}
                d="M15.75 5.25a3 3 0 013 3m3 0a6 6 0 01-7.029 5.912c-.563-.097-1.159.026-1.563.43L10.5 17.25H8.25v2.25H6v2.25H2.25v-2.818c0-.597.237-1.17.659-1.591l6.499-6.499c.404-.404.527-1 .43-1.563A6 6 0 1121.75 8.25z"
              />
            </svg>
          </div>
          <p className="text-terminal-subtle text-sm">
            Configure your API token in settings to view sandboxes
          </p>
        </motion.div>
      </div>
    );
  }

  return (
    <div className="flex flex-col h-full">
      {/* Header */}
      <div className="p-4 border-b border-terminal-border/50">
        <div className="flex justify-between items-center">
          <span className="font-medium text-terminal-bright text-sm uppercase tracking-wider">
            Sandboxes
          </span>
          <motion.button
            whileHover={{ scale: 1.05 }}
            whileTap={{ scale: 0.95 }}
            onClick={refresh}
            disabled={loading}
            className="btn-terminal text-xs"
          >
            {loading ? (
              <motion.span
                animate={{ rotate: 360 }}
                transition={{ duration: 1, repeat: Infinity, ease: 'linear' }}
                className="inline-block"
              >
                <svg className="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    strokeWidth={2}
                    d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"
                  />
                </svg>
              </motion.span>
            ) : (
              'Refresh'
            )}
          </motion.button>
        </div>
      </div>

      {/* Error message */}
      <AnimatePresence>
        {error && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: 'auto' }}
            exit={{ opacity: 0, height: 0 }}
            className="px-4 py-3 bg-accent-error/10 border-b border-accent-error/20"
          >
            <p className="text-accent-error text-sm">{error}</p>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Sandbox list */}
      <div className="flex-1 overflow-y-auto">
        <AnimatePresence mode="popLayout">
          {sandboxes.map((sandbox, index) => (
            <motion.button
              key={sandbox.id}
              initial={{ opacity: 0, x: -20 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0, x: -20 }}
              transition={{ duration: 0.2, delay: index * 0.05 }}
              onClick={() => handleConnect(sandbox)}
              className="sidebar-item"
            >
              <div className="flex items-center gap-3">
                <span className="status-dot status-dot-connected" />
                <span className="text-terminal-text font-medium truncate">
                  {sandbox.name || sandbox.id.slice(0, 12)}
                </span>
              </div>
              <div className="sidebar-item-id text-xs text-terminal-muted mt-1 font-mono truncate pl-5">
                {sandbox.id}
              </div>
            </motion.button>
          ))}
        </AnimatePresence>

        {/* Empty state */}
        {sandboxes.length === 0 && !loading && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ delay: 0.2 }}
            className="flex flex-col items-center justify-center py-12 px-4 text-center"
          >
            <div className="w-12 h-12 mb-4 rounded-xl bg-terminal-elevated flex items-center justify-center">
              <svg
                className="w-6 h-6 text-terminal-subtle"
                fill="none"
                stroke="currentColor"
                viewBox="0 0 24 24"
              >
                <path
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  strokeWidth={1.5}
                  d="M6.75 7.5l3 2.25-3 2.25m4.5 0h3m-9 8.25h13.5A2.25 2.25 0 0021 18V6a2.25 2.25 0 00-2.25-2.25H5.25A2.25 2.25 0 003 6v12a2.25 2.25 0 002.25 2.25z"
                />
              </svg>
            </div>
            <p className="text-terminal-subtle text-sm">No running sandboxes</p>
            <p className="text-terminal-muted text-xs mt-1">
              Start a sandbox using the CLI
            </p>
          </motion.div>
        )}

        {/* Loading skeleton */}
        {loading && sandboxes.length === 0 && (
          <div className="p-4 space-y-3">
            {[1, 2, 3].map((i) => (
              <motion.div
                key={i}
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                transition={{ delay: i * 0.1 }}
                className="animate-pulse"
              >
                <div className="flex items-center gap-3">
                  <div className="w-2 h-2 rounded-full bg-terminal-muted" />
                  <div className="h-4 bg-terminal-muted rounded w-3/4" />
                </div>
                <div className="h-3 bg-terminal-border rounded w-1/2 mt-2 ml-5" />
              </motion.div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
