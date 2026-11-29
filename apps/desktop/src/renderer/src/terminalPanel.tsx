/* oxlint-disable jsx-a11y/no-static-element-interactions -- the drag handle is a pointer-only resize affordance */
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Terminal } from "@xterm/xterm";
import type { ITheme } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { X } from "lucide-react";
import { clampTerminalSize } from "../../shared/terminal";
import type { TerminalData, TerminalExit } from "../../shared/terminal";
import "@xterm/xterm/css/xterm.css";

type TerminalSession =
  | { phase: "idle" }
  | { phase: "starting"; folder: string }
  | { phase: "running"; folder: string; id: number }
  | { phase: "failed"; folder: string; message: string };

const defaultHeight = 280;
const minHeight = 120;
// The title bar and the file list keep at least this much room above the panel.
const bottomReserve = 220;

function maxHeight(): number {
  return Math.max(minHeight, window.innerHeight - bottomReserve);
}

function clampHeight(value: number): number {
  return Math.min(Math.max(value, minHeight), maxHeight());
}

/** The default xterm palette is built for a dark sheet, so each scheme gets its own. */
const ansiDark: ITheme = {
  black: "#1c1f26",
  red: "#cd3131",
  green: "#0dbc79",
  yellow: "#e5e510",
  blue: "#2472c8",
  magenta: "#bc3fbc",
  cyan: "#11a8cd",
  white: "#e5e5e5",
  brightBlack: "#666666",
  brightRed: "#f14c4c",
  brightGreen: "#23d18b",
  brightYellow: "#f5f543",
  brightBlue: "#3b8eea",
  brightMagenta: "#d670d6",
  brightCyan: "#29b8db",
  brightWhite: "#ffffff",
};

const ansiLight: ITheme = {
  black: "#000000",
  red: "#cd3131",
  green: "#107c10",
  yellow: "#8a6d00",
  blue: "#0451a5",
  magenta: "#bc05bc",
  cyan: "#0598bc",
  white: "#555555",
  brightBlack: "#666666",
  brightRed: "#cd3131",
  brightGreen: "#14ce14",
  brightYellow: "#b5ba00",
  brightBlue: "#0451a5",
  brightMagenta: "#bc05bc",
  brightCyan: "#0598bc",
  brightWhite: "#a5a5a5",
};

/** The terminal borrows the app's colours, so it follows the light/dark switch. */
function themeColors(): ITheme {
  const styles = getComputedStyle(document.documentElement);
  const background = styles.getPropertyValue("--background").trim();
  const foreground = styles.getPropertyValue("--foreground").trim();
  const dark = window.matchMedia("(prefers-color-scheme: dark)").matches;

  return {
    ...(dark ? ansiDark : ansiLight),
    background,
    foreground,
    cursor: foreground,
    cursorAccent: background,
    selectionBackground: dark ? "#264f78" : "#add6ff",
  };
}

function monoFontFamily(): string {
  const family = getComputedStyle(document.documentElement).getPropertyValue("--font-mono").trim();

  return family === "" ? "ui-monospace, monospace" : family;
}

interface TerminalPanelProps {
  open: boolean;
  folder: string;
  onClose: () => void;
  onFocusedChange: (focused: boolean) => void;
}

export function TerminalPanel({
  open,
  folder,
  onClose,
  onFocusedChange,
}: TerminalPanelProps): React.JSX.Element {
  const terminalRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const sessionRef = useRef<TerminalSession>({ phase: "idle" });
  const openRef = useRef(false);
  // Output that arrived before the start call resolved, keyed by session so
  // output from a shell that was replaced is dropped instead of painted.
  const pendingDataRef = useRef<TerminalData[]>([]);
  const pendingExitRef = useRef<TerminalExit | null>(null);
  const resizeStartRef = useRef<{ y: number; height: number } | null>(null);
  const [session, setSession] = useState<TerminalSession>({ phase: "idle" });
  const [height, setHeight] = useState(() => clampHeight(defaultHeight));

  const updateSession = useCallback((next: TerminalSession): void => {
    sessionRef.current = next;
    setSession(next);
  }, []);

  const fitTerminal = useCallback((): void => {
    fitRef.current?.fit();
  }, []);

  // The inner box already has its final height when the panel opens, so the
  // terminal is measured as soon as the reveal starts rather than at its end.
  useLayoutEffect(() => {
    if (open && height > 0) {
      fitTerminal();
    }
  }, [open, height, fitTerminal]);

  useEffect(() => {
    const container = containerRef.current;

    if (container === null) {
      return;
    }

    const terminal = new Terminal({
      fontFamily: monoFontFamily(),
      fontSize: 12,
      cursorBlink: true,
      allowProposedApi: false,
      scrollback: 5000,
      theme: themeColors(),
    });
    const fit = new FitAddon();

    terminal.loadAddon(fit);
    terminal.open(container);
    terminalRef.current = terminal;
    fitRef.current = fit;

    const input = terminal.onData((data) => {
      const current = sessionRef.current;

      if (current.phase === "running") {
        window.api.terminal.write(current.id, data);
      }
    });

    const resize = terminal.onResize(({ cols, rows }) => {
      const current = sessionRef.current;

      if (current.phase === "running") {
        window.api.terminal.resize(current.id, cols, rows);
      }
    });

    const focus = (): void => onFocusedChange(true);
    const blur = (): void => onFocusedChange(false);
    const applyTheme = (): void => {
      terminal.options.theme = themeColors();
    };
    const colorScheme = window.matchMedia("(prefers-color-scheme: dark)");
    const observer = new ResizeObserver(() => fitTerminal());

    container.addEventListener("focusin", focus);
    container.addEventListener("focusout", blur);
    colorScheme.addEventListener("change", applyTheme);
    observer.observe(container);

    return () => {
      observer.disconnect();
      colorScheme.removeEventListener("change", applyTheme);
      container.removeEventListener("focusin", focus);
      container.removeEventListener("focusout", blur);
      input.dispose();
      resize.dispose();
      terminal.dispose();
      terminalRef.current = null;
      fitRef.current = null;
    };
  }, [fitTerminal, onFocusedChange]);

  useEffect(() => {
    if (!open) {
      openRef.current = false;
      terminalRef.current?.blur();
      return;
    }

    if (openRef.current) {
      return;
    }

    openRef.current = true;

    const current = sessionRef.current;

    // Reopening in the same folder keeps the shell and everything it printed.
    if (
      (current.phase === "running" || current.phase === "starting") &&
      current.folder === folder
    ) {
      requestAnimationFrame(() => terminalRef.current?.focus());
      return;
    }

    if (current.phase === "running" || current.phase === "starting") {
      window.api.terminal.stop();
      terminalRef.current?.reset();
    }

    pendingDataRef.current = [];
    pendingExitRef.current = null;
    updateSession({ phase: "starting", folder });
    requestAnimationFrame(() => terminalRef.current?.focus());
  }, [open, folder, updateSession]);

  useEffect(() => {
    if (session.phase !== "starting") {
      return;
    }

    const terminal = terminalRef.current;

    if (terminal === null) {
      return;
    }

    fitTerminal();

    const { cols, rows } = clampTerminalSize(terminal.cols, terminal.rows);
    let cancelled = false;

    void (async () => {
      try {
        const result = await window.api.terminal.start({ cwd: session.folder, cols, rows });

        if (cancelled) {
          return;
        }

        if (result.ok) {
          updateSession({ phase: "running", folder: session.folder, id: result.id });
        } else {
          updateSession({ phase: "failed", folder: session.folder, message: result.message });
        }
      } catch (error) {
        if (cancelled) {
          return;
        }

        updateSession({
          phase: "failed",
          folder: session.folder,
          message: error instanceof Error ? error.message : "Could not start the shell",
        });
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [session, fitTerminal, updateSession]);

  useEffect(() => {
    if (session.phase !== "running") {
      return;
    }

    const terminal = terminalRef.current;

    if (terminal === null) {
      return;
    }

    for (const pending of pendingDataRef.current) {
      if (pending.id === session.id) {
        terminal.write(pending.data);
      }
    }

    pendingDataRef.current = [];

    const exited = pendingExitRef.current;

    pendingExitRef.current = null;

    if (exited !== null && exited.id === session.id) {
      updateSession({
        phase: "failed",
        folder: session.folder,
        message: `Shell exited with code ${exited.exitCode}.`,
      });
    }
  }, [session, updateSession]);

  useEffect(() => {
    const offData = window.api.terminal.onData((data) => {
      const current = sessionRef.current;

      if (current.phase === "starting") {
        pendingDataRef.current.push(data);
        return;
      }

      if (current.phase === "running" && current.id === data.id) {
        terminalRef.current?.write(data.data);
      }
    });

    const offExit = window.api.terminal.onExit((exit) => {
      const current = sessionRef.current;

      if (current.phase === "starting") {
        pendingExitRef.current = exit;
        return;
      }

      if (current.phase !== "running" || current.id !== exit.id) {
        return;
      }

      updateSession({
        phase: "failed",
        folder: current.folder,
        message: `Shell exited with code ${exit.exitCode}.`,
      });
    });

    return () => {
      offData();
      offExit();
    };
  }, [updateSession]);

  useEffect(() => {
    const onWindowResize = (): void => setHeight((current) => clampHeight(current));

    window.addEventListener("resize", onWindowResize);

    return () => {
      window.removeEventListener("resize", onWindowResize);
    };
  }, []);

  function beginResize(event: React.PointerEvent<HTMLDivElement>): void {
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    resizeStartRef.current = { y: event.clientY, height };
  }

  function moveResize(event: React.PointerEvent<HTMLDivElement>): void {
    const start = resizeStartRef.current;

    if (start === null) {
      return;
    }

    setHeight(clampHeight(start.height + start.y - event.clientY));
  }

  function endResize(event: React.PointerEvent<HTMLDivElement>): void {
    if (resizeStartRef.current === null) {
      return;
    }

    resizeStartRef.current = null;

    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }

  const folderLabel = session.phase === "idle" ? folder : session.folder;

  return (
    <div
      style={{ height: open ? height : 0 }}
      inert={!open}
      className="shrink-0 overflow-hidden transition-[height] duration-[180ms] ease-out-quart"
    >
      {/* The inner box keeps the full height while the outer one animates, so
          the terminal can be measured before the reveal finishes. */}
      <div style={{ height }} className="flex flex-col border-t border-border bg-background">
        <hr
          aria-label="Resize terminal"
          className="m-0 h-1.5 shrink-0 cursor-row-resize border-0 bg-transparent hover:bg-border/60"
          onPointerDown={beginResize}
          onPointerMove={moveResize}
          onPointerUp={endResize}
          onPointerCancel={endResize}
        />
        <div className="flex h-7 shrink-0 items-center gap-2 border-b border-border px-2">
          <span className="shrink-0 text-[11px] font-medium text-foreground">Terminal</span>
          <span
            dir="rtl"
            title={folderLabel}
            className="min-w-0 flex-1 truncate text-left font-mono text-[11px] text-muted-foreground"
          >
            <span dir="ltr">{folderLabel}</span>
          </span>
          <button
            type="button"
            aria-label="Close terminal"
            title="Close terminal (⌘J)"
            className="flex size-5 shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none transition-colors duration-150 ease-out-quart hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/40"
            onClick={onClose}
          >
            <X className="size-3.5" strokeWidth={1.5} />
          </button>
        </div>
        <div className="relative min-h-0 flex-1">
          <div ref={containerRef} className="absolute inset-0" />
          {session.phase === "failed" ? (
            <div className="absolute inset-0 flex items-center justify-center bg-background px-4 text-center text-[12px] text-muted-foreground">
              {session.message}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}
