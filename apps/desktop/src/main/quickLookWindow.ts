import { BrowserWindow, nativeTheme, screen } from "electron";
import { join } from "node:path";
import { is } from "@electron-toolkit/utils";
import { filesChannel } from "../shared/files";
import type { FileEntry, QuickLookContentSize, QuickLookDirection } from "../shared/files";

const minWindowWidth = 340;
const minWindowHeight = 220;

let previewWindow: BrowserWindow | null = null;
let owner: Electron.WebContents | null = null;
let guardedOwner: BrowserWindow | null = null;
let pendingEntry: FileEntry | null = null;
let loaded = false;
let readyToShow = false;
let presented = false;
let pendingPresent = false;

/** Shows the window once it has painted, at the size the content asked for. */
function presentPreview(): void {
  const win = previewWindow;

  if (win === null || win.isDestroyed() || presented) {
    return;
  }

  if (!readyToShow) {
    pendingPresent = true;
    return;
  }

  win.show();
  presented = true;
}

function focusPreview(): void {
  if (previewWindow !== null && !previewWindow.isDestroyed() && previewWindow.isVisible()) {
    previewWindow.focus();
  }
}

/** While the preview is open, any focus pulled back to the file list bounces here. */
function guardOwnerFocus(ownerContents: Electron.WebContents): void {
  const ownerWindow = BrowserWindow.fromWebContents(ownerContents);

  if (ownerWindow === null || guardedOwner === ownerWindow) {
    return;
  }

  releaseOwnerFocus();
  guardedOwner = ownerWindow;
  ownerWindow.on("focus", focusPreview);
}

function releaseOwnerFocus(): void {
  if (guardedOwner !== null && !guardedOwner.isDestroyed()) {
    guardedOwner.removeListener("focus", focusPreview);
  }

  guardedOwner = null;
}

function windowBackground(): string {
  // A transparent window lets the system vibrancy view behind it show through.
  if (process.platform === "darwin") {
    return "#00000000";
  }

  return nativeTheme.shouldUseDarkColors ? "#0a0a0a" : "#ffffff";
}

/** macOS blurs the desktop behind the window; other platforms get the tint only. */
const glass: Electron.BrowserWindowConstructorOptions =
  process.platform === "darwin"
    ? { transparent: true, vibrancy: "under-window", visualEffectState: "active" }
    : {};

/**
 * A preview window sized from the screen the file list is on, not from the file
 * list itself, so a small browser still gets a large preview.
 */
function boundsFor(ownerContents: Electron.WebContents): Electron.Rectangle {
  const ownerWindow = BrowserWindow.fromWebContents(ownerContents);
  const display = ownerWindow
    ? screen.getDisplayMatching(ownerWindow.getBounds())
    : screen.getPrimaryDisplay();
  const { workArea } = display;
  const width = Math.round(Math.min(Math.max(workArea.width * 0.62, 560), workArea.width));
  const height = Math.round(Math.min(Math.max(workArea.height * 0.72, 420), workArea.height));

  return {
    width,
    height,
    x: Math.round(workArea.x + (workArea.width - width) / 2),
    y: Math.round(workArea.y + (workArea.height - height) / 2),
  };
}

function sendEntry(entry: FileEntry): void {
  if (previewWindow !== null && !previewWindow.isDestroyed() && loaded) {
    previewWindow.webContents.send(filesChannel.quickLookEntry, entry);
  }
}

/**
 * Fits the window to the content: never bigger than 90% of the screen, never
 * scaled past 1:1, and always keeping the content's aspect ratio. Header and
 * footer keep their exact height, so the body is edge to edge.
 */
export function resizeQuickLookContent(size: QuickLookContentSize): void {
  const win = previewWindow;

  if (win === null || win.isDestroyed()) {
    return;
  }

  const { width: naturalWidth, height: naturalHeight } = size;

  if (!Number.isFinite(naturalWidth) || !Number.isFinite(naturalHeight)) {
    return;
  }

  if (naturalWidth <= 0 || naturalHeight <= 0) {
    return;
  }

  const { workArea } = screen.getDisplayMatching(win.getBounds());
  const maxWidth = Math.round(workArea.width * 0.9);
  const maxHeight = Math.round(workArea.height * 0.9);
  const chrome = Math.round(
    Number.isFinite(size.chrome) ? Math.min(Math.max(size.chrome, 0), 240) : 78,
  );
  const availableHeight = Math.max(120, maxHeight - chrome);

  let contentWidth: number;
  let contentHeight: number;

  if (size.fit) {
    const aspect = naturalWidth / naturalHeight;

    if (maxWidth / availableHeight > aspect) {
      contentHeight = availableHeight;
      contentWidth = contentHeight * aspect;
    } else {
      contentWidth = maxWidth;
      contentHeight = contentWidth / aspect;
    }
  } else {
    const scale = Math.min(1, maxWidth / naturalWidth, availableHeight / naturalHeight);

    contentWidth = naturalWidth * scale;
    contentHeight = naturalHeight * scale;
  }

  const width = Math.round(Math.min(maxWidth, Math.max(minWindowWidth, contentWidth)));
  const height = Math.round(Math.min(maxHeight, Math.max(minWindowHeight, contentHeight + chrome)));

  const current = win.getBounds();
  const centerX = current.x + current.width / 2;
  const centerY = current.y + current.height / 2;
  const x = Math.round(
    Math.min(Math.max(centerX - width / 2, workArea.x), workArea.x + workArea.width - width),
  );
  const y = Math.round(
    Math.min(Math.max(centerY - height / 2, workArea.y), workArea.y + workArea.height - height),
  );

  win.setBounds({ x, y, width, height });
  presentPreview();
}

function createWindow(ownerContents: Electron.WebContents): BrowserWindow {
  const win = new BrowserWindow({
    ...boundsFor(ownerContents),
    title: "Quick Look",
    show: false,
    frame: false,
    resizable: true,
    movable: true,
    minWidth: minWindowWidth,
    minHeight: minWindowHeight,
    minimizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    acceptFirstMouse: true,
    backgroundColor: windowBackground(),
    ...glass,
    webPreferences: {
      preload: join(__dirname, "../preload/index.js"),
      sandbox: false,
      // Chromium's PDF viewer is a plugin, and Quick Look shows PDFs inline.
      plugins: true,
    },
  });

  const syncBackground = (): void => {
    if (!win.isDestroyed()) {
      win.setBackgroundColor(windowBackground());
    }
  };

  if (process.platform === "darwin") {
    // Joining all spaces must not transform the app into a UIElement, which
    // would make the Dock icon disappear while the preview is open.
    win.setVisibleOnAllWorkspaces(true, {
      visibleOnFullScreen: true,
      skipTransformProcessType: true,
    });
  }

  nativeTheme.on("updated", syncBackground);
  loaded = false;
  readyToShow = false;
  presented = false;
  pendingPresent = false;

  win.webContents.on("before-input-event", (event, input) => {
    // Catch Space/Escape at the WebContents level so it also works while focus
    // is inside the PDF viewer or a native media control.
    if (input.type !== "keyDown" || input.isAutoRepeat) {
      return;
    }

    if (input.meta || input.control || input.alt) {
      return;
    }

    if (input.key === " " || input.code === "Space" || input.key === "Escape") {
      event.preventDefault();
      hideQuickLook();
    }
  });

  win.webContents.once("did-finish-load", () => {
    if (previewWindow !== win) {
      return;
    }

    loaded = true;

    if (pendingEntry !== null) {
      sendEntry(pendingEntry);
    }
  });

  win.once("ready-to-show", () => {
    if (previewWindow !== win) {
      return;
    }

    readyToShow = true;

    if (pendingPresent) {
      presentPreview();
    }
  });

  // If the content never reports a size, still show the window rather than
  // leaving the main window blocked with nothing on top of it.
  const fallback = setTimeout(() => {
    if (previewWindow === win) {
      presentPreview();
    }
  }, 400);

  win.on("closed", () => {
    clearTimeout(fallback);
    nativeTheme.off("updated", syncBackground);

    // A replacement window may already have taken over after a fast reopen.
    if (previewWindow !== win) {
      return;
    }

    previewWindow = null;
    loaded = false;
    presented = false;
    readyToShow = false;
    pendingPresent = false;
    releaseOwnerFocus();

    const previousOwner = owner;
    owner = null;

    if (previousOwner !== null && !previousOwner.isDestroyed()) {
      previousOwner.send(filesChannel.quickLookClosed);
      BrowserWindow.fromWebContents(previousOwner)?.focus();
    }
  });

  if (is.dev && process.env["ELECTRON_RENDERER_URL"]) {
    void win.loadURL(`${process.env["ELECTRON_RENDERER_URL"]}/preview.html`);
  } else {
    void win.loadFile(join(__dirname, "../renderer/preview.html"));
  }

  return win;
}

/** Opens the preview for `entry`, or updates the one already open. */
export function showQuickLook(ownerContents: Electron.WebContents, entry: FileEntry): void {
  owner = ownerContents;
  pendingEntry = entry;
  guardOwnerFocus(ownerContents);

  if (previewWindow === null || previewWindow.isDestroyed()) {
    previewWindow = createWindow(ownerContents);
    return;
  }

  sendEntry(entry);
}

/** Brings the preview to the front when something tries to focus the file list. */
export function focusQuickLook(): void {
  focusPreview();
}

export function hideQuickLook(): void {
  if (previewWindow !== null && !previewWindow.isDestroyed()) {
    previewWindow.close();
  }
}

/** The entry the open preview should show, fetched by the window on first paint. */
export function currentQuickLookEntry(): FileEntry | null {
  return previewWindow === null || previewWindow.isDestroyed() ? null : pendingEntry;
}

/** Arrow keys pressed while the preview has focus move the file list selection. */
export function forwardQuickLookNavigation(direction: QuickLookDirection): void {
  if (owner !== null && !owner.isDestroyed()) {
    owner.send(filesChannel.quickLookNavigate, direction);
  }
}
