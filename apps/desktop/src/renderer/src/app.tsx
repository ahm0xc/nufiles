import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { FolderX } from "lucide-react";
import { isAppBundle, isAppBundleName } from "../../shared/files";
import type {
  DirectoryListing,
  FileEntry,
  FileShortcut,
  ListResult,
  PathTarget,
} from "../../shared/files";
import type { Favorite } from "../../shared/favorites";
import type { LocationEntry } from "../../shared/locations";
import { nextSortOrder } from "../../shared/sorting";
import type { SortKey } from "../../shared/sorting";
import { defaultColumns, toggleColumn } from "../../shared/columns";
import type { ColumnKey, Columns } from "../../shared/columns";
import type { SearchHit } from "../../shared/search";
import type { BrowserState, Selection } from "./fileBrowser";
import {
  fileBrowserReducer,
  isDirectory,
  PARENT_ROW_PATH,
  parentPath,
  selectedEntry,
  selectionAfterRemoval,
  showsParentRow,
} from "./fileBrowser";
import { CustomTitleBar } from "./customTitleBar";
import { FileList } from "./fileList";
import { GoToPathDialog } from "./goToPathDialog";
import { displayPath } from "./lib/format";
import { Keycap } from "./keycap";
import {
  canGoBack,
  canGoForward,
  emptyHistory,
  historyTarget,
  pushHistory,
} from "./lib/navigationHistory";
import type { NavigationHistory } from "./lib/navigationHistory";
import type { FileCommandId, MenuTarget } from "./lib/fileCommands";
import { entryCommandGroups, isFileCommandDisabled } from "./lib/fileCommands";
import { openCommandMenu } from "./lib/commandMenu";
import type { FavoriteCommandId } from "./lib/favoriteCommands";
import { typeAheadAppend, typeAheadBackspace } from "./lib/typeAhead";
import type { TypeAheadState } from "./lib/typeAhead";
import { PermissionDialog } from "./permissionDialog";
import { SearchPalette } from "./searchPalette";
import { Sidebar } from "./sidebar";
import { ShortcutsDialog } from "./shortcutsDialog";
import { TerminalPanel } from "./terminalPanel";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "./components/ui/resizable";
import { usePanelRef } from "react-resizable-panels";

const initialState: BrowserState = { phase: "loading", path: "" };

const emptySelection: Selection = { paths: [], anchorPath: null, activePath: null };

function childPath(parent: string, name: string): string {
  return parent.endsWith("/") ? `${parent}${name}` : `${parent}/${name}`;
}

/** App bundles are directories, but they are opened like files, not browsed. */
function opensAsFolder(entry: FileEntry): boolean {
  return isDirectory(entry) && !isAppBundle(entry);
}

function messageOf(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);

  return message.replace(/^Error invoking remote method '[^']+':\s*(?:Error:\s*)?/, "");
}

function folderNameOf(path: string): string {
  return path.split("/").findLast((segment) => segment.length > 0) ?? path;
}

function isTextInput(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    (target instanceof HTMLElement && target.isContentEditable)
  );
}

/**
 * The character a type-ahead search consumes, or null for navigation keys,
 * auto-repeat and input-method composition.
 */
function typeAheadCharacter(event: KeyboardEvent): string | null {
  if (event.isComposing || event.repeat || [...event.key].length !== 1) {
    return null;
  }

  return event.key;
}

function LoadingView(): React.JSX.Element {
  return (
    <div className="flex flex-1 items-center justify-center text-[12px] text-muted-foreground">
      Loading…
    </div>
  );
}

function ErrorView({
  message,
  canGoUp,
  onGoUp,
}: {
  message: string;
  canGoUp: boolean;
  onGoUp: () => void;
}): React.JSX.Element {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-4 px-8 pb-10 text-center">
      <span className="flex size-11 items-center justify-center rounded-full bg-muted">
        <FolderX className="size-5 text-muted-foreground" strokeWidth={1.5} />
      </span>
      <div className="flex max-w-sm flex-col gap-1">
        <p className="text-[13px] font-medium text-foreground">Can’t open this folder</p>
        <p className="break-words text-[12px] leading-5 text-muted-foreground">{message}</p>
      </div>
      {canGoUp ? (
        <button
          type="button"
          onClick={onGoUp}
          className="inline-flex h-8 items-center rounded-md border border-border bg-card px-3 text-[12px] font-medium text-foreground outline-none transition-colors duration-150 ease-out-quart hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring/40"
        >
          Go up one level
        </button>
      ) : null}
    </div>
  );
}

function App(): React.JSX.Element {
  const [state, dispatch] = useReducer(fileBrowserReducer, initialState);
  const [home, setHome] = useState<string | null>(null);
  const homeRef = useRef<string | null>(null);
  const requestRef = useRef(0);
  // Typed keys accumulate here so rapid letters narrow the same search.
  const typeAheadRef = useRef<TypeAheadState | null>(null);
  const [retained, setRetained] = useState<{
    listing: DirectoryListing;
    selection: Selection;
  } | null>(null);
  const cancelRef = useRef(false);
  const committingRef = useRef(false);
  const [permissionDismissed, setPermissionDismissed] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [favorites, setFavorites] = useState<Favorite[]>([]);
  const [locations, setLocations] = useState<LocationEntry[]>([]);
  const [columns, setColumns] = useState<Columns>(defaultColumns);
  // Dotfiles stay out of the list unless the user asks for them, and the
  // setting survives navigation. A ref keeps `load` from changing identity.
  const showHiddenRef = useRef(false);
  const [cutPaths, setCutPaths] = useState<string[]>([]);
  const [quickLookOpen, setQuickLookOpen] = useState(false);
  const [goToPathOpen, setGoToPathOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [terminalOpen, setTerminalOpen] = useState(false);
  const [terminalFocused, setTerminalFocused] = useState(false);
  const [terminalDragging, setTerminalDragging] = useState(false);
  const terminalPanel = usePanelRef();
  const [sidebarVisible, setSidebarVisible] = useState(true);
  const [history, setHistory] = useState<NavigationHistory>(emptyHistory);
  // Set when a load is a history traversal, so it doesn't push a new entry.
  const traversingRef = useRef(false);
  // The active row's element, so ⌘↵ can open its menu where the row sits.
  const activeRowRef = useRef<HTMLDivElement | null>(null);

  const recordHistory = useCallback((path: string): void => {
    setHistory((current) => pushHistory(current, path));
  }, []);

  const clearTypeAhead = useCallback((): void => {
    typeAheadRef.current = null;
  }, []);

  const load = useCallback(
    async (path: string, select: string | null): Promise<void> => {
      clearTypeAhead();
      const record = !traversingRef.current;
      traversingRef.current = false;
      const request = requestRef.current + 1;
      requestRef.current = request;
      setPermissionDismissed(false);
      setNotice(null);
      dispatch({ type: "load", path });
      // Watch before reading so changes made while the listing is read are caught.
      void window.api.files.watch(path, showHiddenRef.current).catch(() => undefined);

      let result: ListResult;

      try {
        result = await window.api.files.list(path, showHiddenRef.current);
      } catch (error) {
        if (request !== requestRef.current) {
          return;
        }

        dispatch({
          type: "failed",
          path,
          error: { code: "unknown", path, message: messageOf(error) },
        });
        void window.api.files.watch(null).catch(() => undefined);
        return;
      }

      if (request !== requestRef.current) {
        return;
      }

      if (!result.ok) {
        dispatch({ type: "failed", path, error: result.error });
        void window.api.files.watch(null).catch(() => undefined);
        return;
      }

      dispatch({ type: "loaded", listing: result.listing, select });

      if (record) {
        recordHistory(result.listing.path);
      }

      if (
        result.listing.entries.length === 0 &&
        showsParentRow(result.listing.path, homeRef.current)
      ) {
        dispatch({ type: "select", path: PARENT_ROW_PATH });
      }
    },
    [recordHistory, clearTypeAhead],
  );

  const cancelRename = useCallback((): void => {
    cancelRef.current = true;
    clearTypeAhead();
    dispatch({ type: "cancelRename" });
  }, [clearTypeAhead]);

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

      setRetained({ listing, selection: state.selection });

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

  const toggleHiddenFiles = useCallback((): void => {
    showHiddenRef.current = !showHiddenRef.current;

    // Reload in place so the toggle takes effect without leaving the folder.
    if (state.phase === "browsing") {
      void load(state.listing.path, state.selection.activePath);
    } else if (state.phase === "renaming") {
      void load(state.listing.path, state.entry.path);
    }
  }, [state, load]);

  const goUp = useCallback((): void => {
    if (state.phase === "browsing") {
      const parent = parentPath(state.listing.path);

      if (parent !== state.listing.path) {
        setRetained({ listing: state.listing, selection: state.selection });
        void load(parent, state.listing.path);
      }

      return;
    }

    if (state.phase === "error") {
      const parent = parentPath(state.path);

      if (parent !== state.path) {
        void load(parent, state.path);
      }
    }
  }, [state, load]);

  const travel = useCallback(
    (delta: number): void => {
      if (state.phase === "renaming") {
        return;
      }

      const target = historyTarget(history, delta);

      if (target === null) {
        return;
      }

      traversingRef.current = true;
      setHistory({ ...history, index: history.index + delta });
      void load(target, null);
    },
    [history, state, load],
  );

  const goBack = useCallback((): void => travel(-1), [travel]);

  const goForward = useCallback((): void => travel(1), [travel]);

  const openSidebarPath = useCallback(
    (path: string): void => {
      if (state.phase === "renaming") {
        return;
      }

      if (state.phase === "browsing") {
        setRetained({ listing: state.listing, selection: state.selection });
      }

      void load(path, null);
    },
    [state, load],
  );

  const closeGoToPath = useCallback((): void => setGoToPathOpen(false), []);

  const closeSearch = useCallback((): void => setSearchOpen(false), []);

  const closeShortcuts = useCallback((): void => setShortcutsOpen(false), []);

  // The split is the source of truth for whether the terminal is showing: a
  // drag, an arrow key on the divider and ⌘J all end up in `onResize`, and
  // the app only mirrors the result. Nothing else writes this state.
  const setTerminalVisible = useCallback((visible: boolean): void => {
    setTerminalOpen((current) => (current === visible ? current : visible));
  }, []);

  // The panel starts open at its default size while the terminal starts closed.
  // This tracks that first measurement so the initial collapse can happen after
  // the default is known, and no shell is started by the panel settling.
  const terminalInit = useRef<"measuring" | "collapsing" | "ready">("measuring");
  const [terminalReady, setTerminalReady] = useState(false);

  const markTerminalReady = useCallback((): void => {
    if (terminalInit.current !== "ready") {
      terminalInit.current = "ready";
      setTerminalReady(true);
    }
  }, []);

  const closeTerminal = useCallback((): void => {
    const panel = terminalPanel.current;

    if (panel === null) {
      return;
    }

    markTerminalReady();
    panel.collapse();
    setTerminalVisible(false);
  }, [markTerminalReady, setTerminalVisible, terminalPanel]);

  const toggleTerminal = useCallback((): void => {
    const panel = terminalPanel.current;

    if (panel === null) {
      return;
    }

    markTerminalReady();

    if (panel.isCollapsed()) {
      panel.expand();
      setTerminalVisible(true);
    } else {
      panel.collapse();
      setTerminalVisible(false);
    }
  }, [markTerminalReady, setTerminalVisible, terminalPanel]);

  const chooseSearchHit = useCallback(
    (hit: SearchHit, openWithApp: boolean): void => {
      setSearchOpen(false);
      clearTypeAhead();

      // ⌘Enter launches a file, and an app bundle is a file for this purpose.
      if (openWithApp && !opensAsFolder(hit)) {
        void window.api.files.openPath(hit.path).then((result) => {
          if (!result.ok) {
            setNotice(result.message);
          }
        });

        return;
      }

      if (state.phase === "browsing") {
        setRetained({ listing: state.listing, selection: state.selection });
      }

      // Enter takes a folder into it and shows a file where it lives.
      if (opensAsFolder(hit)) {
        void load(hit.path, null);
      } else {
        void load(parentPath(hit.path), hit.path);
      }
    },
    [state, load, clearTypeAhead],
  );

  const goToTarget = useCallback(
    (target: PathTarget): void => {
      setGoToPathOpen(false);
      clearTypeAhead();

      if (state.phase === "browsing") {
        setRetained({ listing: state.listing, selection: state.selection });
      }

      // A file, or an app bundle, is shown where it lives rather than opened.
      if (target.kind === "directory" && !isAppBundleName(folderNameOf(target.path))) {
        void load(target.path, null);
      } else {
        void load(parentPath(target.path), target.path);
      }
    },
    [state, load, clearTypeAhead],
  );

  const moveFavorite = useCallback(async (path: string, toIndex: number): Promise<void> => {
    setNotice(null);

    try {
      setFavorites(await window.api.files.moveFavorite(path, toIndex));
    } catch (error) {
      setNotice(messageOf(error));
    }
  }, []);

  const addFavorites = useCallback(async (paths: string[], index: number): Promise<void> => {
    setNotice(null);

    try {
      const result = await window.api.files.addFavorites(paths, index);

      if (result.ok) {
        setFavorites(result.favorites);
      } else {
        setNotice(result.message);
      }
    } catch (error) {
      setNotice(messageOf(error));
    }
  }, []);

  const runFavoriteCommand = useCallback(
    async (id: FavoriteCommandId, favorite: Favorite): Promise<void> => {
      if (id === "open") {
        openSidebarPath(favorite.path);
        return;
      }

      setNotice(null);

      try {
        switch (id) {
          case "reveal":
            await window.api.files.reveal([favorite.path]);
            break;

          case "open-terminal":
            await window.api.files.openTerminal(favorite.path);
            break;

          case "copy-path":
            await window.api.files.copyText(favorite.path);
            break;

          case "remove":
            setFavorites(await window.api.files.removeFavorite(favorite.path));
            break;
        }
      } catch (error) {
        setNotice(messageOf(error));
      }
    },
    [openSidebarPath],
  );

  const restoreDefaults = useCallback(async (): Promise<void> => {
    setNotice(null);

    try {
      setFavorites(await window.api.files.restoreDefaults());
    } catch (error) {
      setNotice(messageOf(error));
    }
  }, []);

  useEffect(() => {
    let active = true;

    async function start(): Promise<void> {
      setPermissionDismissed(false);

      void window.api.files
        .favorites()
        .then((entries) => {
          if (active) {
            setFavorites(entries);
          }

          return entries;
        })
        .catch(() => undefined);

      void window.api.files
        .locations()
        .then((entries) => {
          if (active) {
            setLocations(entries);
          }

          return entries;
        })
        .catch(() => undefined);

      void window.api.files
        .columns()
        .then((stored) => {
          if (active) {
            setColumns(stored);
          }

          return stored;
        })
        .catch(() => undefined);

      try {
        const directory = await window.api.files.home();

        if (!active) {
          return;
        }

        homeRef.current = directory;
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

  useEffect(() => {
    return window.api.files.onChanged((result) => {
      dispatch({ type: "changed", result });
    });
  }, []);

  useEffect(() => {
    let active = true;

    const unsubscribe = window.api.files.onLocationsChanged(() => {
      void window.api.files
        .locations()
        .then((entries) => {
          if (active) {
            setLocations(entries);
          }

          return entries;
        })
        .catch(() => undefined);
    });

    return () => {
      active = false;
      unsubscribe();
    };
  }, []);

  useEffect(() => {
    // A folder dropped anywhere but the sidebar must not navigate the window to
    // the file, which is what an unhandled file drop would otherwise do.
    const prevent = (event: DragEvent): void => event.preventDefault();

    window.addEventListener("dragover", prevent);
    window.addEventListener("drop", prevent);

    return () => {
      window.removeEventListener("dragover", prevent);
      window.removeEventListener("drop", prevent);
    };
  }, []);

  useEffect(() => {
    // A search that spans a focus change would resume somewhere unexpected.
    const clear = (): void => clearTypeAhead();

    window.addEventListener("blur", clear);

    return () => {
      window.removeEventListener("blur", clear);
    };
  }, [clearTypeAhead]);

  const permissionError =
    state.phase === "error" && state.error.code === "permission-denied" ? state.error : null;
  const showPermissionDialog = permissionError !== null && !permissionDismissed;

  const quickLookEntry = quickLookOpen && state.phase === "browsing" ? selectedEntry(state) : null;

  const closeQuickLook = useCallback((): void => {
    setQuickLookOpen(false);
    void window.api.files.hideQuickLook().catch(() => undefined);
  }, []);

  const moveSelection = useCallback(
    (delta: number, extend: boolean): void => {
      if (state.phase !== "browsing") {
        return;
      }

      const showParent = showsParentRow(state.listing.path, home);
      const visible = showParent
        ? [PARENT_ROW_PATH, ...state.listing.entries.map((entry) => entry.path)]
        : state.listing.entries.map((entry) => entry.path);

      if (visible.length === 0) {
        return;
      }

      const active = state.selection.activePath;
      const current = active === null ? 0 : Math.max(visible.indexOf(active), 0);
      const next = Math.min(Math.max(current + delta, 0), visible.length - 1);
      const path = visible[next];

      if (extend) {
        dispatch({ type: "extend", path, parentVisible: showParent });
      } else {
        dispatch({ type: "select", path });
      }
    },
    [state, home],
  );

  useEffect(() => {
    if (!quickLookOpen) {
      return;
    }

    if (quickLookEntry !== null) {
      void window.api.files.showQuickLook(quickLookEntry).catch(() => undefined);
      return;
    }

    // The active row went away, so the preview has nothing left to follow.
    void window.api.files.hideQuickLook().catch(() => undefined);
  }, [quickLookOpen, quickLookEntry]);

  useEffect(() => {
    return window.api.files.onQuickLookClosed(() => setQuickLookOpen(false));
  }, []);

  useEffect(() => {
    return window.api.files.onQuickLookNavigate((direction) => {
      clearTypeAhead();
      moveSelection(direction === "down" ? 1 : -1, false);
    });
  }, [moveSelection, clearTypeAhead]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      // A dialog owns the keyboard while it is up, even if a click moved
      // focus off its input.
      if (goToPathOpen || searchOpen || shortcutsOpen) {
        return;
      }

      if (showPermissionDialog) {
        if (event.key === "Escape") {
          event.preventDefault();
          setPermissionDismissed(true);
        }

        return;
      }

      if (isTextInput(event.target)) {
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
          event.preventDefault();
          goUp();
        }

        return;
      }

      if (state.phase !== "browsing") {
        return;
      }

      const selected = selectedEntry(state);
      const active = state.selection.activePath;

      switch (event.key) {
        case " ": {
          // Finder's Quick Look toggle; Space is never a type-ahead character.
          event.preventDefault();
          clearTypeAhead();

          if (quickLookOpen) {
            closeQuickLook();
          } else if (selected !== null) {
            setQuickLookOpen(true);
          }
          break;
        }

        case "ArrowUp":
        case "ArrowDown": {
          event.preventDefault();
          clearTypeAhead();
          moveSelection(event.key === "ArrowDown" ? 1 : -1, event.shiftKey);
          break;
        }

        case "ArrowRight":
          if (active === PARENT_ROW_PATH) {
            event.preventDefault();
            goUp();
          } else if (selected && opensAsFolder(selected)) {
            event.preventDefault();
            setRetained({ listing: state.listing, selection: state.selection });
            void load(selected.path, null);
          }
          break;

        case "ArrowLeft":
          event.preventDefault();
          goUp();
          break;

        case "Enter":
          event.preventDefault();
          clearTypeAhead();

          if (quickLookOpen) {
            closeQuickLook();
            break;
          }

          if (state.selection.paths.length !== 1) {
            break;
          }

          if (active === PARENT_ROW_PATH) {
            goUp();
          } else {
            cancelRef.current = false;
            dispatch({ type: "startRename" });
          }
          break;

        case "Escape":
          if (quickLookOpen) {
            event.preventDefault();
            closeQuickLook();
          } else if (typeAheadRef.current !== null) {
            event.preventDefault();
            clearTypeAhead();
          }
          break;

        case "Backspace": {
          const names = state.listing.entries.map((entry) => entry.name);
          const activeIndex = state.listing.entries.findIndex((entry) => entry.path === active);
          const outcome = typeAheadBackspace(typeAheadRef.current, names, activeIndex, Date.now());

          if (outcome === null) {
            break;
          }

          event.preventDefault();
          typeAheadRef.current = outcome.state;

          if (outcome.index !== null) {
            dispatch({ type: "select", path: state.listing.entries[outcome.index].path });
          }
          break;
        }

        default: {
          const character = typeAheadCharacter(event);

          if (character === null) {
            break;
          }

          event.preventDefault();

          const names = state.listing.entries.map((entry) => entry.name);
          const activeIndex = state.listing.entries.findIndex((entry) => entry.path === active);
          const outcome = typeAheadAppend(
            typeAheadRef.current,
            character,
            names,
            activeIndex,
            Date.now(),
          );

          typeAheadRef.current = outcome.state;

          if (outcome.index !== null) {
            dispatch({ type: "select", path: state.listing.entries[outcome.index].path });
          }
          break;
        }
      }
    }

    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [
    state,
    load,
    cancelRename,
    showPermissionDialog,
    goToPathOpen,
    searchOpen,
    shortcutsOpen,
    goUp,
    clearTypeAhead,
    quickLookOpen,
    closeQuickLook,
    moveSelection,
  ]);

  // Capture keeps ⌘J out of a focused xterm, which would otherwise type it into the shell.
  useEffect(() => {
    function onToggleTerminal(event: KeyboardEvent): void {
      if (
        !event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        event.shiftKey ||
        event.key.toLowerCase() !== "j"
      ) {
        return;
      }

      if (
        goToPathOpen ||
        searchOpen ||
        shortcutsOpen ||
        showPermissionDialog ||
        state.phase === "renaming"
      ) {
        return;
      }

      event.preventDefault();
      event.stopPropagation();
      toggleTerminal();
    }

    window.addEventListener("keydown", onToggleTerminal, true);

    return () => {
      window.removeEventListener("keydown", onToggleTerminal, true);
    };
  }, [goToPathOpen, searchOpen, shortcutsOpen, showPermissionDialog, state.phase, toggleTerminal]);

  // Opening the cheatsheet is capture-phase so it works from the terminal too.
  useEffect(() => {
    function onToggleShortcuts(event: KeyboardEvent): void {
      if (
        !event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        event.shiftKey ||
        (event.key !== "/" && event.code !== "Slash")
      ) {
        return;
      }

      event.preventDefault();
      event.stopPropagation();
      setShortcutsOpen((open) => !open);
    }

    window.addEventListener("keydown", onToggleShortcuts, true);

    return () => {
      window.removeEventListener("keydown", onToggleShortcuts, true);
    };
  }, []);

  const displayedListing =
    state.phase === "browsing" || state.phase === "renaming"
      ? state.listing
      : state.phase === "loading"
        ? (retained?.listing ?? null)
        : null;

  const displayedSelection =
    state.phase === "browsing" || state.phase === "renaming"
      ? state.selection
      : (retained?.selection ?? emptySelection);

  const changeSort = useCallback(
    (key: SortKey): void => {
      if (state.phase !== "browsing" && state.phase !== "renaming") {
        return;
      }

      const path = state.listing.path;
      const order = nextSortOrder(state.listing.sort, key);

      dispatch({ type: "sort", path, order });
      void window.api.files
        .setSortOrder(path, order)
        // A refresh that was already in flight can still carry the previous
        // order, so the listing is put back in the new one once it is stored.
        .then(() => dispatch({ type: "sort", path, order }))
        .catch((error) => {
          setNotice(messageOf(error));
        });
    },
    [state],
  );

  const changeColumns = useCallback(
    (key: ColumnKey): void => {
      const next = toggleColumn(columns, key);

      setColumns(next);
      void window.api.files.setColumns(next).catch((error) => {
        setNotice(messageOf(error));
      });
    },
    [columns],
  );

  const openEntry = useCallback(
    async (entry: FileEntry): Promise<void> => {
      if (state.phase !== "browsing") {
        return;
      }

      if (opensAsFolder(entry)) {
        setRetained({ listing: state.listing, selection: state.selection });
        await load(entry.path, null);
        return;
      }

      setNotice(null);
      const result = await window.api.files.openPath(entry.path);

      if (!result.ok) {
        setNotice(result.message);
      }
    },
    [state, load],
  );

  const runFileCommand = useCallback(
    async (id: FileCommandId, target: MenuTarget): Promise<void> => {
      if (state.phase !== "browsing") {
        return;
      }

      const { listing } = state;
      const directory = listing.path;
      const entries = target.kind === "selection" ? target.entries : [];

      if (target.kind === "selection" && entries.length === 0) {
        return;
      }

      const paths = entries.map((entry) => entry.path);

      setNotice(null);

      try {
        switch (id) {
          case "open": {
            for (const entry of entries) {
              if (opensAsFolder(entry)) {
                continue;
              }

              const result = await window.api.files.openPath(entry.path);

              if (!result.ok) {
                setNotice(result.message);
                return;
              }
            }

            const lastDirectory = entries.findLast(opensAsFolder);

            if (lastDirectory) {
              setRetained({ listing, selection: state.selection });
              await load(lastDirectory.path, null);
            }

            break;
          }

          case "open-terminal": {
            if (target.kind === "background") {
              await window.api.files.openTerminal(target.directory);
              break;
            }

            const last = entries.at(-1);

            if (!last) {
              break;
            }

            await window.api.files.openTerminal(
              isDirectory(last) ? last.path : parentPath(last.path),
            );
            break;
          }

          case "reveal": {
            await window.api.files.reveal(
              target.kind === "background" ? [target.directory] : paths,
            );
            break;
          }

          case "cut":
          case "copy": {
            await window.api.files.copyPaths(paths, id);
            setCutPaths(id === "cut" ? paths : []);
            break;
          }

          case "duplicate": {
            const created = await window.api.files.duplicate(paths);
            await load(directory, created.at(-1) ?? null);
            break;
          }

          case "rename": {
            cancelRef.current = false;
            dispatch({ type: "startRename" });
            break;
          }

          case "copy-path": {
            await window.api.files.copyText(paths.join("\n"));
            break;
          }

          case "trash": {
            const next = selectionAfterRemoval(listing.entries, paths);
            await window.api.files.trash(paths);
            setCutPaths((current) => current.filter((path) => !paths.includes(path)));
            await load(directory, next);

            if (next === null) {
              dispatch({ type: "clearSelection" });
            }

            break;
          }

          case "new-folder": {
            const path = await window.api.files.createFolder(directory);
            await load(directory, path);
            dispatch({ type: "startRename" });
            break;
          }

          case "paste":
          case "paste-move": {
            const created = await window.api.files.paste(directory, id === "paste-move");
            setCutPaths([]);

            if (created.length > 0) {
              await load(directory, created.at(-1) ?? null);
            }

            break;
          }
        }
      } catch (error) {
        setNotice(messageOf(error));
      }
    },
    [state, load],
  );

  const undoFileCommand = useCallback(async (): Promise<void> => {
    if (state.phase !== "browsing") {
      return;
    }

    const directory = state.listing.path;
    setNotice(null);

    try {
      const result = await window.api.files.undo();

      if (!result.undone) {
        if (result.reason === "failed") {
          setNotice(result.message);
        }

        return;
      }

      if (result.directories.includes(directory)) {
        const select =
          result.select !== null && parentPath(result.select) === directory ? result.select : null;

        await load(directory, select);
      }
    } catch (error) {
      setNotice(messageOf(error));
    }
  }, [state, load]);

  const performFileShortcut = useCallback(
    (command: FileShortcut | "trash"): void => {
      if (state.phase !== "browsing") {
        return;
      }

      if (command === "undo") {
        void undoFileCommand();
        return;
      }

      if (command === "paste" || command === "paste-move") {
        void runFileCommand(command, { kind: "background", directory: state.listing.path });
        return;
      }

      const entries = state.listing.entries.filter((entry) =>
        state.selection.paths.includes(entry.path),
      );

      if (entries.length > 0) {
        void runFileCommand(command, { kind: "selection", entries });
      }
    },
    [state, runFileCommand, undoFileCommand],
  );

  // The path input needs the native Edit shortcuts while a dialog is open, so
  // the file selection lets go of them for as long as one is up.
  const fileShortcutsActive =
    state.phase === "browsing" &&
    !showPermissionDialog &&
    !goToPathOpen &&
    !searchOpen &&
    !shortcutsOpen;

  useEffect(() => {
    void window.api.files
      .setFileShortcutScope(fileShortcutsActive && !terminalFocused)
      .catch(() => undefined);
  }, [fileShortcutsActive, terminalFocused]);

  useEffect(() => {
    return window.api.files.onFileShortcut((shortcut) => performFileShortcut(shortcut));
  }, [performFileShortcut]);

  useEffect(() => {
    function onShortcut(event: KeyboardEvent): void {
      if (goToPathOpen || searchOpen || shortcutsOpen || isTextInput(event.target)) {
        return;
      }

      if (
        event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        event.key === "Enter"
      ) {
        if (!showPermissionDialog && state.phase === "browsing" && !event.repeat) {
          event.preventDefault();
          clearTypeAhead();

          const entries = state.listing.entries.filter((entry) =>
            state.selection.paths.includes(entry.path),
          );

          if (entries.length > 0) {
            const row = activeRowRef.current?.getBoundingClientRect();

            void openCommandMenu(
              row
                ? { x: row.left + 24, y: row.bottom }
                : { x: window.innerWidth / 2, y: window.innerHeight / 2 },
              entryCommandGroups,
              (id) => void runFileCommand(id, { kind: "selection", entries }),
              (id) => isFileCommandDisabled(id, entries.length),
            );
          }
        }

        return;
      }

      if (
        event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        event.key.toLowerCase() === "f"
      ) {
        if (!showPermissionDialog && state.phase === "browsing") {
          event.preventDefault();
          clearTypeAhead();
          setSearchOpen(true);
        }

        return;
      }

      if (
        event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.shiftKey &&
        event.key.toLowerCase() === "s"
      ) {
        if (!showPermissionDialog) {
          event.preventDefault();
          setSidebarVisible((visible) => !visible);
        }

        return;
      }

      if (
        event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        event.shiftKey &&
        event.code === "Period"
      ) {
        if (!showPermissionDialog) {
          event.preventDefault();
          clearTypeAhead();
          toggleHiddenFiles();
        }

        return;
      }

      if (
        event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        event.shiftKey &&
        event.key.toLowerCase() === "g"
      ) {
        if (!showPermissionDialog) {
          event.preventDefault();
          clearTypeAhead();
          setGoToPathOpen(true);
        }

        return;
      }

      if (event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey) {
        if (event.key === "[") {
          event.preventDefault();
          goBack();
          return;
        }

        if (event.key === "]") {
          event.preventDefault();
          goForward();
          return;
        }
      }

      // ⌘C/⌘X/⌘V never reach the renderer on macOS: the Edit menu resolves
      // them in the main process, which forwards them to `onFileShortcut`.
      // Move to Trash has no menu item, so it is handled here.
      if (event.key !== "Backspace" || event.repeat) {
        return;
      }

      if (!event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) {
        return;
      }

      if (state.phase !== "browsing") {
        return;
      }

      event.preventDefault();
      performFileShortcut("trash");
    }

    window.addEventListener("keydown", onShortcut);

    return () => {
      window.removeEventListener("keydown", onShortcut);
    };
  }, [
    state,
    performFileShortcut,
    runFileCommand,
    goBack,
    goForward,
    showPermissionDialog,
    goToPathOpen,
    searchOpen,
    shortcutsOpen,
    clearTypeAhead,
    toggleHiddenFiles,
  ]);

  const renaming = state.phase === "renaming" ? { entry: state.entry, draft: state.draft } : null;

  const showParent = displayedListing !== null && showsParentRow(displayedListing.path, home);

  const barPath =
    state.phase === "browsing" || state.phase === "renaming" ? state.listing.path : state.path;

  const barName = barPath === "" ? "" : barPath === home ? "Home" : folderNameOf(barPath);

  // A relative path typed in the dialog starts at the folder that is open.
  const goToPathBase = barPath === "" ? (home ?? "/") : barPath;

  const barError = state.phase === "renaming" ? state.error : null;

  const canGoUp = state.phase === "error" && parentPath(state.path) !== state.path;
  return (
    <div className="flex h-full bg-background text-foreground">
      {sidebarVisible ? (
        <Sidebar
          favorites={favorites}
          locations={locations}
          activePath={barPath === "" ? null : barPath}
          disabled={state.phase === "renaming"}
          onOpen={openSidebarPath}
          onMove={moveFavorite}
          onAddFolders={addFavorites}
          onCommand={runFavoriteCommand}
          onRestoreDefaults={restoreDefaults}
        />
      ) : null}

      <div className="flex min-w-0 flex-1 flex-col">
        <CustomTitleBar
          canGoBack={canGoBack(history)}
          canGoForward={canGoForward(history)}
          folderName={barName}
          folderPath={barPath}
          trafficLightsOverTitleBar={!sidebarVisible}
          onBack={goBack}
          onForward={goForward}
        />

        <div className="flex min-h-0 flex-1 flex-col">
          <ResizablePanelGroup
            orientation="vertical"
            className="min-h-0 flex-1"
            data-dragging={terminalDragging ? "" : undefined}
            data-initializing={terminalReady ? undefined : ""}
          >
            <ResizablePanel id="files" minSize={200} className="min-h-0">
              <div className="flex h-full min-h-0 flex-col">
                {displayedListing ? (
                  <FileList
                    listing={displayedListing}
                    selection={displayedSelection}
                    activeRowRef={activeRowRef}
                    renaming={renaming}
                    cutPaths={cutPaths}
                    dimmed={state.phase === "loading"}
                    showParent={showParent}
                    columns={columns}
                    onSort={changeSort}
                    onToggleColumn={changeColumns}
                    onSelect={(path, { shiftKey, metaKey }) => {
                      clearTypeAhead();

                      if (metaKey) {
                        dispatch({ type: "toggle", path });
                      } else if (shiftKey) {
                        dispatch({ type: "extend", path, parentVisible: showParent });
                      } else {
                        dispatch({ type: "select", path });
                      }
                    }}
                    onOpenParent={goUp}
                    onOpenEntry={openEntry}
                    onMenuCommand={(id, target) => void runFileCommand(id, target)}
                    onDraft={(value) => dispatch({ type: "draft", value })}
                    onCommit={(value) => void commitRename(value)}
                    onCancel={cancelRename}
                  />
                ) : state.phase === "error" ? (
                  <ErrorView message={state.error.message} canGoUp={canGoUp} onGoUp={goUp} />
                ) : (
                  <LoadingView />
                )}
              </div>
            </ResizablePanel>

            <ResizableHandle
              withHandle
              className={`after:h-2 transition-opacity duration-150 ease-out-quart ${
                terminalOpen ? "" : "opacity-0 hover:opacity-100"
              }`}
              onPointerDown={() => setTerminalDragging(true)}
              onPointerUp={() => setTerminalDragging(false)}
              onPointerCancel={() => setTerminalDragging(false)}
            />

            <ResizablePanel
              id="terminal"
              panelRef={terminalPanel}
              collapsible
              collapsedSize={0}
              defaultSize={280}
              minSize={140}
              maxSize="70%"
              className="min-h-0"
              style={{ overflow: "hidden" }}
              onResize={(size) => {
                const phase = terminalInit.current;

                if (phase === "measuring") {
                  if (size.inPixels > 1) {
                    // The default size is measured, so closing now leaves it as
                    // the size ⌘J restores later.
                    terminalInit.current = "collapsing";
                    terminalPanel.current?.collapse();
                  } else {
                    markTerminalReady();
                  }

                  return;
                }

                if (phase === "collapsing") {
                  // Ignore the sizes reported while the initial collapse runs.
                  if (size.inPixels <= 1) {
                    markTerminalReady();
                  }

                  return;
                }

                setTerminalVisible(size.inPixels > 1);
              }}
            >
              <TerminalPanel
                open={terminalOpen}
                folder={barPath === "" ? (home ?? "/") : barPath}
                onClose={closeTerminal}
                onFocusedChange={setTerminalFocused}
              />
            </ResizablePanel>
          </ResizablePanelGroup>
        </div>

        <footer className="flex h-9 shrink-0 items-center gap-4 border-t border-border bg-background px-4 font-mono text-[11px] text-muted-foreground">
          {barError ? (
            <span className="min-w-0 flex-1 truncate text-destructive">{barError}</span>
          ) : notice ? (
            <span className="min-w-0 flex-1 truncate text-destructive">{notice}</span>
          ) : (
            <span dir="rtl" title={barPath} className="min-w-0 flex-1 truncate text-left">
              <span dir="ltr">{displayPath(barPath, home)}</span>
            </span>
          )}
          <span className="hidden shrink-0 items-center gap-1.5 sm:flex">
            <Keycap>⌘/</Keycap>
            <span>Shortcuts</span>
          </span>
          {state.phase === "loading" ? <span className="shrink-0">Loading…</span> : null}
        </footer>
      </div>

      {quickLookEntry ? (
        <button
          type="button"
          tabIndex={-1}
          aria-label="Return to Quick Look"
          className="fixed inset-0 z-40 cursor-default"
          onMouseDown={(event) => {
            event.preventDefault();
            window.api.files.focusQuickLook();
          }}
        />
      ) : null}

      {showPermissionDialog && permissionError ? (
        <PermissionDialog
          folderName={folderNameOf(permissionError.path)}
          onOpenSettings={() => void window.api.files.openPermissionSettings()}
          onRetry={() => void load(permissionError.path, null)}
          onDismiss={() => setPermissionDismissed(true)}
        />
      ) : null}

      {searchOpen ? (
        <SearchPalette
          root={barPath === "" ? (home ?? "/") : barPath}
          home={home}
          onClose={closeSearch}
          onChoose={chooseSearchHit}
        />
      ) : null}

      {goToPathOpen ? (
        <GoToPathDialog
          baseDirectory={goToPathBase}
          home={home}
          onClose={closeGoToPath}
          onGo={goToTarget}
        />
      ) : null}

      {shortcutsOpen ? <ShortcutsDialog onClose={closeShortcuts} /> : null}
    </div>
  );
}

export default App;
