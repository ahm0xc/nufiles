import { promises as fs } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import type {
  EntryKind,
  PathCompletion,
  PathCompletionResult,
  ResolvePathResult,
} from "../shared/files";

/** More suggestions than a dialog can show at once would only slow it down. */
const completionLimit = 50;

/**
 * The absolute path `text` names: a leading `~` is the home folder, a relative
 * path is resolved against `base`, and everything else is used as it is.
 */
export function expandPath(text: string, base: string, home: string = homedir()): string {
  const trimmed = text.trim();

  if (trimmed === "") {
    return base;
  }

  if (trimmed === "~") {
    return home;
  }

  if (trimmed.startsWith("~/")) {
    return resolve(home, trimmed.slice(2));
  }

  return resolve(base, trimmed);
}

export interface CompletionInput {
  /** The folder whose children complete the text. */
  directory: string;
  /** The part of the last segment that is already typed. */
  prefix: string;
}

/**
 * Splits typed text into the folder to read and the name prefix to match. A
 * trailing slash (or a last segment of `.`/`..`) lists that folder instead of
 * completing a name inside its parent.
 */
export function splitCompletionInput(
  text: string,
  base: string,
  home: string = homedir(),
): CompletionInput {
  const trimmed = text.trim();

  if (trimmed === "~" || trimmed.endsWith("/")) {
    return { directory: expandPath(trimmed, base, home), prefix: "" };
  }

  const slash = trimmed.lastIndexOf("/");
  const segment = slash === -1 ? trimmed : trimmed.slice(slash + 1);

  if (segment === "" || segment === "." || segment === "..") {
    return { directory: expandPath(trimmed, base, home), prefix: "" };
  }

  const directoryText = slash === -1 ? "" : trimmed.slice(0, slash + 1);

  return { directory: expandPath(directoryText, base, home), prefix: segment };
}

/** Whether `path` is a folder, following symlinks to folders. */
async function isFolder(
  entryPath: string,
  direntIsDirectory: boolean,
  direntIsSymlink: boolean,
): Promise<boolean> {
  if (direntIsDirectory) {
    return true;
  }

  if (!direntIsSymlink) {
    return false;
  }

  try {
    return (await fs.stat(entryPath)).isDirectory();
  } catch {
    return false;
  }
}

/**
 * Folders whose names start with the typed prefix. Hidden folders are skipped
 * unless the prefix itself starts with a dot, matching what the list shows.
 */
export async function completePath(
  text: string,
  base: string,
  home: string = homedir(),
): Promise<PathCompletionResult> {
  const { directory, prefix } = splitCompletionInput(text, base, home);
  const needle = prefix.toLowerCase();
  const showHidden = prefix.startsWith(".");

  const dirents = await fs.readdir(directory, { withFileTypes: true }).catch(() => null);

  if (dirents === null) {
    return { directory: null, entries: [] };
  }

  const matches = dirents
    .filter(
      (dirent) =>
        (showHidden || !dirent.name.startsWith(".")) &&
        dirent.name.toLowerCase().startsWith(needle) &&
        (dirent.isDirectory() || dirent.isSymbolicLink()),
    )
    .toSorted((left, right) =>
      left.name.localeCompare(right.name, undefined, {
        numeric: true,
        sensitivity: "base",
      }),
    )
    .slice(0, completionLimit);

  const described = await Promise.all(
    matches.map(async (dirent): Promise<PathCompletion | null> => {
      const path = join(directory, dirent.name);

      return (await isFolder(path, dirent.isDirectory(), dirent.isSymbolicLink()))
        ? { name: dirent.name, path }
        : null;
    }),
  );

  return {
    directory,
    entries: described.filter((entry): entry is PathCompletion => entry !== null),
  };
}

function failureMessage(error: unknown): string {
  const code = error instanceof Error ? (error as NodeJS.ErrnoException).code : undefined;

  switch (code) {
    case "ENOENT":
      return "That path doesn't exist.";
    case "ENOTDIR":
      return "That path is not a folder.";
    case "EACCES":
    case "EPERM":
      return "You don't have permission to open that path.";
    default:
      return error instanceof Error ? error.message : String(error);
  }
}

/**
 * The folder or file a typed path names, so the dialog can open a folder or
 * select a file in the folder that holds it.
 */
export async function resolvePathTarget(
  text: string,
  base: string,
  home: string = homedir(),
): Promise<ResolvePathResult> {
  const trimmed = text.trim();

  if (trimmed === "") {
    return { ok: false, message: "Type a path to open." };
  }

  const path = expandPath(trimmed, base, home);

  try {
    const stats = await fs.stat(path);
    const kind: EntryKind = stats.isDirectory() ? "directory" : "file";

    return { ok: true, target: { path, kind } };
  } catch (error) {
    return { ok: false, message: failureMessage(error) };
  }
}
