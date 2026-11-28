import { opendir } from "node:fs/promises";
import type { Dir } from "node:fs";
import { join, relative } from "node:path";
import { isAppBundleName } from "../shared/files";
import { scoreName } from "../shared/search";
import type { SearchBatch, SearchHit, SearchRequest, SearchSummary } from "../shared/search";
import { entryFromDirent } from "./entries";

/** A batch goes out on whichever comes first, so a slow folder still shows progress. */
const batchSize = 25;
const batchIntervalMs = 60;

/**
 * Walks `request.root` and yields the entries whose names match, in whatever
 * order the disk hands them over. Only matching entries are stat-ed: a miss
 * costs one directory read and nothing else.
 *
 * Hidden entries are skipped, app bundles and symlinked folders are reported
 * but not walked into, and folders that cannot be read are passed over.
 */
export async function* searchTree(
  request: SearchRequest,
  signal: AbortSignal,
  open: (path: string) => Promise<Dir> = opendir,
): AsyncGenerator<SearchHit[], SearchSummary> {
  const startedAtMs = Date.now();
  const stack = [request.root];
  let batch: SearchHit[] = [];
  let lastFlushMs = startedAtMs;
  let hits = 0;
  let seen = 0;
  let stats = 0;
  let truncated = false;

  const summary = (): SearchSummary => ({ truncated, seen, stats });

  if (request.query.trim() === "") {
    return summary();
  }

  while (stack.length > 0) {
    if (signal.aborted) {
      return summary();
    }

    const directory = stack.pop() as string;
    let handle: Dir;

    try {
      handle = await open(directory);
    } catch {
      // An unreadable folder is not a failed search, it is one folder to skip.
      continue;
    }

    try {
      for await (const dirent of handle) {
        if (signal.aborted) {
          return summary();
        }

        if (Date.now() - startedAtMs >= request.budgetMs) {
          truncated = true;
          stack.length = 0;
          break;
        }

        if (dirent.name.startsWith(".")) {
          continue;
        }

        seen += 1;

        const path = join(directory, dirent.name);

        // A directory entry is a real folder, not a symlink to one, so the walk
        // cannot loop. An app bundle is a file the user opens, not a tree.
        if (dirent.isDirectory() && !isAppBundleName(dirent.name)) {
          stack.push(path);
        }

        const score = scoreName(dirent.name, request.query);

        if (score === null) {
          continue;
        }

        stats += 1;
        const entry = await entryFromDirent(directory, dirent);

        if (entry === null) {
          continue;
        }

        hits += 1;
        batch.push({ ...entry, relativePath: relative(request.root, path), score });

        if (hits >= request.limit) {
          truncated = true;
          stack.length = 0;
          break;
        }

        if (batch.length >= batchSize || Date.now() - lastFlushMs >= batchIntervalMs) {
          yield batch;
          batch = [];
          lastFlushMs = Date.now();
        }
      }
    } catch {
      // A folder that fails mid-read is still one folder to skip. Closing the
      // handle here also covers the folder that disappeared while being read.
    } finally {
      await handle.close().catch(() => undefined);
    }
  }

  if (batch.length > 0) {
    yield batch;
  }

  return summary();
}

export type Walker = (
  request: SearchRequest,
  signal: AbortSignal,
) => AsyncGenerator<SearchHit[], SearchSummary>;

export interface SearchSession {
  start(request: SearchRequest): void;
  cancel(): void;
}

/**
 * Runs one walk at a time and hands its batches to `emit`. Starting a new walk
 * stops the old one, so a window never shows results from a query it left.
 */
export function createSearchSession(
  emit: (batch: SearchBatch) => void,
  walk: Walker = searchTree,
): SearchSession {
  let current: AbortController | null = null;

  async function run(request: SearchRequest, controller: AbortController): Promise<void> {
    const finish = (truncated: boolean): void => {
      emit({ root: request.root, query: request.query, hits: [], done: true, truncated });
    };

    try {
      const iterator = walk(request, controller.signal);

      for (;;) {
        const next = await iterator.next();

        if (controller.signal.aborted) {
          return;
        }

        if (next.done) {
          finish(next.value.truncated);
          return;
        }

        emit({
          root: request.root,
          query: request.query,
          hits: next.value,
          done: false,
          truncated: false,
        });
      }
    } catch {
      // A walk that throws has to end the search too, or the palette waits forever.
      if (!controller.signal.aborted) {
        finish(false);
      }
    } finally {
      if (current === controller) {
        current = null;
      }
    }
  }

  return {
    start(request) {
      current?.abort();
      const controller = new AbortController();
      current = controller;
      void run(request, controller);
    },
    cancel() {
      current?.abort();
      current = null;
    },
  };
}
