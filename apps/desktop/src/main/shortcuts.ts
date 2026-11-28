import type { WebContents } from "electron";
import { filesChannel } from "../shared/files";
import type { FileShortcut } from "../shared/files";

interface ShortcutInput {
  type: string;
  key: string;
  meta: boolean;
  control: boolean;
  alt: boolean;
  shift: boolean;
  isAutoRepeat: boolean;
}

const shortcutByKey: Record<string, FileShortcut> = {
  c: "copy",
  v: "paste",
  x: "cut",
  z: "undo",
};

/**
 * On macOS the Edit menu owns ⌘C/⌘X/⌘V/⌘Z: the accelerator is resolved in the
 * browser process and the keystroke never reaches the renderer. While the
 * renderer has a file selection to act on it claims those keys, and they are
 * turned into `files:fileShortcut` messages before the menu sees them.
 */
const active = new WeakSet<WebContents>();

export function setFileShortcutScope(webContents: WebContents, enabled: boolean): void {
  if (enabled) {
    active.add(webContents);
  } else {
    active.delete(webContents);
  }
}

export function fileShortcutFor(
  input: ShortcutInput,
  platform: NodeJS.Platform = process.platform,
): FileShortcut | null {
  if (platform !== "darwin" || input.type !== "keyDown" || input.isAutoRepeat) {
    return null;
  }

  if (!input.meta || input.control || input.alt || input.shift) {
    return null;
  }

  return shortcutByKey[input.key.toLowerCase()] ?? null;
}

/** Claims the keystroke before the Edit menu does, when the renderer asked for it. */
export function interceptFileShortcut(
  webContents: WebContents,
  input: ShortcutInput,
  prevent: () => void,
): void {
  if (!active.has(webContents)) {
    return;
  }

  const shortcut = fileShortcutFor(input);

  if (shortcut === null) {
    return;
  }

  prevent();
  webContents.send(filesChannel.fileShortcut, shortcut);
}
