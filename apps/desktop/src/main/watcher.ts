import { watch } from "node:fs";
import type { FSWatcher } from "node:fs";
import type { WebContents } from "electron";
import { filesChannel } from "../shared/files";
import type { ListResult } from "../shared/files";
import { listDirectory } from "./files";

const debounceMs = 150;
const retryDelayMs = 1000;
const retryLimit = 5;

interface WatchedDirectory {
  path: string;
  showHidden: boolean;
  watcher: FSWatcher | null;
  sender: WebContents;
  timer: ReturnType<typeof setTimeout> | null;
  retry: ReturnType<typeof setTimeout> | null;
  attempts: number;
  refreshing: boolean;
  dirty: boolean;
}

const watched = new Map<number, WatchedDirectory>();
const hooked = new Set<number>();
const pending = new Map<number, Promise<unknown>>();

function close(id: number): void {
  const current = watched.get(id);

  if (!current) {
    return;
  }

  if (current.timer !== null) {
    clearTimeout(current.timer);
  }

  if (current.retry !== null) {
    clearTimeout(current.retry);
  }

  current.watcher?.close();
  watched.delete(id);
}

function isIgnored(filename: string): boolean {
  return filename.startsWith(".");
}

/**
 * Directory reads for one window run in order, so a listing read before an
 * operation can never be pushed after the `files:list` result that read it
 * again afterwards.
 */
export function readListing(id: number, path: string, showHidden = false): Promise<ListResult> {
  const previous = pending.get(id) ?? Promise.resolve();
  const next = previous.then(() => listDirectory(path, showHidden));

  pending.set(
    id,
    next.catch(() => undefined),
  );

  return next;
}

async function refresh(id: number, entry: WatchedDirectory): Promise<void> {
  if (entry.refreshing) {
    entry.dirty = true;
    return;
  }

  entry.refreshing = true;

  try {
    const result = await readListing(id, entry.path, entry.showHidden);

    // The renderer moved on (or the window closed) while we were reading.
    if (watched.get(id) !== entry || entry.sender.isDestroyed()) {
      return;
    }

    entry.sender.send(filesChannel.changed, result);

    if (!result.ok && result.error.code === "not-found") {
      close(id);
    }
  } finally {
    entry.refreshing = false;
  }

  if (entry.dirty && watched.get(id) === entry) {
    entry.dirty = false;
    schedule(id, entry);
  }
}

function schedule(id: number, entry: WatchedDirectory): void {
  if (entry.timer !== null) {
    clearTimeout(entry.timer);
  }

  entry.timer = setTimeout(() => {
    entry.timer = null;
    void refresh(id, entry);
  }, debounceMs);
}

function retryAttach(id: number, entry: WatchedDirectory): void {
  if (watched.get(id) !== entry || entry.retry !== null || entry.attempts >= retryLimit) {
    return;
  }

  entry.attempts += 1;
  entry.retry = setTimeout(() => {
    entry.retry = null;
    attach(id, entry);
  }, retryDelayMs);
}

function attach(id: number, entry: WatchedDirectory): void {
  if (watched.get(id) !== entry) {
    return;
  }

  try {
    const watcher = watch(entry.path, { persistent: true }, (_event, filename) => {
      const name = filename?.toString();

      if (name === undefined || !isIgnored(name)) {
        schedule(id, entry);
      }
    });

    const recovered = entry.attempts > 0;

    entry.watcher = watcher;
    entry.attempts = 0;

    watcher.on("error", () => {
      watcher.close();
      entry.watcher = null;
      retryAttach(id, entry);
    });

    // Catch up on whatever changed while the watcher was detached.
    if (recovered) {
      schedule(id, entry);
    }
  } catch {
    // The folder may be missing or the process may be out of descriptors.
    // Without a watcher the listing silently stops updating, so keep trying.
    retryAttach(id, entry);
  }
}

export function unwatchDirectory(sender: WebContents): void {
  close(sender.id);
}

export function watchDirectory(sender: WebContents, path: string, showHidden = false): void {
  close(sender.id);

  const entry: WatchedDirectory = {
    path,
    showHidden,
    watcher: null,
    sender,
    timer: null,
    retry: null,
    attempts: 0,
    refreshing: false,
    dirty: false,
  };

  watched.set(sender.id, entry);

  if (!hooked.has(sender.id)) {
    hooked.add(sender.id);
    sender.once("destroyed", () => {
      hooked.delete(sender.id);
      close(sender.id);
    });
  }

  attach(sender.id, entry);
}
