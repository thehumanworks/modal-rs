import { useState } from 'react';
import { motion } from 'motion/react';
import { useAuthStore } from '../stores/authStore';

interface Props {
  isOpen: boolean;
  onClose: () => void;
}

export function Settings({ isOpen, onClose }: Props) {
  const { tokenId, tokenSecret, setCredentials, clearCredentials, source } = useAuthStore();
  const [newTokenId, setNewTokenId] = useState(tokenId || '');
  const [newTokenSecret, setNewTokenSecret] = useState(tokenSecret || '');

  if (!isOpen) return null;

  const handleSave = () => {
    if (newTokenId && newTokenSecret) {
      setCredentials(newTokenId, newTokenSecret, 'manual');
      onClose();
    }
  };

  const handleClear = () => {
    clearCredentials();
    setNewTokenId('');
    setNewTokenSecret('');
    onClose();
  };

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.2 }}
      className="modal-overlay"
      onClick={(e) => e.target === e.currentTarget && onClose()}
    >
      <motion.div
        initial={{ opacity: 0, scale: 0.95, y: 10 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        exit={{ opacity: 0, scale: 0.95, y: 10 }}
        transition={{ duration: 0.2, ease: 'easeOut' }}
        className="modal-content"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between p-5 border-b border-terminal-border">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-terminal-muted/30 flex items-center justify-center">
              <svg
                className="w-5 h-5 text-terminal-text"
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
            </div>
            <div>
              <h2 className="text-lg font-semibold text-terminal-bright">Settings</h2>
              <p className="text-xs text-terminal-subtle">Configure your Modal API credentials</p>
            </div>
          </div>
          <motion.button
            whileHover={{ scale: 1.1 }}
            whileTap={{ scale: 0.9 }}
            onClick={onClose}
            className="p-2 rounded-lg text-terminal-subtle hover:text-terminal-text hover:bg-terminal-muted/30 transition-colors"
          >
            <svg className="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M6 18L18 6M6 6l12 12" />
            </svg>
          </motion.button>
        </div>

        {/* Body */}
        <div className="p-5 space-y-5">
          <div>
            <label className="block text-sm font-medium text-terminal-text mb-2">
              Token ID
            </label>
            <input
              type="text"
              value={newTokenId}
              onChange={(e) => setNewTokenId(e.target.value)}
              placeholder="ak-..."
              className="input-terminal"
              autoComplete="off"
            />
          </div>

          {source === 'config' && (
            <div className="flex items-start gap-2 p-3 rounded-lg bg-terminal-elevated/50 border border-terminal-border">
              <svg
                className="w-4 h-4 text-accent-secondary mt-0.5 flex-shrink-0"
                fill="none"
                stroke="currentColor"
                viewBox="0 0 24 24"
              >
                <path
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  strokeWidth={2}
                  d="M4 6.75A2.25 2.25 0 016.25 4.5h11.5A2.25 2.25 0 0120 6.75v10.5A2.25 2.25 0 0117.75 19.5H6.25A2.25 2.25 0 014 17.25V6.75z"
                />
                <path
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  strokeWidth={2}
                  d="M8 8.5h8M8 12h8M8 15.5h5"
                />
              </svg>
              <p className="text-xs text-terminal-subtle">
                Loaded from <span className="font-mono">~/.modal.toml</span> on this machine.
              </p>
            </div>
          )}

          <div>
            <label className="block text-sm font-medium text-terminal-text mb-2">
              Token Secret
            </label>
            <input
              type="password"
              value={newTokenSecret}
              onChange={(e) => setNewTokenSecret(e.target.value)}
              placeholder="as-..."
              className="input-terminal"
              autoComplete="off"
            />
          </div>

          <div className="flex items-start gap-2 p-3 rounded-lg bg-terminal-surface border border-terminal-border">
            <svg
              className="w-4 h-4 text-accent-primary mt-0.5 flex-shrink-0"
              fill="none"
              stroke="currentColor"
              viewBox="0 0 24 24"
            >
              <path
                strokeLinecap="round"
                strokeLinejoin="round"
                strokeWidth={2}
                d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z"
              />
            </svg>
            <p className="text-xs text-terminal-subtle">
              Get your API token from{' '}
              <a
                href="https://modal.com/settings"
                target="_blank"
                rel="noopener noreferrer"
                className="text-accent-primary hover:underline"
              >
                modal.com/settings
              </a>
            </p>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between p-5 border-t border-terminal-border bg-terminal-surface/50 rounded-b-xl">
          <motion.button
            whileHover={{ scale: 1.02 }}
            whileTap={{ scale: 0.98 }}
            onClick={handleClear}
            className="text-accent-error hover:text-accent-error/80 text-sm font-medium transition-colors"
          >
            Clear credentials
          </motion.button>
          <div className="flex gap-3">
            <motion.button
              whileHover={{ scale: 1.02 }}
              whileTap={{ scale: 0.98 }}
              onClick={onClose}
              className="btn-ghost"
            >
              Cancel
            </motion.button>
            <motion.button
              whileHover={{ scale: 1.02 }}
              whileTap={{ scale: 0.98 }}
              onClick={handleSave}
              disabled={!newTokenId || !newTokenSecret}
              className="btn-primary"
            >
              Save
            </motion.button>
          </div>
        </div>
      </motion.div>
    </motion.div>
  );
}
