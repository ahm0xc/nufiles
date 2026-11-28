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

/**
 * Hits arrive in disk order, so the list is ordered by how well the name
 * matched, then by the shortest name, which is the one a typist meant.
 */
export function compareHits(a: SearchHit, b: SearchHit): number {
  return (
    a.score - b.score ||
    a.name.length - b.name.length ||
    a.name.localeCompare(b.name) ||
    a.path.localeCompare(b.path)
  );
}

/** Where the query sits in the name, so the match can be marked. */
export function matchRange(name: string, query: string): { start: number; end: number } | null {
  const needle = query.trim().toLowerCase();
  const folded = name.toLowerCase();

  // Folding can change a name's length (Turkish dotted I, some ligatures), and
  // an index taken from the folded name would then land on the wrong letters.
  if (needle === "" || folded.length !== name.length) {
    return null;
  }

  const start = folded.indexOf(needle);

  return start === -1 ? null : { start, end: start + needle.length };
}

/**
 * What the palette says when no row is in the list. A walk that ran out of time
 * or hit the result limit has not proven that nothing matches.
 */
export function emptyMessage(view: SearchView): string {
  if (view.query.trim() === "") {
    return "Type to search this folder.";
  }

  if (view.phase === "searching") {
    return "Searching…";
  }

  return view.truncated ? "No matches yet, the search ran out of time." : "No matches.";
}

/** The count under the list, and whether the walk is still going or stopped early. */
export function statusText(view: SearchView): string {
  const count = view.hits.length;

  if (view.phase === "idle") {
    return "Type a name to search this folder";
  }

  if (view.phase === "searching") {
    return count === 0 ? "Searching…" : `${count} found, still searching…`;
  }

  if (view.truncated) {
    return `${count} results, keep typing`;
  }

  return `${count} ${count === 1 ? "result" : "results"}`;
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
