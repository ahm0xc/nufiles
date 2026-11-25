import { promises as fs } from "node:fs";
import type { Dirent, Stats } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import type { DirectoryListing, FileEntry, ListResult } from "../shared/files";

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
