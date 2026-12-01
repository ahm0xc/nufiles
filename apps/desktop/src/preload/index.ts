import { contextBridge, ipcRenderer, webUtils } from "electron";
import { electronAPI } from "@electron-toolkit/preload";
import { filesChannel } from "../shared/files";
import type {
  FileEntry,
  FileShortcut,
  FilesApi,
  ListResult,
  QuickLookDirection,
} from "../shared/files";
import type { SearchBatch } from "../shared/search";
import { terminalChannel } from "../shared/terminal";
import type { TerminalApi, TerminalData, TerminalExit } from "../shared/terminal";

const files: FilesApi = {
  home: () => ipcRenderer.invoke(filesChannel.home),
  list: (path, showHidden) => ipcRenderer.invoke(filesChannel.list, path, showHidden),
  setSortOrder: (path, order) => ipcRenderer.invoke(filesChannel.setSortOrder, path, order),
  columns: () => ipcRenderer.invoke(filesChannel.columns),
  setColumns: (columns) => ipcRenderer.invoke(filesChannel.setColumns, columns),
  rename: (path, newName) => ipcRenderer.invoke(filesChannel.rename, path, newName),
  completePath: (text, base) => ipcRenderer.invoke(filesChannel.completePath, text, base),
  resolvePath: (text, base) => ipcRenderer.invoke(filesChannel.resolvePath, text, base),
  openPath: (path) => ipcRenderer.invoke(filesChannel.openPath, path),
  openPermissionSettings: () => ipcRenderer.invoke(filesChannel.openPermissions),
  thumbnail: (request) => ipcRenderer.invoke(filesChannel.thumbnail, request),
  readText: (path) => ipcRenderer.invoke(filesChannel.readText, path),
  showQuickLook: (entry) => ipcRenderer.invoke(filesChannel.quickLookShow, entry),
  hideQuickLook: () => ipcRenderer.invoke(filesChannel.quickLookHide),
  closeQuickLook: () => ipcRenderer.send(filesChannel.quickLookClose),
  focusQuickLook: () => ipcRenderer.send(filesChannel.quickLookFocus),
  setQuickLookContentSize: (size) => ipcRenderer.send(filesChannel.quickLookContentSize, size),
  navigateQuickLook: (direction) => ipcRenderer.send(filesChannel.quickLookNavigate, direction),
  onQuickLookEntry: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, entry: FileEntry): void => listener(entry);

    ipcRenderer.on(filesChannel.quickLookEntry, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.quickLookEntry, handler);
    };
  },
  currentQuickLook: () => ipcRenderer.invoke(filesChannel.quickLookCurrent),
  onQuickLookClosed: (listener) => {
    const handler = (): void => listener();

    ipcRenderer.on(filesChannel.quickLookClosed, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.quickLookClosed, handler);
    };
  },
  onQuickLookNavigate: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, direction: QuickLookDirection): void =>
      listener(direction);

    ipcRenderer.on(filesChannel.quickLookNavigate, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.quickLookNavigate, handler);
    };
  },
  favorites: () => ipcRenderer.invoke(filesChannel.favorites),
  addFavorites: (paths, index) => ipcRenderer.invoke(filesChannel.addFavorites, paths, index),
  moveFavorite: (path, toIndex) => ipcRenderer.invoke(filesChannel.moveFavorite, path, toIndex),
  removeFavorite: (path) => ipcRenderer.invoke(filesChannel.removeFavorite, path),
  restoreDefaults: () => ipcRenderer.invoke(filesChannel.restoreDefaults),
  locations: () => ipcRenderer.invoke(filesChannel.locations),
  onLocationsChanged: (listener) => {
    const handler = (): void => listener();

    ipcRenderer.on(filesChannel.locationsChanged, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.locationsChanged, handler);
    };
  },
  pathForFile: (file) => {
    const path = webUtils.getPathForFile(file as Parameters<typeof webUtils.getPathForFile>[0]);

    return path === "" ? null : path;
  },
  reveal: (paths) => ipcRenderer.invoke(filesChannel.reveal, paths),
  openTerminal: (path) => ipcRenderer.invoke(filesChannel.openTerminal, path),
  copyPaths: (paths, mode) => ipcRenderer.invoke(filesChannel.copyPaths, paths, mode),
  paste: (directory, move) => ipcRenderer.invoke(filesChannel.paste, directory, move),
  duplicate: (paths) => ipcRenderer.invoke(filesChannel.duplicate, paths),
  trash: (paths) => ipcRenderer.invoke(filesChannel.trash, paths),
  undo: () => ipcRenderer.invoke(filesChannel.undo),
  createFolder: (directory) => ipcRenderer.invoke(filesChannel.createFolder, directory),
  copyText: (text) => ipcRenderer.invoke(filesChannel.copyText, text),
  // `send` rather than `invoke`: the native drag has to start while the
  // renderer's drag gesture is still live.
  startDrag: (payload) => ipcRenderer.send(filesChannel.startDrag, payload),
  watch: (path, showHidden) => ipcRenderer.invoke(filesChannel.watch, path, showHidden),
  onChanged: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, result: ListResult): void =>
      listener(result);

    ipcRenderer.on(filesChannel.changed, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.changed, handler);
    };
  },
  setFileShortcutScope: (active) => ipcRenderer.invoke(filesChannel.fileShortcutScope, active),
  showContextMenu: (request) => ipcRenderer.invoke(filesChannel.contextMenu, request),
  onFileShortcut: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, shortcut: FileShortcut): void =>
      listener(shortcut);

    ipcRenderer.on(filesChannel.fileShortcut, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.fileShortcut, handler);
    };
  },
  search: (root, query) => ipcRenderer.send(filesChannel.search, root, query),
  cancelSearch: () => ipcRenderer.send(filesChannel.cancelSearch),
  onSearchResults: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, batch: SearchBatch): void =>
      listener(batch);

    ipcRenderer.on(filesChannel.searchResults, handler);

    return () => {
      ipcRenderer.removeListener(filesChannel.searchResults, handler);
    };
  },
};

// Custom APIs for renderer
const terminal: TerminalApi = {
  start: (request) => ipcRenderer.invoke(terminalChannel.start, request),
  write: (id, data) => ipcRenderer.send(terminalChannel.write, id, data),
  resize: (id, cols, rows) => ipcRenderer.send(terminalChannel.resize, id, cols, rows),
  stop: () => ipcRenderer.send(terminalChannel.stop),
  onData: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, data: TerminalData): void => listener(data);

    ipcRenderer.on(terminalChannel.data, handler);

    return () => {
      ipcRenderer.removeListener(terminalChannel.data, handler);
    };
  },
  onExit: (listener) => {
    const handler = (_event: Electron.IpcRendererEvent, exit: TerminalExit): void => listener(exit);

    ipcRenderer.on(terminalChannel.exit, handler);

    return () => {
      ipcRenderer.removeListener(terminalChannel.exit, handler);
    };
  },
};

const api = { files, terminal };

// Use `contextBridge` APIs to expose Electron APIs to
// renderer only if context isolation is enabled, otherwise
// just add to the DOM global.
if (process.contextIsolated) {
  try {
    contextBridge.exposeInMainWorld("electron", electronAPI);
    contextBridge.exposeInMainWorld("api", api);
  } catch (error) {
    console.error(error);
  }
} else {
  // @ts-ignore (define in dts)
  window.electron = electronAPI;
  // @ts-ignore (define in dts)
  window.api = api;
}
