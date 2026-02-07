import { useEffect, useRef, useState } from 'react';
import { motion, AnimatePresence } from 'motion/react';
import { Sidebar } from './components/Sidebar';
import { TerminalTabs } from './components/TerminalTabs';
import { Settings } from './components/Settings';
import { useAuthStore } from './stores/authStore';
import { api } from './api/client';

export default function App() {
  const [settingsOpen, setSettingsOpen] = useState(false);
  const tokenId = useAuthStore(s => s.tokenId);
  const tokenSecret = useAuthStore(s => s.tokenSecret);
  const setCredentials = useAuthStore(s => s.setCredentials);
  const hasCredentials = !!tokenId;
  const attemptedAutoLoad = useRef(false);

  useEffect(() => {
    if (attemptedAutoLoad.current) return;
    if (tokenId && tokenSecret) return;
    attemptedAutoLoad.current = true;

    api
      .getLocalConfig()
      .then((config) => {
        if (config?.token_id && config?.token_secret) {
          setCredentials(config.token_id, config.token_secret, 'config');
        }
      })
      .catch(() => {
        // Ignore errors and fall back to manual entry.
      });
  }, [tokenId, tokenSecret, setCredentials]);

  return (
    <div className="h-screen flex flex-col bg-terminal-bg text-terminal-text overflow-hidden">
      {/* Background mesh gradient */}
      <div className="fixed inset-0 bg-mesh pointer-events-none" />

      {/* Header */}
      <motion.header
        initial={{ y: -20, opacity: 0 }}
        animate={{ y: 0, opacity: 1 }}
        transition={{ duration: 0.3, ease: 'easeOut' }}
        className="relative z-10 flex items-center justify-between px-5 py-3 glass-panel-elevated border-b border-terminal-border"
      >
        <div className="flex items-center gap-3">
          <div className="flex gap-1.5">
            <span className="w-3 h-3 rounded-full bg-accent-error/80" />
            <span className="w-3 h-3 rounded-full bg-accent-warning/80" />
            <span className="w-3 h-3 rounded-full bg-accent-secondary/80" />
          </div>
          <h1 className="font-semibold text-terminal-bright tracking-tight">
            Modal Sandbox Manager
          </h1>
        </div>

        <motion.button
          whileHover={{ scale: 1.05 }}
          whileTap={{ scale: 0.95 }}
          onClick={() => setSettingsOpen(true)}
          className={`relative p-2 rounded-lg transition-colors duration-200 ${
            !hasCredentials
              ? 'text-accent-warning hover:bg-accent-warning/10'
              : 'text-terminal-subtle hover:text-terminal-text hover:bg-terminal-elevated'
          }`}
          title="Settings"
        >
          <svg
            className="w-5 h-5"
            fill="none"
            stroke="currentColor"
            viewBox="0 0 24 24"
          >
            <path
              strokeLinecap="round"
              strokeLinejoin="round"
              strokeWidth={1.5}
              d="M10.343 3.94c.09-.542.56-.94 1.11-.94h1.093c.55 0 1.02.398 1.11.94l.149.894c.07.424.384.764.78.93.398.164.855.142 1.205-.108l.737-.527a1.125 1.125 0 011.45.12l.773.774c.39.389.44 1.002.12 1.45l-.527.737c-.25.35-.272.806-.107 1.204.165.397.505.71.93.78l.893.15c.543.09.94.56.94 1.109v1.094c0 .55-.397 1.02-.94 1.11l-.893.149c-.425.07-.765.383-.93.78-.165.398-.143.854.107 1.204l.527.738c.32.447.269 1.06-.12 1.45l-.774.773a1.125 1.125 0 01-1.449.12l-.738-.527c-.35-.25-.806-.272-1.203-.107-.397.165-.71.505-.781.929l-.149.894c-.09.542-.56.94-1.11.94h-1.094c-.55 0-1.019-.398-1.11-.94l-.148-.894c-.071-.424-.384-.764-.781-.93-.398-.164-.854-.142-1.204.108l-.738.527c-.447.32-1.06.269-1.45-.12l-.773-.774a1.125 1.125 0 01-.12-1.45l.527-.737c.25-.35.273-.806.108-1.204-.165-.397-.505-.71-.93-.78l-.894-.15c-.542-.09-.94-.56-.94-1.109v-1.094c0-.55.398-1.02.94-1.11l.894-.149c.424-.07.765-.383.93-.78.165-.398.143-.854-.107-1.204l-.527-.738a1.125 1.125 0 01.12-1.45l.773-.773a1.125 1.125 0 011.45-.12l.737.527c.35.25.807.272 1.204.107.397-.165.71-.505.78-.929l.15-.894z"
            />
            <path
              strokeLinecap="round"
              strokeLinejoin="round"
              strokeWidth={1.5}
              d="M15 12a3 3 0 11-6 0 3 3 0 016 0z"
            />
          </svg>
          {!hasCredentials && (
            <motion.span
              initial={{ scale: 0 }}
              animate={{ scale: 1 }}
              className="absolute top-1 right-1 w-2 h-2 rounded-full bg-accent-warning"
            />
          )}
        </motion.button>
      </motion.header>

      {/* Main content */}
      <div className="flex flex-1 overflow-hidden relative z-0">
        {/* Sidebar */}
        <motion.aside
          initial={{ x: -20, opacity: 0 }}
          animate={{ x: 0, opacity: 1 }}
          transition={{ duration: 0.3, delay: 0.1, ease: 'easeOut' }}
          className="w-64 glass-panel border-r border-terminal-border flex-shrink-0"
        >
          <Sidebar />
        </motion.aside>

        {/* Terminal area */}
        <motion.main
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          transition={{ duration: 0.3, delay: 0.2 }}
          className="flex-1 bg-terminal-bg"
        >
          <TerminalTabs />
        </motion.main>
      </div>

      {/* Settings modal */}
      <AnimatePresence>
        {settingsOpen && (
          <Settings isOpen={settingsOpen} onClose={() => setSettingsOpen(false)} />
        )}
      </AnimatePresence>
    </div>
  );
}
