import type { FileEntry } from "./files";

/** A file or folder found under the searched root. */
export interface SearchHit extends FileEntry {
  /** The path from the searched root, so two files with one name read apart. */
  relativePath: string;
  /** How well the name matched, lower being better. */
  score: MatchScore;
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
 * the entries walked past that the list would show, and `stats` the ones that
 * had to be stat-ed.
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

/** How the name matched: the whole name, its start, or somewhere inside. */
export type MatchScore = 0 | 1 | 2;

/**
 * How well `name` matches `query`, or null when it does not match at all.
 * Lower is better: 0 is the whole name, 1 starts with the query, 2 contains it.
 */
export function scoreName(name: string, query: string): MatchScore | null {
  const needle = query.trim().toLowerCase();

  if (needle.length === 0) {
    return null;
  }

  const folded = name.toLowerCase();

  if (folded === needle) {
    return 0;
  }

  if (folded.startsWith(needle)) {
    return 1;
  }

  return folded.includes(needle) ? 2 : null;
}

/**
 * Whether `name` matches `query`, ignoring case. An empty query matches
 * nothing, so opening search never walks the whole tree.
 */
export function matchesName(name: string, query: string): boolean {
  return scoreName(name, query) !== null;
}
