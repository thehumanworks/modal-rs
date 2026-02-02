import { useEffect, useRef, useCallback, memo } from 'react';
import { Terminal as XTerm } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebglAddon } from '@xterm/addon-webgl';
import '@xterm/xterm/css/xterm.css';
import { api } from '../api/client';
import { useTerminalStore } from '../stores/terminalStore';

// Reusable TextEncoder for input (allocated once)
const textEncoder = new TextEncoder();

// Reconnection constants
const MAX_RECONNECT_ATTEMPTS = 5;
const BASE_RECONNECT_DELAY_MS = 1000;

interface Props {
  tabId: string;
  sandboxId: string;
  visible: boolean;
}

interface ControlMessage {
  type: 'resize' | 'exit' | 'error' | 'ping' | 'pong';
  cols?: number;
  rows?: number;
  code?: number;
  signal?: number;
  message?: string;
  timestamp?: number;
}

// Debounce utility for resize handling
function debounce<T extends (...args: unknown[]) => void>(fn: T, ms: number): T {
  let timeout: ReturnType<typeof setTimeout>;
  return ((...args: Parameters<T>) => {
    clearTimeout(timeout);
    timeout = setTimeout(() => fn(...args), ms);
  }) as T;
}

// Custom terminal theme matching our UI
const terminalTheme = {
  background: '#0a0e14',
  foreground: '#c9d1d9',
  cursor: '#58a6ff',
  cursorAccent: '#0a0e14',
  selectionBackground: 'rgba(88, 166, 255, 0.3)',
  selectionForeground: '#f0f6fc',
  black: '#0d1117',
  red: '#f85149',
  green: '#7ee787',
  yellow: '#d29922',
  blue: '#58a6ff',
  magenta: '#a371f7',
  cyan: '#56d4dd',
  white: '#c9d1d9',
  brightBlack: '#484f58',
  brightRed: '#ff7b72',
  brightGreen: '#aff5b4',
  brightYellow: '#e3b341',
  brightBlue: '#79c0ff',
  brightMagenta: '#d2a8ff',
  brightCyan: '#76e3ea',
  brightWhite: '#f0f6fc',
};

export const Terminal = memo(function Terminal({ tabId, sandboxId, visible }: Props) {
  const containerRef = useRef<HTMLDivElement>(null);
  const termRef = useRef<XTerm | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const disposedRef = useRef(false);
  const reconnectAttemptsRef = useRef(0);
  const reconnectTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const hasConnectedRef = useRef(false); // Track if we've ever successfully connected
  const cleanExitRef = useRef(false); // Track if process exited cleanly
  const connectWebSocketRef = useRef<() => void>(() => {}); // Ref to allow self-reference
  const updateTabStatus = useTerminalStore(s => s.updateTabStatus);

  // RAF batching for terminal output
  const pendingDataRef = useRef<Uint8Array[]>([]);
  const rafIdRef = useRef<number | null>(null);

  const flushToTerminal = useCallback(() => {
    rafIdRef.current = null;
    const term = termRef.current;
    const pending = pendingDataRef.current;
    if (pending.length === 0 || !term || disposedRef.current) return;

    if (pending.length === 1) {
      // Single chunk - write directly (common case)
      term.write(pending[0]);
    } else {
      // Multiple chunks - concatenate for single write
      const totalLength = pending.reduce((sum, chunk) => sum + chunk.length, 0);
      const combined = new Uint8Array(totalLength);
      let offset = 0;
      for (const chunk of pending) {
        combined.set(chunk, offset);
        offset += chunk.length;
      }
      term.write(combined);
    }
    pendingDataRef.current = [];
  }, []);

  // Schedule reconnection with exponential backoff
  const scheduleReconnect = useCallback((term: XTerm) => {
    reconnectAttemptsRef.current++;
    const attempt = reconnectAttemptsRef.current;
    const delay = Math.min(
      BASE_RECONNECT_DELAY_MS * Math.pow(2, attempt - 1) + Math.random() * 500,
      30000 // Cap at 30 seconds
    );

    updateTabStatus(tabId, 'reconnecting');
    term.write(`\r\n\x1b[38;2;210;153;34m[Connection lost. Reconnecting (${attempt}/${MAX_RECONNECT_ATTEMPTS})...]\x1b[0m\r\n`);

    reconnectTimeoutRef.current = setTimeout(() => {
      if (!disposedRef.current) {
        connectWebSocketRef.current();
      }
    }, delay);
  }, [tabId, updateTabStatus]);

  // Connect WebSocket - extracted for lazy initialization and reconnection
  const connectWebSocket = useCallback(() => {
    const term = termRef.current;
    if (!term || disposedRef.current) return;

    // Close existing connection if any
    if (wsRef.current) {
      wsRef.current.onclose = null; // Prevent reconnect trigger
      wsRef.current.close();
      wsRef.current = null;
    }

    const cols = term.cols;
    const rows = term.rows;
    const wsUrl = api.getWebSocketUrl(sandboxId, cols, rows);
    const ws = new WebSocket(wsUrl);
    wsRef.current = ws;

    ws.binaryType = 'arraybuffer';

    ws.onopen = () => {
      hasConnectedRef.current = true;
      reconnectAttemptsRef.current = 0;
      cleanExitRef.current = false;
      updateTabStatus(tabId, 'connected');
      term.focus();
    };

    ws.onmessage = (event) => {
      if (event.data instanceof ArrayBuffer) {
        // Binary: terminal output - batch with RAF for smooth rendering
        pendingDataRef.current.push(new Uint8Array(event.data));
        if (rafIdRef.current === null) {
          rafIdRef.current = requestAnimationFrame(flushToTerminal);
        }
      } else {
        // Text: control message - handle immediately
        try {
          const msg: ControlMessage = JSON.parse(event.data);
          if (msg.type === 'exit') {
            cleanExitRef.current = true;
            term.write(`\r\n\x1b[38;2;72;79;88m[Process exited with code ${msg.code}]\x1b[0m\r\n`);
            updateTabStatus(tabId, 'disconnected');
          } else if (msg.type === 'error') {
            term.write(`\r\n\x1b[38;2;248;81;73m[Error: ${msg.message}]\x1b[0m\r\n`);
          } else if (msg.type === 'ping' && msg.timestamp !== undefined) {
            // Respond to keepalive ping
            if (ws.readyState === WebSocket.OPEN) {
              ws.send(JSON.stringify({ type: 'pong', timestamp: msg.timestamp }));
            }
          }
        } catch {
          // Ignore parse errors
        }
      }
    };

    ws.onclose = (event) => {
      wsRef.current = null;

      // Don't reconnect if:
      // - Component is disposed
      // - Clean close (code 1000)
      // - Process exited cleanly
      // - Max attempts reached
      if (
        disposedRef.current ||
        event.code === 1000 ||
        cleanExitRef.current ||
        reconnectAttemptsRef.current >= MAX_RECONNECT_ATTEMPTS
      ) {
        updateTabStatus(tabId, 'disconnected');
        if (reconnectAttemptsRef.current >= MAX_RECONNECT_ATTEMPTS) {
          term.write(`\r\n\x1b[38;2;248;81;73m[Connection lost. Max reconnection attempts reached.]\x1b[0m\r\n`);
        }
        return;
      }

      // Only attempt reconnection if we've connected before (not initial connection failure)
      if (!hasConnectedRef.current) {
        updateTabStatus(tabId, 'disconnected');
        return;
      }

      // Schedule reconnection
      scheduleReconnect(term);
    };

    ws.onerror = () => {
      // Error handling is done in onclose
    };

    // Send terminal input to WebSocket
    term.onData((data) => {
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(textEncoder.encode(data));
      }
    });
  }, [sandboxId, tabId, updateTabStatus, flushToTerminal, scheduleReconnect]);

  // Keep ref in sync with callback
  useEffect(() => {
    connectWebSocketRef.current = connectWebSocket;
  }, [connectWebSocket]);

  // Initialize terminal UI (without WebSocket - lazy connection)
  useEffect(() => {
    if (!containerRef.current) return;
    disposedRef.current = false;
    reconnectAttemptsRef.current = 0;
    hasConnectedRef.current = false;
    cleanExitRef.current = false;

    // Create terminal with optimized settings
    const term = new XTerm({
      cursorBlink: true,
      cursorStyle: 'bar',
      cursorInactiveStyle: 'outline',
      fontSize: 13,
      fontFamily: "'JetBrains Mono', 'Fira Code', 'SF Mono', Menlo, Monaco, 'Courier New', monospace",
      fontWeight: '400',
      fontWeightBold: '600',
      letterSpacing: 0,
      lineHeight: 1.2,
      theme: terminalTheme,
      scrollback: 5000,
      scrollOnUserInput: true,
      allowProposedApi: true,
    });

    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(containerRef.current);

    // Load WebGL renderer for 5-9x performance boost
    try {
      const webgl = new WebglAddon();
      webgl.onContextLoss(() => {
        console.warn('WebGL context lost, falling back to DOM renderer');
        webgl.dispose();
      });
      term.loadAddon(webgl);
    } catch (e) {
      console.warn('WebGL renderer not available:', e);
    }

    fit.fit();

    termRef.current = term;
    fitRef.current = fit;

    // Show "connecting" message until WebSocket connects
    term.write('\x1b[38;2;72;79;88mConnecting to sandbox...\x1b[0m\r\n');

    // Debounced resize handler - prevents layout thrashing during window resize
    const handleResize = debounce(() => {
      if (disposedRef.current || !termRef.current || !fitRef.current) return;
      fitRef.current.fit();
      if (wsRef.current?.readyState === WebSocket.OPEN) {
        wsRef.current.send(JSON.stringify({
          type: 'resize',
          cols: termRef.current.cols,
          rows: termRef.current.rows
        }));
      }
    }, 100);

    const resizeObserver = new ResizeObserver(handleResize);
    resizeObserver.observe(containerRef.current);

    return () => {
      disposedRef.current = true;
      resizeObserver.disconnect();
      if (rafIdRef.current !== null) {
        cancelAnimationFrame(rafIdRef.current);
        rafIdRef.current = null;
      }
      if (reconnectTimeoutRef.current !== null) {
        clearTimeout(reconnectTimeoutRef.current);
        reconnectTimeoutRef.current = null;
      }
      pendingDataRef.current = [];
      if (wsRef.current) {
        wsRef.current.onclose = null; // Prevent reconnect on cleanup
        wsRef.current.close();
        wsRef.current = null;
      }
      term.dispose();
    };
  }, [sandboxId, tabId]);

  // Lazy WebSocket connection - only connect when tab becomes visible for the first time
  useEffect(() => {
    if (visible && !hasConnectedRef.current && termRef.current && !disposedRef.current && !wsRef.current) {
      // Small delay to ensure terminal is properly sized after becoming visible
      requestAnimationFrame(() => {
        if (!disposedRef.current && fitRef.current && !wsRef.current) {
          fitRef.current.fit();
          connectWebSocket();
        }
      });
    }
  }, [visible, connectWebSocket]);

  // Re-fit on visibility change (guarded against dispose race)
  useEffect(() => {
    if (visible && fitRef.current && !disposedRef.current) {
      requestAnimationFrame(() => {
        if (!disposedRef.current && fitRef.current) {
          fitRef.current.fit();
          // Focus terminal when tab becomes active
          termRef.current?.focus();
        }
      });
    }
  }, [visible]);

  return (
    <div
      ref={containerRef}
      className={`h-full ${visible ? 'block' : 'hidden'}`}
      style={{
        padding: '8px 12px',
        backgroundColor: terminalTheme.background,
      }}
    />
  );
});
