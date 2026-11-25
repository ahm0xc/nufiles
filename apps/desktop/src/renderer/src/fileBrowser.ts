import type { DirectoryListing, FileEntry, ListFailure } from "../../shared/files";

export type BrowserState =
  | { phase: "loading"; path: string }
  | { phase: "error"; path: string; error: ListFailure }
  | { phase: "browsing"; listing: DirectoryListing; selectedPath: string | null }
  | {
      phase: "renaming";
      listing: DirectoryListing;
      entry: FileEntry;
      draft: string;
      error: string | null;
    };

export type BrowserAction =
  | { type: "load"; path: string }
  | { type: "loaded"; listing: DirectoryListing; select: string | null }
  | { type: "failed"; path: string; error: ListFailure }
  | { type: "select"; delta: number; path?: string }
  | { type: "startRename" }
  | { type: "draft"; value: string }
  | { type: "renameFailed"; message: string }
  | { type: "cancelRename" };

function previousSelection(state: BrowserState): string | null {
  if (state.phase === "browsing") {
    return state.selectedPath;
  }

  if (state.phase === "renaming") {
    return state.entry.path;
  }

  return null;
}

export function selectedEntry(state: BrowserState): FileEntry | null {
  if (state.phase === "browsing") {
    return state.listing.entries.find((entry) => entry.path === state.selectedPath) ?? null;
  }

  if (state.phase === "renaming") {
    return state.entry;
  }

  return null;
}

export function isDirectory(entry: FileEntry): boolean {
  return entry.kind === "directory";
}

export function parentPath(path: string): string {
  const trimmed = path.replace(/\/+$/, "");
  const index = trimmed.lastIndexOf("/");

  return index <= 0 ? "/" : trimmed.slice(0, index);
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

      return { phase: "browsing", listing, selectedPath };
    }

    case "failed":
      return { phase: "error", path: action.path, error: action.error };

    case "select": {
      if (state.phase !== "browsing") {
        return state;
      }

      const { entries } = state.listing;

      if (entries.length === 0) {
        return state;
      }

      if (action.path !== undefined) {
        return entries.some((entry) => entry.path === action.path)
          ? { ...state, selectedPath: action.path }
          : state;
      }

      const current = entries.findIndex((entry) => entry.path === state.selectedPath);
      const next = Math.min(Math.max(current + action.delta, 0), entries.length - 1);

      return { ...state, selectedPath: entries[next].path };
    }

    case "startRename": {
      if (state.phase !== "browsing") {
        return state;
      }

      const entry = state.listing.entries.find((item) => item.path === state.selectedPath);

      if (!entry) {
        return state;
      }

      return { phase: "renaming", listing: state.listing, entry, draft: entry.name, error: null };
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
        selectedPath: state.entry.path,
      };
    }
  }
}
