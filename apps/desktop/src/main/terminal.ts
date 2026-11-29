import { statSync } from "node:fs";
import { homedir } from "node:os";
import { isAbsolute } from "node:path";
import { spawn } from "node-pty";
import type { IPty } from "node-pty";
import type { WebContents } from "electron";
import { clampTerminalSize, terminalChannel } from "../shared/terminal";
import type { TerminalStartRequest, TerminalStartResult } from "../shared/terminal";

interface TerminalSession {
  id: number;
  pty: IPty;
}

const sessions = new WeakMap<WebContents, TerminalSession>();
// A session is also held here because quitting has no window left to look one up through.
const live = new Set<TerminalSession>();

let nextId = 1;

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * The folder to start in. Only an absolute path to an existing directory is
 * trusted; anything else falls back to the home folder.
 */
function terminalCwd(path: string): string {
  if (!isAbsolute(path)) {
    return homedir();
  }

  try {
    return statSync(path).isDirectory() ? path : homedir();
  } catch {
    return homedir();
  }
}

function dispose(session: TerminalSession): void {
  live.delete(session);

  try {
    session.pty.kill();
  } catch {
    // The shell may already have exited on its own.
  }
}

/**
 * Starts the shell for `contents`, replacing whatever session it had before.
 * A failure to spawn is reported rather than thrown, so the renderer can show it.
 */
export function startTerminal(
  contents: WebContents,
  request: TerminalStartRequest,
): TerminalStartResult {
  stopTerminal(contents);

  const { cols, rows } = clampTerminalSize(request.cols, request.rows);
  let pty: IPty;

  try {
    pty = spawn(process.env.SHELL || "/bin/zsh", ["-l"], {
      cols,
      rows,
      cwd: terminalCwd(request.cwd),
      env: {
        ...process.env,
        TERM: "xterm-256color",
        COLORTERM: "truecolor",
        TERM_PROGRAM: "NuFiles",
      },
    });
  } catch (error) {
    return { ok: false, message: messageOf(error) };
  }

  const id = nextId;
  nextId += 1;

  const session: TerminalSession = { id, pty };

  sessions.set(contents, session);
  live.add(session);

  pty.onData((data) => {
    if (sessions.get(contents) === session && !contents.isDestroyed()) {
      contents.send(terminalChannel.data, { id, data });
    }
  });

  pty.onExit(({ exitCode }) => {
    if (sessions.get(contents) === session) {
      sessions.delete(contents);
    }

    live.delete(session);

    if (!contents.isDestroyed()) {
      contents.send(terminalChannel.exit, { id, exitCode });
    }
  });

  return { ok: true, id };
}

/** Input for `id`, dropped when it names a session this window no longer has. */
export function writeTerminal(contents: WebContents, id: number, data: string): void {
  const session = sessions.get(contents);

  if (session !== undefined && session.id === id) {
    session.pty.write(data);
  }
}

export function resizeTerminal(
  contents: WebContents,
  id: number,
  cols: number,
  rows: number,
): void {
  const session = sessions.get(contents);

  if (session === undefined || session.id !== id) {
    return;
  }

  const size = clampTerminalSize(cols, rows);

  session.pty.resize(size.cols, size.rows);
}

/** Ends the shell this window owns, if there is one. */
export function stopTerminal(contents: WebContents): void {
  const session = sessions.get(contents);

  if (session === undefined) {
    return;
  }

  sessions.delete(contents);
  dispose(session);
}

export function stopAllTerminals(): void {
  for (const session of live) {
    dispose(session);
  }

  live.clear();
}
