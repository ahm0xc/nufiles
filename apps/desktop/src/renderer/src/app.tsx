import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import type { DirectoryListing, ListResult } from "../../shared/files";
import type { BrowserState } from "./fileBrowser";
import { fileBrowserReducer, isDirectory, parentPath, selectedEntry } from "./fileBrowser";
import { FileList } from "./fileList";
import { PermissionDialog } from "./permissionDialog";

const initialState: BrowserState = { phase: "loading", path: "" };

function childPath(parent: string, name: string): string {
  return parent.endsWith("/") ? `${parent}${name}` : `${parent}/${name}`;
}

function messageOf(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);

  return message.replace(/^Error invoking remote method '[^']+':\s*(?:Error:\s*)?/, "");
}

function folderNameOf(path: string): string {
  return path.split("/").findLast((segment) => segment.length > 0) ?? path;
}

function displayPath(path: string, home: string | null): string {
  if (!home || home === "/") {
    return path;
  }

  if (path === home) {
    return "~";
  }

  if (path.startsWith(`${home}/`)) {
    return `~${path.slice(home.length)}`;
  }

  return path;
}

function App(): React.JSX.Element {
  const [state, dispatch] = useReducer(fileBrowserReducer, initialState);
  const [home, setHome] = useState<string | null>(null);
  const requestRef = useRef(0);
  const [retained, setRetained] = useState<{
    listing: DirectoryListing;
    selectedPath: string | null;
  } | null>(null);
  const cancelRef = useRef(false);
  const committingRef = useRef(false);
  const [permissionDismissed, setPermissionDismissed] = useState(false);

  const load = useCallback(async (path: string, select: string | null): Promise<void> => {
    const request = requestRef.current + 1;
    requestRef.current = request;
    setPermissionDismissed(false);
    dispatch({ type: "load", path });

    let result: ListResult;

    try {
      result = await window.api.files.list(path);
    } catch (error) {
      if (request !== requestRef.current) {
        return;
      }

      dispatch({
        type: "failed",
        path,
        error: { code: "unknown", path, message: messageOf(error) },
      });
      return;
    }

    if (request !== requestRef.current) {
      return;
    }

    if (!result.ok) {
      dispatch({ type: "failed", path, error: result.error });
      return;
    }

    dispatch({ type: "loaded", listing: result.listing, select });
  }, []);

  const cancelRename = useCallback((): void => {
    cancelRef.current = true;
    dispatch({ type: "cancelRename" });
  }, []);

  const commitRename = useCallback(
    async (value: string): Promise<void> => {
      if (cancelRef.current) {
        cancelRef.current = false;
        return;
      }

      if (state.phase !== "renaming" || committingRef.current) {
        return;
      }

      const { entry, listing } = state;
      const name = value.trim();

      if (name === entry.name) {
        dispatch({ type: "cancelRename" });
        return;
      }

      committingRef.current = true;

      setRetained({ listing, selectedPath: entry.path });

      try {
        await window.api.files.rename(entry.path, name);
        await load(listing.path, childPath(listing.path, name));
      } catch (error) {
        dispatch({ type: "renameFailed", message: messageOf(error) });
      } finally {
        committingRef.current = false;
      }
    },
    [state, load],
  );

  useEffect(() => {
    let active = true;

    async function start(): Promise<void> {
      setPermissionDismissed(false);

      try {
        const directory = await window.api.files.home();

        if (!active) {
          return;
        }

        setHome(directory);
        void load(directory, null);
      } catch (error) {
        if (!active) {
          return;
        }

        dispatch({
          type: "failed",
          path: "",
          error: { code: "unknown", path: "", message: messageOf(error) },
        });
      }
    }

    void start();

    return () => {
      active = false;
    };
  }, [load]);

  const permissionError =
    state.phase === "error" && state.error.code === "permission-denied" ? state.error : null;
  const showPermissionDialog = permissionError !== null && !permissionDismissed;

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      if (showPermissionDialog) {
        if (event.key === "Escape") {
          event.preventDefault();
          setPermissionDismissed(true);
        }

        return;
      }

      if (state.phase === "renaming") {
        if (event.key === "Escape" && !(event.target instanceof HTMLInputElement)) {
          event.preventDefault();
          cancelRename();
        }

        return;
      }

      if (event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }

      if (state.phase === "error") {
        if (event.key === "ArrowLeft") {
          const parent = parentPath(state.path);
          event.preventDefault();

          if (parent !== state.path) {
            void load(parent, state.path);
          }
        }

        return;
      }

      if (state.phase !== "browsing") {
        return;
      }

      const selected = selectedEntry(state);

      switch (event.key) {
        case "ArrowDown":
          event.preventDefault();
          dispatch({ type: "select", delta: 1 });
          break;

        case "ArrowUp":
          event.preventDefault();
          dispatch({ type: "select", delta: -1 });
          break;

        case "ArrowRight":
          if (selected && isDirectory(selected)) {
            event.preventDefault();
            setRetained({ listing: state.listing, selectedPath: selected.path });
            void load(selected.path, null);
          }
          break;

        case "ArrowLeft": {
          const parent = parentPath(state.listing.path);
          event.preventDefault();

          if (parent !== state.listing.path) {
            setRetained({ listing: state.listing, selectedPath: state.selectedPath });
            void load(parent, state.listing.path);
          }
          break;
        }

        case "Enter":
          event.preventDefault();
          cancelRef.current = false;
          dispatch({ type: "startRename" });
          break;

        default:
          break;
      }
    }

    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [state, load, cancelRename, showPermissionDialog]);

  const displayedListing =
    state.phase === "browsing" || state.phase === "renaming"
      ? state.listing
      : state.phase === "loading"
        ? (retained?.listing ?? null)
        : null;

  const displayedSelection =
    state.phase === "browsing"
      ? state.selectedPath
      : state.phase === "renaming"
        ? state.entry.path
        : (retained?.selectedPath ?? null);

  const renaming = state.phase === "renaming" ? { entry: state.entry, draft: state.draft } : null;

  const barPath =
    state.phase === "browsing" || state.phase === "renaming" ? state.listing.path : state.path;

  const barError =
    state.phase === "error" ? state.error.message : state.phase === "renaming" ? state.error : null;

  return (
    <div className="flex h-full flex-col bg-neutral-950 text-neutral-100">
      <div className="flex h-9 shrink-0 items-center gap-3 border-b border-white/5 px-4 font-mono text-[11px] text-neutral-400">
        {barError ? (
          <span className="min-w-0 flex-1 truncate text-red-400">{barError}</span>
        ) : (
          <span dir="rtl" title={barPath} className="min-w-0 flex-1 truncate text-left">
            <span dir="ltr">{displayPath(barPath, home)}</span>
          </span>
        )}
        {state.phase === "loading" && <span className="shrink-0 text-neutral-500">Loading...</span>}
      </div>

      {displayedListing ? (
        <FileList
          listing={displayedListing}
          selectedPath={displayedSelection}
          renaming={renaming}
          dimmed={state.phase === "loading"}
          onSelect={(path) => dispatch({ type: "select", delta: 0, path })}
          onDraft={(value) => dispatch({ type: "draft", value })}
          onCommit={(value) => void commitRename(value)}
          onCancel={cancelRename}
        />
      ) : (
        <div className="flex flex-1 items-center justify-center text-[13px] text-neutral-500">
          {state.phase === "loading" ? "Loading..." : null}
        </div>
      )}

      {showPermissionDialog && permissionError ? (
        <PermissionDialog
          folderName={folderNameOf(permissionError.path)}
          onOpenSettings={() => void window.api.files.openPermissionSettings()}
          onRetry={() => void load(permissionError.path, null)}
          onDismiss={() => setPermissionDismissed(true)}
        />
      ) : null}
    </div>
  );
}

export default App;
