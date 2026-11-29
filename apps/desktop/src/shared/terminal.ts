export const terminalChannel = {
  start: "terminal:start",
  write: "terminal:write",
  resize: "terminal:resize",
  stop: "terminal:stop",
  data: "terminal:data",
  exit: "terminal:exit",
} as const;

export interface TerminalStartRequest {
  cwd: string;
  cols: number;
  rows: number;
}

export type TerminalStartResult = { ok: true; id: number } | { ok: false; message: string };

/**
 * Output carries the session id so a shell that was replaced can never write
 * into the terminal that took its place.
 */
export interface TerminalData {
  id: number;
  data: string;
}

export interface TerminalExit {
  id: number;
  exitCode: number;
}

export interface TerminalApi {
  start(request: TerminalStartRequest): Promise<TerminalStartResult>;
  /** Sends input to the session `id`; ignored when that session is gone. */
  write(id: number, data: string): void;
  resize(id: number, cols: number, rows: number): void;
  stop(): void;
  onData(listener: (data: TerminalData) => void): () => void;
  onExit(listener: (exit: TerminalExit) => void): () => void;
}

const minCols = 1;
const maxCols = 500;
const minRows = 1;
const maxRows = 300;

function clamp(value: number, min: number, max: number): number {
  const whole = Math.trunc(value);

  return Number.isNaN(whole) ? min : Math.min(Math.max(whole, min), max);
}

/** The size of a terminal fit to a window, kept whole and within sane bounds. */
export function clampTerminalSize(cols: number, rows: number): { cols: number; rows: number } {
  return {
    cols: clamp(cols, minCols, maxCols),
    rows: clamp(rows, minRows, maxRows),
  };
}
