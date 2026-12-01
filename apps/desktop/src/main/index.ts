import {
  app,
  shell,
  BrowserWindow,
  clipboard,
  ipcMain,
  nativeImage,
  nativeTheme,
  protocol,
} from "electron";
import { execFile } from "node:child_process";
import { join } from "node:path";
import { promisify } from "node:util";
import { electronApp, optimizer, is } from "@electron-toolkit/utils";
import { filesChannel, permissionsSettingsUrl } from "../shared/files";
import type {
  ClipboardMode,
  ContextMenuRequest,
  DragPayload,
  FileEntry,
  OpenResult,
  QuickLookContentSize,
  QuickLookDirection,
} from "../shared/files";
import type { Columns } from "../shared/columns";
import type { SortOrder } from "../shared/sorting";
import { searchDefaults } from "../shared/search";
import { terminalChannel } from "../shared/terminal";
import type { TerminalStartRequest, TerminalStartResult } from "../shared/terminal";
import type { ThumbnailRequest } from "../shared/thumbnails";
import {
  createFolder,
  duplicateEntries,
  homeDirectory,
  pasteInto,
  renameEntry,
  setClipboard,
  trashEntries,
} from "./files";
import {
  addFavorites,
  moveFavorite,
  readFavorites,
  removeFavorite,
  restoreDefaults,
} from "./favorites";
import { showContextMenu } from "./contextMenu";
import { readColumns, setColumns } from "./columns";
import { readLocations, watchLocations } from "./locations";
import { completePath, resolvePathTarget } from "./pathCompletion";
import { createThumbnailer } from "./thumbnails";
import { previewScheme, readTextPreview } from "./preview";
import { previewFileResponse } from "./previewProtocol";
import {
  currentQuickLookEntry,
  focusQuickLook,
  forwardQuickLookNavigation,
  hideQuickLook,
  resizeQuickLookContent,
  showQuickLook,
} from "./quickLookWindow";
import { interceptFileShortcut, setFileShortcutScope } from "./shortcuts";
import { setSortOrder } from "./sorting";
import { createSearchSession } from "./search";
import type { SearchSession } from "./search";
import { readListing, unwatchDirectory, watchDirectory } from "./watcher";
import {
  resizeTerminal,
  startTerminal,
  stopAllTerminals,
  stopTerminal,
  writeTerminal,
} from "./terminal";
import { undoLast } from "./undo";
import icon from "../../resources/icon.png?asset";

const execFileAsync = promisify(execFile);

// Quick Look reads local files through this scheme, including video ranges, so
// it has to be registered before the app is ready.
protocol.registerSchemesAsPrivileged([
  {
    scheme: previewScheme,
    privileges: {
      standard: true,
      secure: true,
      supportFetchAPI: true,
      corsEnabled: true,
      stream: true,
    },
  },
]);

function windowBackgroundColor(): string {
  return nativeTheme.shouldUseDarkColors ? "#0e1116" : "#ffffff";
}

const dragIconEdge = 64;

let dragIcon: Electron.NativeImage | null = null;

/** A small icon under the cursor; falls back to the app icon for non-image entries. */
function dragImageOf(dataUrl: string | null): Electron.NativeImage {
  if (dataUrl !== null && dataUrl.startsWith("data:image/png")) {
    const image = nativeImage.createFromDataURL(dataUrl);

    if (!image.isEmpty()) {
      return image.resize({ width: dragIconEdge, height: dragIconEdge, quality: "good" });
    }
  }

  dragIcon ??= nativeImage
    .createFromPath(icon)
    .resize({ width: dragIconEdge, height: dragIconEdge, quality: "good" });

  return dragIcon;
}

const searches = new WeakMap<Electron.WebContents, SearchSession>();

/** The one search session a window owns, made the first time it searches. */
function searchSession(contents: Electron.WebContents): SearchSession {
  const existing = searches.get(contents);

  if (existing !== undefined) {
    return existing;
  }

  const session = createSearchSession((batch) => {
    if (!contents.isDestroyed()) {
      contents.send(filesChannel.searchResults, batch);
    }
  });

  searches.set(contents, session);

  return session;
}

/** A request is trusted only once every field is the type the pty needs. */
function terminalStartRequest(value: unknown): TerminalStartRequest | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }

  const { cwd, cols, rows } = value as Record<string, unknown>;

  if (typeof cwd !== "string" || typeof cols !== "number" || typeof rows !== "number") {
    return null;
  }

  return { cwd, cols, rows };
}

function createWindow(): void {
  // Create the browser window.
  const mainWindow = new BrowserWindow({
    width: 1080,
    height: 670,
    show: false,
    backgroundColor: windowBackgroundColor(),
    autoHideMenuBar: true,
    ...(process.platform === "darwin"
      ? { titleBarStyle: "hidden" as const, trafficLightPosition: { x: 16, y: 14 } }
      : {}),
    ...(process.platform === "linux" ? { icon } : {}),
    webPreferences: {
      preload: join(__dirname, "../preload/index.js"),
      sandbox: false,
      // Chromium's PDF viewer is a plugin, and Quick Look shows PDFs inline.
      plugins: true,
    },
  });

  const syncBackground = () => {
    if (!mainWindow.isDestroyed()) {
      mainWindow.setBackgroundColor(windowBackgroundColor());
    }
  };

  nativeTheme.on("updated", syncBackground);
  mainWindow.on("closed", () => nativeTheme.off("updated", syncBackground));
  // The preview is its own window, so it has to go when the list it follows goes.
  mainWindow.on("closed", () => hideQuickLook());

  const contents = mainWindow.webContents;

  // A walk outlives the window that started it unless it is stopped here.
  mainWindow.on("closed", () => searches.get(contents)?.cancel());
  // The shell belongs to the window, so it goes when the window goes.
  mainWindow.on("closed", () => stopTerminal(contents));

  mainWindow.on("ready-to-show", () => {
    mainWindow.show();
  });

  mainWindow.webContents.setWindowOpenHandler((details) => {
    shell.openExternal(details.url);
    return { action: "deny" };
  });

  // The Edit menu owns ⌘C/⌘X/⌘V on macOS, so they have to be claimed here
  // before the menu resolves them and the keystroke is lost to the renderer.
  mainWindow.webContents.on("before-input-event", (event, input) => {
    interceptFileShortcut(mainWindow.webContents, input, () => event.preventDefault());
  });

  // HMR for renderer base on electron-vite cli.
  // Load the remote URL for development or the local html file for production.
  if (is.dev && process.env["ELECTRON_RENDERER_URL"]) {
    mainWindow.loadURL(process.env["ELECTRON_RENDERER_URL"]);
  } else {
    mainWindow.loadFile(join(__dirname, "../renderer/index.html"));
  }
}

// This method will be called when Electron has finished
// initialization and is ready to create browser windows.
// Some APIs can only be used after this event occurs.
app.whenReady().then(() => {
  nativeTheme.themeSource = "system";

  // A packaged build gets its icon from the bundle, but the dev binary would
  // otherwise show Electron's logo in the Dock.
  if (is.dev && process.platform === "darwin") {
    app.dock?.setIcon(icon);
  }

  // Range requests are answered by hand: `net.fetch` on a `file:` URL returns
  // the whole file as a 200, which leaves video and audio unable to seek.
  protocol.handle(previewScheme, (request) => previewFileResponse(request));

  // Set app user model id for windows
  electronApp.setAppUserModelId("me.ahm0xc.nufiles");

  // Default open or close DevTools by F12 in development
  // and ignore CommandOrControl + R in production.
  // see https://github.com/alex8088/electron-toolkit/tree/master/packages/utils
  app.on("browser-window-created", (_, window) => {
    optimizer.watchWindowShortcuts(window);
  });

  const thumbnailer = createThumbnailer(join(app.getPath("userData"), "thumbnails"));

  ipcMain.handle(filesChannel.home, () =>
    is.dev && process.env["NUFILES_START_PATH"]
      ? process.env["NUFILES_START_PATH"]
      : homeDirectory(),
  );
  ipcMain.handle(filesChannel.list, (event, path: string, showHidden?: boolean) =>
    readListing(event.sender.id, path, showHidden === true),
  );
  ipcMain.handle(filesChannel.setSortOrder, (_event, path: string, order: SortOrder) =>
    setSortOrder(path, order),
  );
  ipcMain.handle(filesChannel.columns, () => readColumns());
  ipcMain.handle(filesChannel.setColumns, (_event, columns: Columns) => setColumns(columns));
  ipcMain.handle(filesChannel.rename, (_event, path: string, newName: string) =>
    renameEntry(path, newName),
  );
  ipcMain.handle(filesChannel.completePath, (_event, text: string, base: string) =>
    completePath(text, base),
  );
  ipcMain.handle(filesChannel.resolvePath, (_event, text: string, base: string) =>
    resolvePathTarget(text, base),
  );
  ipcMain.handle(filesChannel.thumbnail, (_event, request: ThumbnailRequest) =>
    thumbnailer.thumbnail(request),
  );
  ipcMain.handle(filesChannel.readText, (_event, path: string) => readTextPreview(path));
  ipcMain.handle(filesChannel.quickLookShow, (event, entry: FileEntry) =>
    showQuickLook(event.sender, entry),
  );
  ipcMain.handle(filesChannel.quickLookHide, () => hideQuickLook());
  ipcMain.handle(filesChannel.quickLookCurrent, () => currentQuickLookEntry());
  ipcMain.on(filesChannel.quickLookClose, () => hideQuickLook());
  ipcMain.on(filesChannel.quickLookFocus, () => focusQuickLook());
  ipcMain.on(filesChannel.quickLookContentSize, (_event, size: QuickLookContentSize) =>
    resizeQuickLookContent(size),
  );
  ipcMain.on(filesChannel.quickLookNavigate, (_event, direction: QuickLookDirection) =>
    forwardQuickLookNavigation(direction),
  );
  ipcMain.handle(filesChannel.favorites, () => readFavorites());
  ipcMain.handle(filesChannel.addFavorites, (_event, paths: string[], index: number) =>
    addFavorites(paths, index),
  );
  ipcMain.handle(filesChannel.moveFavorite, (_event, path: string, toIndex: number) =>
    moveFavorite(path, toIndex),
  );
  ipcMain.handle(filesChannel.removeFavorite, (_event, path: string) => removeFavorite(path));
  ipcMain.handle(filesChannel.restoreDefaults, () => restoreDefaults());
  ipcMain.handle(filesChannel.locations, () => readLocations());
  ipcMain.handle(filesChannel.openPath, async (_event, path: string): Promise<OpenResult> => {
    const message = await shell.openPath(path);

    return message === "" ? { ok: true } : { ok: false, message: message || "Could not open file" };
  });
  ipcMain.handle(filesChannel.openPermissions, () => shell.openExternal(permissionsSettingsUrl));
  ipcMain.handle(filesChannel.reveal, (_event, paths: string[]) => {
    for (const path of paths) {
      shell.showItemInFolder(path);
    }
  });
  ipcMain.handle(filesChannel.openTerminal, async (_event, path: string) => {
    if (process.platform !== "darwin") {
      throw new Error("Opening a terminal is only supported on macOS");
    }

    await execFileAsync("open", ["-a", "Terminal", path]);
  });
  ipcMain.handle(filesChannel.copyPaths, (_event, paths: string[], mode: ClipboardMode) =>
    setClipboard(paths, mode),
  );
  ipcMain.handle(filesChannel.paste, (_event, directory: string, move?: boolean) =>
    pasteInto(directory, move === true),
  );
  ipcMain.handle(filesChannel.duplicate, (_event, paths: string[]) => duplicateEntries(paths));
  ipcMain.handle(filesChannel.trash, (_event, paths: string[]) =>
    trashEntries(paths, homeDirectory()),
  );
  ipcMain.handle(filesChannel.undo, () => undoLast());
  ipcMain.handle(filesChannel.createFolder, (_event, directory: string) => createFolder(directory));
  ipcMain.handle(filesChannel.copyText, (_event, text: string) => clipboard.writeText(text));
  ipcMain.on(filesChannel.startDrag, (event, payload: DragPayload) => {
    const paths = payload.paths.filter((path) => typeof path === "string" && path.length > 0);

    if (paths.length === 0) {
      return;
    }

    // Hands the real files to the OS, so any app that accepts a drop gets them
    // as files, exactly as if they were dragged out of Finder.
    event.sender.startDrag({
      file: paths[0],
      files: paths,
      icon: dragImageOf(payload.icon),
    });
  });
  ipcMain.handle(filesChannel.watch, (event, path: string | null, showHidden?: boolean) => {
    if (path === null) {
      unwatchDirectory(event.sender);
      return;
    }

    watchDirectory(event.sender, path, showHidden === true);
  });
  ipcMain.handle(filesChannel.fileShortcutScope, (event, active: boolean) =>
    setFileShortcutScope(event.sender, active),
  );
  ipcMain.handle(filesChannel.contextMenu, (event, request: ContextMenuRequest) =>
    showContextMenu(BrowserWindow.fromWebContents(event.sender), request),
  );
  ipcMain.on(filesChannel.search, (event, root: unknown, query: unknown) => {
    // The renderer picks neither the limits nor the budget, so a request can
    // only name what to search.
    if (typeof root !== "string" || typeof query !== "string" || root.length === 0) {
      return;
    }

    searchSession(event.sender).start({ root, query, ...searchDefaults });
  });
  ipcMain.on(filesChannel.cancelSearch, (event) => {
    searches.get(event.sender)?.cancel();
  });
  ipcMain.handle(terminalChannel.start, (event, value: unknown): TerminalStartResult => {
    const request = terminalStartRequest(value);

    if (request === null) {
      return { ok: false, message: "Invalid terminal request" };
    }

    return startTerminal(event.sender, request);
  });
  ipcMain.on(terminalChannel.write, (event, id: unknown, data: unknown) => {
    if (typeof id !== "number" || typeof data !== "string") {
      return;
    }

    writeTerminal(event.sender, id, data);
  });
  ipcMain.on(terminalChannel.resize, (event, id: unknown, cols: unknown, rows: unknown) => {
    if (typeof id !== "number" || typeof cols !== "number" || typeof rows !== "number") {
      return;
    }

    resizeTerminal(event.sender, id, cols, rows);
  });
  ipcMain.on(terminalChannel.stop, (event) => stopTerminal(event.sender));

  // Every window shows the same mounts, so one watcher tells them all.
  const stopWatchingLocations = watchLocations(() => {
    for (const window of BrowserWindow.getAllWindows()) {
      window.webContents.send(filesChannel.locationsChanged);
    }
  });

  app.on("will-quit", () => stopWatchingLocations());

  app.on("will-quit", () => stopAllTerminals());

  createWindow();

  app.on("activate", function () {
    // On macOS it's common to re-create a window in the app when the
    // dock icon is clicked and there are no other windows open.
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
  });
});

// Quit when all windows are closed, except on macOS. There, it's common
// for applications and their menu bar to stay active until the user quits
// explicitly with Cmd + Q.
app.on("window-all-closed", () => {
  if (process.platform !== "darwin") {
    app.quit();
  }
});

// In this file you can include the rest of your app's specific main process
// code. You can also put them in separate files and require them here.
