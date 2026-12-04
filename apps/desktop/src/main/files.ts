import { promises as fs } from "node:fs";
import type { Dirent } from "node:fs";
import { homedir, userInfo } from "node:os";
import { basename, dirname, join } from "node:path";
import type { ClipboardMode, DirectoryListing, FileEntry, ListResult } from "../shared/files";
import { isHiddenName } from "../shared/files";
import { sortEntries } from "../shared/sorting";
import { entryFromDirent } from "./entries";
import { exists, movePath, sameItem } from "./fsOps";
import { readSortOrder } from "./sorting";
import { recordUndo } from "./undo";
import type { MoveItem, TrashItem } from "./undo";

export function homeDirectory(): string {
  return homedir();
}

// Stat a bounded number of entries at a time: a watch refresh re-reads the whole
// directory, and an unbounded `Promise.all` over thousands of entries stalls the
// main process.
const statConcurrency = 16;

async function describeEntries(
  parent: string,
  dirents: Dirent[],
): Promise<Array<FileEntry | null>> {
  const described: Array<FileEntry | null> = [];
  let cursor = 0;

  async function worker(): Promise<void> {
    while (cursor < dirents.length) {
      const index = cursor;
      cursor += 1;
      described[index] = await entryFromDirent(parent, dirents[index]);
    }
  }

  const workers = Math.min(statConcurrency, dirents.length);

  await Promise.all(Array.from({ length: workers }, () => worker()));

  return described;
}

/** Dotfiles are hidden unless the list was asked to show them. */
export async function readDirectory(path: string, showHidden = false): Promise<DirectoryListing> {
  const dirents = await fs.readdir(path, { withFileTypes: true });
  const visible = showHidden ? dirents : dirents.filter((dirent) => !isHiddenName(dirent.name));
  // The stored order is read alongside the entries so a refresh comes back
  // sorted the way the folder was left.
  const [described, order] = await Promise.all([
    describeEntries(path, visible),
    readSortOrder(path),
  ]);
  const entries = described.filter((entry): entry is FileEntry => entry !== null);

  return { path, sort: order, entries: sortEntries(entries, order) };
}

export async function listDirectory(path: string, showHidden = false): Promise<ListResult> {
  try {
    return { ok: true, listing: await readDirectory(path, showHidden) };
  } catch (error) {
    const code = error instanceof Error ? (error as NodeJS.ErrnoException).code : undefined;

    if (code === "EPERM" || code === "EACCES") {
      return {
        ok: false,
        error: {
          code: "permission-denied",
          path,
          message: "You don't have permission to open this folder.",
        },
      };
    }

    if (code === "ENOENT") {
      return {
        ok: false,
        error: { code: "not-found", path, message: "This folder no longer exists." },
      };
    }

    return {
      ok: false,
      error: {
        code: "unknown",
        path,
        message: error instanceof Error ? error.message : String(error),
      },
    };
  }
}

export async function renameEntry(path: string, newName: string): Promise<void> {
  const name = newName.trim();

  if (name.length === 0) {
    throw new Error("Enter a name for this item");
  }

  if (name.includes("/") || name === "." || name === "..") {
    throw new Error("That name can't be used");
  }

  const target = join(dirname(path), name);

  // The name it already has: nothing to do, and nothing for undo to reverse.
  if (target === path) {
    return;
  }

  // A name that is taken is refused, unless it is this item's own name in
  // another case.
  if ((await exists(target)) && !(await sameItem(path, target))) {
    throw new Error("An item with that name already exists");
  }

  await fs.rename(path, target);
  recordUndo({ kind: "rename", from: path, to: target });
}

let clipboard: { mode: ClipboardMode; paths: string[] } | null = null;

export function setClipboard(paths: string[], mode: ClipboardMode): void {
  clipboard = { mode, paths: [...paths] };
}

async function isDirectory(path: string): Promise<boolean> {
  const stats = await fs.stat(path);

  return stats.isDirectory();
}

function splitExtension(name: string): { base: string; extension: string } {
  const index = name.lastIndexOf(".");

  if (index <= 0) {
    return { base: name, extension: "" };
  }

  return { base: name.slice(0, index), extension: name.slice(index) };
}

async function uniqueTarget(
  directory: string,
  name: string,
  directoryEntry: boolean,
): Promise<string> {
  const first = join(directory, name);

  if (!(await exists(first))) {
    return first;
  }

  const { base, extension } = directoryEntry ? { base: name, extension: "" } : splitExtension(name);

  for (let index = 1; ; index += 1) {
    const suffix = index === 1 ? " copy" : ` copy ${index}`;
    const candidate = join(directory, `${base}${suffix}${extension}`);

    if (!(await exists(candidate))) {
      return candidate;
    }
  }
}

export async function duplicateEntries(paths: string[]): Promise<string[]> {
  const created: string[] = [];

  try {
    for (const source of paths) {
      const directoryEntry = await isDirectory(source);
      const target = await uniqueTarget(dirname(source), basename(source), directoryEntry);

      await fs.cp(source, target, { recursive: true });
      created.push(target);
    }
  } finally {
    // A duplicate that fails halfway still leaves earlier copies behind, so they
    // are recorded even when the loop throws.
    if (created.length > 0) {
      recordUndo({ kind: "copies", created });
    }
  }

  return created;
}

/**
 * Copies or moves the clipboard into `directory`. `move` ignores how the items
 * were copied, so ⌘⌥V pastes a copy as a move and leaves nothing behind.
 */
export async function pasteInto(directory: string, move = false): Promise<string[]> {
  const current = clipboard;

  if (current === null) {
    return [];
  }

  const mode: ClipboardMode = move ? "cut" : current.mode;

  const sources: Array<{ path: string; directoryEntry: boolean }> = [];

  for (const source of current.paths) {
    try {
      const stats = await fs.stat(source);
      sources.push({ path: source, directoryEntry: stats.isDirectory() });
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code !== "ENOENT") {
        throw error;
      }
    }
  }

  if (sources.length === 0) {
    clipboard = null;
    return [];
  }

  const created: string[] = [];
  const moves: MoveItem[] = [];

  try {
    for (const source of sources) {
      if (mode === "cut" && dirname(source.path) === directory) {
        continue;
      }

      const target = await uniqueTarget(directory, basename(source.path), source.directoryEntry);

      if (mode === "copy") {
        await fs.cp(source.path, target, { recursive: true });
      } else {
        await movePath(source.path, target);
        moves.push({ from: source.path, to: target });
      }

      created.push(target);
    }
  } finally {
    // A paste that fails halfway has still copied or moved the earlier items, so
    // they are recorded even when the loop throws.
    if (mode === "copy" && created.length > 0) {
      recordUndo({ kind: "copies", created });
    } else if (moves.length > 0) {
      recordUndo({ kind: "moves", items: moves });
    }
  }

  clipboard = mode === "cut" ? null : { mode: "copy", paths: sources.map((source) => source.path) };

  return created;
}

export async function createFolder(directory: string): Promise<string> {
  let index = 1;
  let candidate = join(directory, "New Folder");

  while (await exists(candidate)) {
    index += 1;
    candidate = join(directory, `New Folder ${index}`);
  }

  await fs.mkdir(candidate);
  recordUndo({ kind: "new-folder", path: candidate });

  return candidate;
}

/**
 * The Trash that holds `source`: the user's own Trash on the boot volume, the
 * volume's `.Trashes` anywhere else. Both are ordinary folders, so a move names
 * its destination and undo can always put the item back.
 */
async function trashDirectoryFor(source: string, home: string): Promise<string> {
  const root = await volumeRoot(source);

  if (root === "/") {
    return join(home, ".Trash");
  }

  const perVolume = join(root, ".Trashes", String(userInfo().uid));

  return (await exists(perVolume)) ? perVolume : join(home, ".Trash");
}

/** The mount point holding `path`, found by walking up until the device changes. */
async function volumeRoot(path: string): Promise<string> {
  const device = (await fs.lstat(path)).dev;
  let current = dirname(path);

  for (;;) {
    const parent = dirname(current);

    if (parent === current) {
      return current;
    }

    if ((await fs.lstat(parent)).dev !== device) {
      return current;
    }

    current = parent;
  }
}

/** A name in `directory` that is free, appending `2`, `3` … as needed. */
async function uniqueTrashTarget(directory: string, name: string): Promise<string> {
  const first = join(directory, name);

  if (!(await exists(first))) {
    return first;
  }

  for (let index = 2; ; index += 1) {
    const candidate = join(directory, `${name} ${index}`);

    if (!(await exists(candidate))) {
      return candidate;
    }
  }
}

/**
 * Moves every source into the Trash and records how to put each one back.
 * The move is done here rather than by `shell.trashItem` because macOS refuses
 * to list the Trash, so the name the OS picks cannot be learned and the item
 * could not be restored.
 */
export async function trashEntries(sources: string[], home: string): Promise<TrashItem[]> {
  const items: TrashItem[] = [];

  try {
    for (const source of sources) {
      const directory = await trashDirectoryFor(source, home);
      const target = await uniqueTrashTarget(directory, basename(source));

      await movePath(source, target);
      items.push({ original: source, trashed: target });
    }
  } finally {
    // Items moved before a later one failed are already in the Trash, so the
    // ones that made it are recorded even when the loop throws.
    if (items.length > 0) {
      recordUndo({ kind: "trash", items });
    }
  }

  return items;
}
