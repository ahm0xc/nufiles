import type { FileEntry } from "./files";

/** A file or folder found under the searched root. */
export interface SearchHit extends FileEntry {
  /** The path from the searched root, so two files with one name read apart. */
  relativePath: string;
}

export interface SearchRequest {
  root: string;
  query: string;
  /** Stops the walk once this many hits have been handed over. */
  limit: number;
  /** Stops a walk over a tree too big to finish while the user waits. */
  budgetMs: number;
}

/**
 * How a finished walk ended, besides the hits it already yielded. `seen` counts
 * every entry walked past, `stats` only the ones that had to be stat-ed.
 */
export interface SearchSummary {
  truncated: boolean;
  seen: number;
  stats: number;
}

export const searchDefaults = {
  limit: 200,
  budgetMs: 5000,
} as const;

/**
 * One batch for one window. `query` names the walk it belongs to, so a batch
 * from a superseded walk is dropped instead of shown.
 */
export interface SearchBatch {
  root: string;
  query: string;
  hits: SearchHit[];
  done: boolean;
  truncated: boolean;
}

/**
 * Whether `name` contains `query`, ignoring case. An empty query matches
 * nothing, so opening search never walks the whole tree.
 */
export function matchesName(name: string, query: string): boolean {
  const needle = query.trim().toLowerCase();

  return needle.length > 0 && name.toLowerCase().includes(needle);
}
