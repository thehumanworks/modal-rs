import { motion, AnimatePresence } from 'motion/react';
import { useTerminalStore } from '../stores/terminalStore';
import { Terminal } from './Terminal';

export function TerminalTabs() {
  const { tabs, activeTabId, setActiveTab, removeTab } = useTerminalStore();

  if (tabs.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center h-full bg-mesh">
        <motion.div
          initial={{ opacity: 0, y: 20 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.4, ease: 'easeOut' }}
          className="text-center"
        >
          <div className="w-16 h-16 mx-auto mb-6 rounded-2xl bg-terminal-elevated/50 border border-terminal-border flex items-center justify-center">
            <svg
              className="w-8 h-8 text-terminal-subtle"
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
          <p className="text-terminal-text text-lg font-medium mb-2">
            No Active Sessions
          </p>
          <p className="text-terminal-subtle text-sm max-w-xs">
            Click on a sandbox from the sidebar to open a terminal session
          </p>
        </motion.div>
      </div>
    );
  }

  return (
    <div className="flex flex-col h-full">
      {/* Tab bar */}
      <div className="flex bg-terminal-surface border-b border-terminal-border overflow-x-auto">
        <AnimatePresence mode="popLayout">
          {tabs.map((tab) => (
            <motion.div
              key={tab.id}
              initial={{ opacity: 0, width: 0 }}
              animate={{ opacity: 1, width: 'auto' }}
              exit={{ opacity: 0, width: 0 }}
              transition={{ duration: 0.2 }}
              className={`tab-item ${tab.id === activeTabId ? 'tab-item-active' : ''}`}
              onClick={() => setActiveTab(tab.id)}
            >
              <span
                className={`status-dot ${
                  tab.status === 'connected'
                    ? 'status-dot-connected'
                    : tab.status === 'connecting'
                    ? 'status-dot-connecting'
                    : 'status-dot-disconnected'
                }`}
              />
              <span className="truncate max-w-[120px] font-mono text-xs">
                {tab.name}
              </span>
              <motion.button
                whileHover={{ scale: 1.1 }}
                whileTap={{ scale: 0.9 }}
                onClick={(e) => {
                  e.stopPropagation();
                  removeTab(tab.id);
                }}
                className="ml-1 p-0.5 rounded text-terminal-muted hover:text-terminal-text hover:bg-terminal-muted/30 transition-colors"
              >
                <svg className="w-3.5 h-3.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M6 18L18 6M6 6l12 12" />
                </svg>
              </motion.button>
            </motion.div>
          ))}
        </AnimatePresence>
      </div>

      {/* Terminal panels */}
      <div className="flex-1 relative">
        {tabs.map((tab) => (
          <div
            key={tab.id}
            className={`absolute inset-0 ${tab.id === activeTabId ? 'block' : 'hidden'}`}
          >
            <Terminal
              tabId={tab.id}
              sandboxId={tab.sandboxId}
              visible={tab.id === activeTabId}
            />
          </div>
        ))}
      </div>
    </div>
  );
}
