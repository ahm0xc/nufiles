import { opendir } from "node:fs/promises";
import type { Dir } from "node:fs";
import { join, relative } from "node:path";
import { isAppBundleName } from "../shared/files";
import { matchesName } from "../shared/search";
import type { SearchHit, SearchRequest, SearchSummary } from "../shared/search";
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
      handle = await opendir(directory);
    } catch {
      // An unreadable folder is not a failed search, it is one folder to skip.
      continue;
    }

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

      if (!matchesName(dirent.name, request.query)) {
        continue;
      }

      stats += 1;
      const entry = await entryFromDirent(directory, dirent);

      if (entry === null) {
        continue;
      }

      hits += 1;
      batch.push({ ...entry, relativePath: relative(request.root, path) });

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
  }

  if (batch.length > 0) {
    yield batch;
  }

  return summary();
}
