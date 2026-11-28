import { promises as fs } from "node:fs";
import type { Dirent, Stats } from "node:fs";
import { join } from "node:path";
import type { FileEntry } from "../shared/files";

/** What one entry the disk just showed is, or null when it cannot be read at all. */
export async function entryFromDirent(parent: string, dirent: Dirent): Promise<FileEntry | null> {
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

    return {
      name: dirent.name,
      path,
      kind: "file",
      sizeBytes: 0,
      modifiedAtMs: stats.mtimeMs,
      createdAtMs: stats.birthtimeMs,
    };
  }

  if (stats.isDirectory()) {
    return {
      name: dirent.name,
      path,
      kind: "directory",
      sizeBytes: null,
      modifiedAtMs: stats.mtimeMs,
      createdAtMs: stats.birthtimeMs,
    };
  }

  return {
    name: dirent.name,
    path,
    kind: "file",
    sizeBytes: stats.size,
    modifiedAtMs: stats.mtimeMs,
    createdAtMs: stats.birthtimeMs,
  };
}
