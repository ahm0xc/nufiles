import type { DirectoryListing, FileEntry, ListFailure, ListResult } from "../../shared/files";
import type { SortOrder } from "../../shared/sorting";
import { withSortOrder } from "../../shared/sorting";

export interface Selection {
  paths: string[];
  anchorPath: string | null;
  activePath: string | null;
}

export type BrowserState =
  | { phase: "loading"; path: string }
  | { phase: "error"; path: string; error: ListFailure }
  | { phase: "browsing"; listing: DirectoryListing; selection: Selection }
  | {
      phase: "renaming";
      listing: DirectoryListing;
      selection: Selection;
      entry: FileEntry;
      draft: string;
      error: string | null;
    };

export type BrowserAction =
  | { type: "load"; path: string }
  | { type: "loaded"; listing: DirectoryListing; select: string | null }
  | { type: "failed"; path: string; error: ListFailure }
  | { type: "sort"; path: string; order: SortOrder }
  | { type: "select"; path: string }
  | { type: "extend"; path: string; parentVisible: boolean }
  | { type: "toggle"; path: string }
  | { type: "startRename" }
  | { type: "draft"; value: string }
  | { type: "renameFailed"; message: string }
  | { type: "cancelRename" }
  | { type: "changed"; result: ListResult }
  | { type: "clearSelection" };

function single(path: string | null): Selection {
  return {
    paths: path === null ? [] : [path],
    anchorPath: path,
    activePath: path,
  };
}

function previousSelection(state: BrowserState): string | null {
  if (state.phase === "browsing") {
    return state.selection.activePath;
  }

  if (state.phase === "renaming") {
    return state.entry.path;
  }

  return null;
}

export function selectedEntry(state: BrowserState): FileEntry | null {
  if (state.phase === "browsing") {
    const active = state.selection.activePath;

    return active === null
      ? null
      : (state.listing.entries.find((entry) => entry.path === active) ?? null);
  }

  if (state.phase === "renaming") {
    return state.entry;
  }

  return null;
}

export function isDirectory(entry: FileEntry): boolean {
  return entry.kind === "directory";
}

/**
 * The row to select once `removedPaths` are gone: the one after the removed
 * rows, else the one before them, else whatever is left in between.
 */
export function selectionAfterRemoval(entries: FileEntry[], removedPaths: string[]): string | null {
  const removed = new Set(removedPaths);
  const isRemoved = (entry: FileEntry): boolean => removed.has(entry.path);
  const first = entries.findIndex(isRemoved);

  if (first === -1) {
    return null;
  }

  const last = entries.findLastIndex(isRemoved);
  const survivor =
    entries.slice(last + 1).find((entry) => !isRemoved(entry)) ??
    entries.slice(0, first).findLast((entry) => !isRemoved(entry)) ??
    // Only rows between the removed ones are left, as when the first and the
    // last row go together: the selection must not vanish while rows remain.
    entries.slice(first, last).findLast((entry) => !isRemoved(entry));

  return survivor?.path ?? null;
}

export const PARENT_ROW_PATH = "..";

function isVisible(path: string, listing: DirectoryListing): boolean {
  return path === PARENT_ROW_PATH || listing.entries.some((entry) => entry.path === path);
}

/** The neighbour to fall back to, unless it was removed by the same change. */
function survivingNeighbour(
  previous: DirectoryListing,
  next: DirectoryListing,
  removed: string[],
): string | null {
  const candidate = selectionAfterRemoval(previous.entries, removed);

  return candidate !== null && isVisible(candidate, next) ? candidate : null;
}

/**
 * Keeps as much of the current selection as still exists after an external
 * change, falling back to the same neighbour rule used for local deletions.
 */
export function reconcileSelection(
  previous: DirectoryListing,
  next: DirectoryListing,
  selection: Selection,
): Selection {
  // One set for the whole pass: checking each selected path against the list
  // made a refresh with everything selected quadratic.
  const visible = new Set(next.entries.map((entry) => entry.path));
  const stays = (path: string): boolean => path === PARENT_ROW_PATH || visible.has(path);
  const kept = selection.paths.filter(stays);

  if (kept.length === selection.paths.length) {
    return selection;
  }

  const active =
    selection.activePath !== null && stays(selection.activePath)
      ? selection.activePath
      : (kept.at(-1) ?? null);
  const anchor =
    selection.anchorPath !== null && stays(selection.anchorPath) ? selection.anchorPath : active;

  if (kept.length > 0) {
    return { paths: kept, anchorPath: anchor, activePath: active };
  }

  const removed = selection.paths.filter((path) => path !== PARENT_ROW_PATH);

  return single(active ?? survivingNeighbour(previous, next, removed));
}

export function parentPath(path: string): string {
  const trimmed = path.replace(/\/+$/, "");
  const index = trimmed.lastIndexOf("/");

  return index <= 0 ? "/" : trimmed.slice(0, index);
}

export function showsParentRow(path: string, home: string | null): boolean {
  if (home === null || path === home) {
    return false;
  }

  return parentPath(path) !== path;
}

export function fileBrowserReducer(state: BrowserState, action: BrowserAction): BrowserState {
  switch (action.type) {
    case "load":
      return { phase: "loading", path: action.path };

    case "loaded": {
      const { listing } = action;
      const paths = new Set(listing.entries.map((entry) => entry.path));
      const previous = previousSelection(state);
      const selectedPath =
        (action.select !== null && paths.has(action.select) ? action.select : null) ??
        (previous !== null && paths.has(previous) ? previous : null) ??
        listing.entries[0]?.path ??
        null;

      return { phase: "browsing", listing, selection: single(selectedPath) };
    }

    case "failed":
      return { phase: "error", path: action.path, error: action.error };

    case "sort": {
      if (state.phase !== "browsing" && state.phase !== "renaming") {
        return state;
      }

      if (state.listing.path !== action.path) {
        return state;
      }

      return { ...state, listing: withSortOrder(state.listing, action.order) };
    }

    case "select": {
      if (state.phase !== "browsing") {
        return state;
      }

      return isVisible(action.path, state.listing)
        ? { ...state, selection: single(action.path) }
        : state;
    }

    case "toggle": {
      if (state.phase !== "browsing" || !isVisible(action.path, state.listing)) {
        return state;
      }

      const selected = state.selection.paths.includes(action.path);
      const paths = selected
        ? state.selection.paths.filter((path) => path !== action.path)
        : [...state.selection.paths, action.path];

      return {
        ...state,
        selection: {
          paths,
          anchorPath: action.path,
          activePath: selected ? (paths.at(-1) ?? null) : action.path,
        },
      };
    }

    case "extend": {
      if (state.phase !== "browsing") {
        return state;
      }

      const entries = state.listing.entries.map((entry) => entry.path);
      const visible = action.parentVisible ? [PARENT_ROW_PATH, ...entries] : entries;
      const target = visible.indexOf(action.path);

      if (target === -1) {
        return state;
      }

      const candidate = state.selection.anchorPath ?? state.selection.activePath;
      const anchor = candidate !== null && visible.includes(candidate) ? candidate : action.path;
      const from = visible.indexOf(anchor);

      return {
        ...state,
        selection: {
          paths: visible.slice(Math.min(from, target), Math.max(from, target) + 1),
          anchorPath: anchor,
          activePath: action.path,
        },
      };
    }

    case "startRename": {
      if (state.phase !== "browsing" || state.selection.paths.length !== 1) {
        return state;
      }

      const entry = state.listing.entries.find((item) => item.path === state.selection.paths[0]);

      if (!entry) {
        return state;
      }

      return {
        phase: "renaming",
        listing: state.listing,
        selection: single(entry.path),
        entry,
        draft: entry.name,
        error: null,
      };
    }

    case "draft": {
      if (state.phase !== "renaming") {
        return state;
      }

      return { ...state, draft: action.value, error: null };
    }

    case "renameFailed": {
      if (state.phase !== "renaming") {
        return state;
      }

      return { ...state, error: action.message };
    }

    case "cancelRename": {
      if (state.phase !== "renaming") {
        return state;
      }

      return {
        phase: "browsing",
        listing: state.listing,
        selection: single(state.entry.path),
      };
    }

    case "changed": {
      if (state.phase !== "browsing" && state.phase !== "renaming") {
        return state;
      }

      if (!action.result.ok) {
        return state.listing.path === action.result.error.path
          ? { phase: "error", path: action.result.error.path, error: action.result.error }
          : state;
      }

      const { listing } = action.result;

      if (listing.path !== state.listing.path) {
        return state;
      }

      if (state.phase === "browsing") {
        return {
          phase: "browsing",
          listing,
          selection: reconcileSelection(state.listing, listing, state.selection),
        };
      }

      // The item being renamed disappeared (or was renamed) outside the app.
      if (!listing.entries.some((entry) => entry.path === state.entry.path)) {
        return {
          phase: "browsing",
          listing,
          selection: single(survivingNeighbour(state.listing, listing, [state.entry.path])),
        };
      }

      // Keep the original entry so the rename input isn't reset while typing.
      return { ...state, listing };
    }

    case "clearSelection": {
      if (state.phase !== "browsing") {
        return state;
      }

      return { ...state, selection: single(null) };
    }
  }
}
