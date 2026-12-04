import { promises as fs } from "node:fs";

export async function exists(path: string): Promise<boolean> {
  try {
    await fs.lstat(path);
    return true;
  } catch {
    return false;
  }
}

/**
 * Whether two paths name the same item on disk. On a case-insensitive volume
 * `a.txt` and `A.txt` do, which is what makes a case-only rename possible.
 */
export async function sameItem(first: string, second: string): Promise<boolean> {
  try {
    const [a, b] = await Promise.all([fs.lstat(first), fs.lstat(second)]);

    return a.dev === b.dev && a.ino === b.ino;
  } catch {
    return false;
  }
}

/** Moves `from` to `to`, copying when the two are on different volumes. */
export async function movePath(from: string, to: string): Promise<void> {
  try {
    await fs.rename(from, to);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EXDEV") {
      throw error;
    }

    await fs.cp(from, to, { recursive: true });
    await fs.rm(from, { recursive: true, force: true });
  }
}
