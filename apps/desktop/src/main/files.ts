import { promises as fs } from "node:fs";
import type { Dirent, Stats } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import type { ClipboardMode, DirectoryListing, FileEntry, ListResult } from "../shared/files";

export function homeDirectory(): string {
  return homedir();
}

async function entryFromDirent(parent: string, dirent: Dirent): Promise<FileEntry | null> {
  const path = join(parent, dirent.name);
  let stats: Stats;

  try {
    stats = await fs.stat(path);
  } catch {
    try {
      stats = await fs.lstat(path);
    } catch {
      return null;
    }

    return { name: dirent.name, path, kind: "file", sizeBytes: 0, modifiedAtMs: stats.mtimeMs };
  }

  if (stats.isDirectory()) {
    return {
      name: dirent.name,
      path,
      kind: "directory",
      sizeBytes: null,
      modifiedAtMs: stats.mtimeMs,
    };
  }

  return {
    name: dirent.name,
    path,
    kind: "file",
    sizeBytes: stats.size,
    modifiedAtMs: stats.mtimeMs,
  };
}

function compareEntries(a: FileEntry, b: FileEntry): number {
  if (a.kind !== b.kind) {
    return a.kind === "directory" ? -1 : 1;
  }

  return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
}

export async function readDirectory(path: string): Promise<DirectoryListing> {
  const dirents = await fs.readdir(path, { withFileTypes: true });
  const visible = dirents.filter((dirent) => !dirent.name.startsWith("."));
  const described = await Promise.all(visible.map((dirent) => entryFromDirent(path, dirent)));

  return {
    path,
    entries: described
      .filter((entry): entry is FileEntry => entry !== null)
      .toSorted(compareEntries),
  };
}

export async function listDirectory(path: string): Promise<ListResult> {
  try {
    return { ok: true, listing: await readDirectory(path) };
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

async function exists(path: string): Promise<boolean> {
  try {
    await fs.lstat(path);
    return true;
  } catch {
    return false;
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

  if (await exists(target)) {
    const [source, existing] = await Promise.all([fs.lstat(path), fs.lstat(target)]);

    if (source.dev !== existing.dev || source.ino !== existing.ino) {
      throw new Error("An item with that name already exists");
    }
  }

  await fs.rename(path, target);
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

  for (const source of paths) {
    const directoryEntry = await isDirectory(source);
    const target = await uniqueTarget(dirname(source), basename(source), directoryEntry);

    await fs.cp(source, target, { recursive: true });
    created.push(target);
  }

  return created;
}

async function moveOrCopy(source: string, target: string): Promise<void> {
  try {
    await fs.rename(source, target);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EXDEV") {
      throw error;
    }

    await fs.cp(source, target, { recursive: true });
    await fs.rm(source, { recursive: true, force: true });
  }
}

export async function pasteInto(directory: string): Promise<string[]> {
  const current = clipboard;

  if (current === null) {
    return [];
  }

  const created: string[] = [];

  for (const source of current.paths) {
    if (current.mode === "cut" && dirname(source) === directory) {
      continue;
    }

    const directoryEntry = await isDirectory(source);
    const target = await uniqueTarget(directory, basename(source), directoryEntry);

    if (current.mode === "copy") {
      await fs.cp(source, target, { recursive: true });
    } else {
      await moveOrCopy(source, target);
    }

    created.push(target);
  }

  if (current.mode === "cut") {
    clipboard = null;
  }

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

  return candidate;
}
