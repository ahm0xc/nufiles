import type { Columns } from "./columns";
import type { AddFavoritesResult, Favorite } from "./favorites";
import type { LocationEntry } from "./locations";
import type { SortOrder } from "./sorting";
import type { SearchBatch } from "./search";
import type { TextPreview } from "./preview";
import type { ThumbnailRequest, ThumbnailResult } from "./thumbnails";

export type EntryKind = "directory" | "file";

export function isAppBundleName(name: string): boolean {
  return name.toLowerCase().endsWith(".app");
}

/** Dot-prefixed names are hidden files and folders. */
export function isHiddenName(name: string): boolean {
  return name.startsWith(".");
}

export interface FileEntry {
  name: string;
  path: string;
  kind: EntryKind;
  sizeBytes: number | null;
  modifiedAtMs: number;
  createdAtMs: number;
}

/** A directory whose name marks it as an application bundle rather than a folder. */
export function isAppBundle(entry: FileEntry): boolean {
  return entry.kind === "directory" && isAppBundleName(entry.name);
}

export interface DirectoryListing {
  path: string;
  /** The order `entries` are already in, so the list renders without sorting first. */
  sort: SortOrder;
  entries: FileEntry[];
}

const kindLabels: Record<string, string> = {
  png: "PNG image",
  jpg: "JPEG image",
  jpeg: "JPEG image",
  gif: "GIF image",
  webp: "WebP image",
  heic: "HEIC image",
  svg: "SVG image",
  pdf: "PDF document",
  md: "Markdown",
  ts: "TypeScript",
  tsx: "TypeScript",
  js: "JavaScript",
  jsx: "JavaScript",
  json: "Text file",
  css: "Text file",
  html: "Text file",
  txt: "Text file",
  zip: "ZIP archive",
  tar: "Tar archive",
  gz: "Gzip archive",
  mp4: "Movie",
  mov: "Movie",
  mp3: "Audio",
  wav: "Audio",
  sh: "Shell script",
  yml: "YAML",
  yaml: "YAML",
  toml: "TOML",
};

/** The label the Kind column shows, and what sorting by kind compares. */
export function kindLabel(entry: FileEntry): string {
  if (entry.kind === "directory") {
    return isAppBundleName(entry.name) ? "Application" : "Folder";
  }

  const dot = entry.name.lastIndexOf(".");

  if (dot <= 0) {
    return "File";
  }

  const extension = entry.name.slice(dot + 1).toLowerCase();

  // `Object.hasOwn` keeps a file called `notes.constructor` from picking up a
  // property every object inherits instead of a label.
  return Object.hasOwn(kindLabels, extension)
    ? (kindLabels[extension] as string)
    : `${extension.toUpperCase()} file`;
}

export type ListFailureCode = "permission-denied" | "not-found" | "unknown";

export interface ListFailure {
  code: ListFailureCode;
  path: string;
  message: string;
}

export type ListResult =
  | { ok: true; listing: DirectoryListing }
  | { ok: false; error: ListFailure };

export type OpenResult = { ok: true } | { ok: false; message: string };

/** A folder offered while a path is being typed in the Go to Folder dialog. */
export interface PathCompletion {
  name: string;
  path: string;
}

export interface PathCompletionResult {
  /** The folder the entries were read from, or null when it can't be read. */
  directory: string | null;
  entries: PathCompletion[];
}

/** Where a typed path points: a folder to browse, or a file to select in its folder. */
export interface PathTarget {
  path: string;
  kind: EntryKind;
}

export type ResolvePathResult = { ok: true; target: PathTarget } | { ok: false; message: string };

export type ClipboardMode = "copy" | "cut";

export type UndoResult =
  | { undone: true; directories: string[]; select: string | null }
  | { undone: false; reason: "empty" }
  | { undone: false; reason: "failed"; message: string };

export type FileShortcut = "copy" | "cut" | "paste" | "paste-move" | "undo";

/** Arrow-key moves sent from the Quick Look window back to the file list. */
export type QuickLookDirection = "up" | "down";

/**
 * The natural size of the content Quick Look is showing. With `fit`, the window
 * grows to the largest size that keeps the ratio (PDF pages); otherwise the
 * content's own size is used, never scaled above 1:1.
 */
export interface QuickLookContentSize {
  width: number;
  height: number;
  fit: boolean;
  /** Header plus footer height, so the window can leave exactly that much room. */
  chrome: number;
}

export interface DragPayload {
  /** Absolute paths of the entries being dragged. */
  paths: string[];
  /** PNG data URL shown under the cursor, or null for the app icon. */
  icon: string | null;
}

export interface ContextMenuCommand {
  id: string;
  label: string;
  /** Greyed-out commands stay visible but cannot be picked. */
  enabled: boolean;
  /** Electron accelerator string shown beside the label, such as "Cmd+X". */
  accelerator?: string;
  /** A checkbox shows a tick instead of running straight away. */
  type?: "checkbox";
  /** Whether a checkbox command is ticked; ignored by plain commands. */
  checked?: boolean;
}

/** One separator-delimited block of commands. */
export type ContextMenuGroup = ContextMenuCommand[];

export interface ContextMenuRequest {
  groups: ContextMenuGroup[];
  /** Where the menu opens, in CSS pixels inside the window. */
  x: number;
  y: number;
}

export interface FilesApi {
  home(): Promise<string>;
  list(path: string, showHidden?: boolean): Promise<ListResult>;
  /**
   * Remembers `order` for this folder alone, so the next visit opens the same
   * way. Sending the default order forgets the folder instead.
   */
  setSortOrder(path: string, order: SortOrder): Promise<void>;
  /** The columns every folder shows, as last set by the user. */
  columns(): Promise<Columns>;
  setColumns(columns: Columns): Promise<void>;
  rename(path: string, newName: string): Promise<void>;
  /**
   * Folders that complete `text`, resolved against `base`. A trailing slash
   * lists that folder itself, so typing `/Users/` suggests its subfolders.
   */
  completePath(text: string, base: string): Promise<PathCompletionResult>;
  /** Resolves `text` against `base`, expanding `~`, so the dialog can open it. */
  resolvePath(text: string, base: string): Promise<ResolvePathResult>;
  openPath(path: string): Promise<OpenResult>;
  openPermissionSettings(): Promise<void>;
  thumbnail(request: ThumbnailRequest): Promise<ThumbnailResult>;
  /**
   * The start of a text file for Quick Look, or why it has none. Never returns
   * more than a couple of megabytes so a huge file cannot stall the window.
   */
  readText(path: string): Promise<TextPreview>;
  /**
   * Shows `entry` in a Quick Look window of its own. The window is sized from
   * the screen rather than this window, so a small file list gets a big preview.
   */
  showQuickLook(entry: FileEntry): Promise<void>;
  /** Closes the Quick Look window opened from this window. */
  hideQuickLook(): Promise<void>;
  /** Called from the preview window to dismiss itself. */
  closeQuickLook(): void;
  /** Brings the open preview window back to the front and gives it focus. */
  focusQuickLook(): void;
  /**
   * Tells the main process how big the content is so the preview window can
   * resize to it, keeping the aspect ratio within the screen's limits.
   */
  setQuickLookContentSize(size: QuickLookContentSize): void;
  /** Forwards an arrow key pressed in the preview window to the file list. */
  navigateQuickLook(direction: QuickLookDirection): void;
  /** Subscribe to the entry the preview window should show. */
  onQuickLookEntry(listener: (entry: FileEntry) => void): () => void;
  /** The entry the preview window should show right now, for its first paint. */
  currentQuickLook(): Promise<FileEntry | null>;
  /** Subscribe to the preview window being closed by the user. */
  onQuickLookClosed(listener: () => void): () => void;
  /** Subscribe to arrow-key moves forwarded by the preview window. */
  onQuickLookNavigate(listener: (direction: QuickLookDirection) => void): () => void;
  favorites(): Promise<Favorite[]>;
  /** Adds dropped folders to the sidebar at `index`, skipping files and duplicates. */
  addFavorites(paths: string[], index: number): Promise<AddFavoritesResult>;
  /** Reorders the sidebar, moving `path` in front of index `toIndex`. */
  moveFavorite(path: string, toIndex: number): Promise<Favorite[]>;
  /** Removes a sidebar item; `path` is enough since paths are unique. */
  removeFavorite(path: string): Promise<Favorite[]>;
  /** Puts back any system folder that was removed, keeping the rest as it is. */
  restoreDefaults(): Promise<Favorite[]>;
  /** iCloud Drive plus the mounted external volumes, in the order the sidebar shows them. */
  locations(): Promise<LocationEntry[]>;
  /** Subscribe to mounts or unmounts. Returns an unsubscribe function. */
  onLocationsChanged(listener: () => void): () => void;
  /**
   * Absolute path of a dropped `File`, or null when it is not backed by a path
   * on disk (`webUtils.getPathForFile`).
   */
  pathForFile(file: unknown): string | null;
  reveal(paths: string[]): Promise<void>;
  openTerminal(path: string): Promise<void>;
  copyPaths(paths: string[], mode: ClipboardMode): Promise<void>;
  /**
   * Pastes the clipboard into `directory`. With `move`, copied items are moved
   * instead (`⌘⌥V`), matching Finder's "Move Item Here".
   */
  paste(directory: string, move?: boolean): Promise<string[]>;
  duplicate(paths: string[]): Promise<string[]>;
  trash(paths: string[]): Promise<void>;
  /** Reverses the most recent file action, such as a rename, paste or Move to Trash. */
  undo(): Promise<UndoResult>;
  createFolder(directory: string): Promise<string>;
  copyText(text: string): Promise<void>;
  /**
   * Hand `paths` to the OS as a native drag, so apps like a chat client, Mail or
   * Finder receive the real files rather than text or a URL.
   */
  startDrag(payload: DragPayload): void;
  /** Watch `path` for external changes (Finder, terminal, other apps). Pass null to stop. */
  watch(path: string | null, showHidden?: boolean): Promise<void>;
  /** Subscribe to fresh listings pushed by the watcher. Returns an unsubscribe function. */
  onChanged(listener: (result: ListResult) => void): () => void;
  /**
   * Claim ⌘C/⌘X/⌘V for the file selection. While active the main process stops
   * those keys from reaching the menu (which would copy or paste text) and
   * forwards them to `onFileShortcut` instead.
   */
  setFileShortcutScope(active: boolean): Promise<void>;
  /** Subscribe to file shortcuts forwarded by the main process. */
  onFileShortcut(listener: (shortcut: FileShortcut) => void): () => void;
  /**
   * Opens `request.groups` as a native menu at the pointer. Resolves with the
   * chosen command id, or null when the menu is dismissed without a choice.
   */
  showContextMenu(request: ContextMenuRequest): Promise<string | null>;
  /**
   * Walks `root` for names that match `query`. A search already running for
   * this window is stopped first; results arrive through `onSearchResults`.
   */
  search(root: string, query: string): void;
  /** Stops the search running for this window, if there is one. */
  cancelSearch(): void;
  /** Subscribe to batches from the search running in this window. */
  onSearchResults(listener: (batch: SearchBatch) => void): () => void;
}

export const permissionsSettingsUrl =
  "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";

export const filesChannel = {
  home: "files:home",
  list: "files:list",
  setSortOrder: "files:setSortOrder",
  columns: "files:columns",
  setColumns: "files:setColumns",
  rename: "files:rename",
  completePath: "files:completePath",
  resolvePath: "files:resolvePath",
  openPath: "files:openPath",
  openPermissions: "files:openPermissions",
  thumbnail: "files:thumbnail",
  readText: "files:readText",
  quickLookShow: "quicklook:show",
  quickLookHide: "quicklook:hide",
  quickLookEntry: "quicklook:entry",
  quickLookCurrent: "quicklook:current",
  quickLookClose: "quicklook:close",
  quickLookFocus: "quicklook:focus",
  quickLookContentSize: "quicklook:contentSize",
  quickLookClosed: "quicklook:closed",
  quickLookNavigate: "quicklook:navigate",
  favorites: "files:favorites",
  addFavorites: "files:addFavorites",
  moveFavorite: "files:moveFavorite",
  removeFavorite: "files:removeFavorite",
  restoreDefaults: "files:restoreDefaults",
  locations: "files:locations",
  locationsChanged: "files:locationsChanged",
  reveal: "files:reveal",
  openTerminal: "files:openTerminal",
  copyPaths: "files:copyPaths",
  paste: "files:paste",
  duplicate: "files:duplicate",
  trash: "files:trash",
  undo: "files:undo",
  createFolder: "files:createFolder",
  copyText: "files:copyText",
  startDrag: "files:startDrag",
  watch: "files:watch",
  changed: "files:changed",
  fileShortcutScope: "files:fileShortcutScope",
  fileShortcut: "files:fileShortcut",
  contextMenu: "files:contextMenu",
  search: "files:search",
  cancelSearch: "files:cancelSearch",
  searchResults: "files:searchResults",
} as const;
