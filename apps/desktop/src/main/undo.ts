import { promises as fs } from "node:fs";
import { basename, dirname } from "node:path";
import type { UndoResult } from "../shared/files";
import { exists, movePath, sameItem } from "./fsOps";

/** How many file actions one window can walk back. */
const undoLimit = 50;

/** One entry that Move to Trash took off disk, and where it was put. */
export interface TrashItem {
  original: string;
  trashed: string;
}

/** One item a paste moved from where it was to where it now sits. */
export interface MoveItem {
  from: string;
  to: string;
}

/** Everything Cmd-Z can reverse, described so it can be reversed without the UI. */
export type UndoStep =
  | { kind: "trash"; items: TrashItem[] }
  | { kind: "rename"; from: string; to: string }
  | { kind: "copies"; created: string[] }
  | { kind: "moves"; items: MoveItem[] }
  | { kind: "new-folder"; path: string };

const steps: UndoStep[] = [];

/** Records an inverse step, dropping the oldest once the stack passes its limit. */
export function recordUndo(step: UndoStep): void {
  steps.push(step);

  while (steps.length > undoLimit) {
    steps.shift();
  }
}

/**
 * Puts `current` back where it came from. The destination is never overwritten:
 * a name that reappeared, or one that no longer exists, is reported instead.
 */
async function moveBack(current: string, original: string): Promise<void> {
  if (!(await exists(current))) {
    throw new Error(`"${basename(current)}" is no longer there`);
  }

  // Undoing a case-only rename finds the old name "taken" by the item itself.
  if ((await exists(original)) && !(await sameItem(current, original))) {
    throw new Error(`"${basename(original)}" already exists`);
  }

  await movePath(current, original);
}

async function undoTrash(items: TrashItem[]): Promise<UndoResult> {
  const restored: string[] = [];
  const missing: string[] = [];

  for (const item of items) {
    if (!(await exists(item.trashed))) {
      missing.push(basename(item.original));
      continue;
    }

    await movePath(item.trashed, item.original);
    restored.push(item.original);
  }

  if (missing.length > 0) {
    const message =
      missing.length === 1
        ? `"${missing[0]}" is no longer in the Trash`
        : `Restored ${restored.length}, but "${missing[0]}" is no longer in the Trash`;

    throw new Error(message);
  }

  return { undone: true, directories: unique(restored.map(dirname)), select: restored[0] };
}

async function undoMoves(items: MoveItem[]): Promise<UndoResult> {
  for (const item of items) {
    await moveBack(item.to, item.from);
  }

  return {
    undone: true,
    directories: unique(items.map((item) => dirname(item.from))),
    select: items[0].from,
  };
}

async function undoCopies(created: string[]): Promise<UndoResult> {
  for (const path of created) {
    await fs.rm(path, { recursive: true, force: true });
  }

  return { undone: true, directories: unique(created.map(dirname)), select: null };
}

async function undoNewFolder(path: string): Promise<UndoResult> {
  try {
    await fs.rmdir(path);
  } catch (error) {
    const code = (error as NodeJS.ErrnoException).code;

    // Already gone counts as undone, but a folder that gained contents is the
    // user's data now and is never removed out from under them.
    if (code === "ENOENT") {
      return { undone: true, directories: [dirname(path)], select: null };
    }

    if (code === "ENOTEMPTY" || code === "EEXIST") {
      throw new Error(`"${basename(path)}" is not empty`, { cause: error });
    }

    throw error;
  }

  return { undone: true, directories: [dirname(path)], select: null };
}

function unique(paths: string[]): string[] {
  return [...new Set(paths)];
}

/** Reverses the most recently recorded action, or reports why it cannot. */
export async function undoLast(): Promise<UndoResult> {
  const step = steps.pop();

  if (step === undefined) {
    return { undone: false, reason: "empty" };
  }

  try {
    switch (step.kind) {
      case "trash":
        return await undoTrash(step.items);
      case "rename":
        await moveBack(step.to, step.from);
        return { undone: true, directories: [dirname(step.from)], select: step.from };
      case "copies":
        return await undoCopies(step.created);
      case "moves":
        return await undoMoves(step.items);
      case "new-folder":
        return await undoNewFolder(step.path);
    }
  } catch (error) {
    return {
      undone: false,
      reason: "failed",
      message: error instanceof Error ? error.message : String(error),
    };
  }
}
