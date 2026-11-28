import { searchDefaults } from "../../../shared/search";
import type { SearchBatch, SearchHit } from "../../../shared/search";

/** Which of the three states the palette is in. */
export interface SearchView {
  /** Idle has no query, searching has a walk running, results has one that ended. */
  phase: "idle" | "searching" | "results";
  query: string;
  hits: SearchHit[];
  truncated: boolean;
}

export const emptySearch: SearchView = {
  phase: "idle",
  query: "",
  hits: [],
  truncated: false,
};

export type SearchAction = { type: "query"; query: string } | { type: "batch"; batch: SearchBatch };

/** Hits arrive in disk order, so the list is sorted by name to stay readable. */
export function compareHits(a: SearchHit, b: SearchHit): number {
  return a.name.localeCompare(b.name) || a.path.localeCompare(b.path);
}

/**
 * Adds `next` to `current`, keeping one row per path and never more rows than
 * the walk's own limit.
 */
export function mergeHits(
  current: SearchHit[],
  next: SearchHit[],
  limit: number = searchDefaults.limit,
): SearchHit[] {
  if (next.length === 0) {
    return current;
  }

  const byPath = new Map(current.map((hit) => [hit.path, hit]));

  for (const hit of next) {
    byPath.set(hit.path, hit);
  }

  return [...byPath.values()].sort(compareHits).slice(0, limit);
}

export function searchReducer(state: SearchView, action: SearchAction): SearchView {
  switch (action.type) {
    case "query": {
      const { query } = action;

      // The caret moved or a space was typed, not a different search.
      if (query.trim() === state.query.trim()) {
        return { ...state, query };
      }

      return {
        phase: query.trim() === "" ? "idle" : "searching",
        query,
        hits: [],
        truncated: false,
      };
    }

    case "batch": {
      // A batch from a query that has been left behind is dropped, not merged.
      if (state.phase === "idle" || action.batch.query !== state.query.trim()) {
        return state;
      }

      return {
        phase: action.batch.done ? "results" : "searching",
        query: state.query,
        hits: mergeHits(state.hits, action.batch.hits),
        truncated: state.truncated || action.batch.truncated,
      };
    }
  }
}
