import { afterEach, beforeEach, describe, expect, mock, test } from "bun:test";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { exists } from "./fsOps";
import { undoLast } from "./undo";

// `files.ts` reads sort order through `./sorting`, which imports Electron's
// `app` for its userData path. Bun has no Electron runtime, so that store is
// stubbed here; none of the operations under test read or write a sort order.
mock.module("./sorting", () => ({
  readSortOrder: () => Promise.resolve({ key: "name", direction: "asc" }),
  setSortOrder: () => Promise.resolve(),
}));

const { createFolder, duplicateEntries, pasteInto, renameEntry, setClipboard, trashEntries } =
  await import("./files");

const created: string[] = [];

async function tempDir(): Promise<string> {
  const dir = await mkdtemp(join(tmpdir(), "nufiles-undo-"));

  created.push(dir);

  return dir;
}

beforeEach(async () => {
  // Drain any step a previous test recorded but never undid, so the shared stack
  // cannot leak from one test into the next.
  while ((await undoLast()).undone) {
    // Empty on purpose.
  }
});

afterEach(async () => {
  await Promise.all(created.splice(0).map((path) => rm(path, { recursive: true, force: true })));
});

describe("undo", () => {
  test("rename undone puts the old name back and the new name is gone", async () => {
    const dir = await tempDir();
    const original = join(dir, "a.txt");

    await writeFile(original, "hello");
    await renameEntry(original, "b.txt");

    expect(await exists(original)).toBe(false);
    expect(await exists(join(dir, "b.txt"))).toBe(true);

    const result = await undoLast();

    expect(result.undone).toBe(true);
    expect(await exists(original)).toBe(true);
    expect(await exists(join(dir, "b.txt"))).toBe(false);
  });

  test("two renames undo in LIFO order", async () => {
    const dir = await tempDir();
    const first = join(dir, "a.txt");
    const second = join(dir, "b.txt");

    await writeFile(first, "a");
    await writeFile(second, "b");
    await renameEntry(first, "x.txt");
    await renameEntry(second, "y.txt");

    await undoLast();
    expect(await exists(join(dir, "y.txt"))).toBe(false);
    expect(await exists(second)).toBe(true);

    await undoLast();
    expect(await exists(join(dir, "x.txt"))).toBe(false);
    expect(await exists(first)).toBe(true);
  });

  test("a name that reappeared is never overwritten by an undo", async () => {
    const dir = await tempDir();
    const original = join(dir, "a.txt");
    const renamed = join(dir, "b.txt");

    await writeFile(original, "hello");
    await renameEntry(original, "b.txt");
    // Something else now holds the name the undo wants.
    await writeFile(original, "new content");

    const result = await undoLast();

    expect(result).toEqual({
      undone: false,
      reason: "failed",
      message: '"a.txt" already exists',
    });
    expect(await readFile(original, "utf8")).toBe("new content");
    expect(await readFile(renamed, "utf8")).toBe("hello");
  });

  test("duplicate undone removes the copy and keeps the original", async () => {
    const dir = await tempDir();
    const original = join(dir, "a.txt");

    await writeFile(original, "hello");

    const [copy] = await duplicateEntries([original]);

    expect(await exists(copy)).toBe(true);

    await undoLast();

    expect(await exists(copy)).toBe(false);
    expect(await exists(original)).toBe(true);
  });

  test("paste-copy undone removes what it created", async () => {
    const sourceDir = await tempDir();
    const targetDir = await tempDir();
    const source = join(sourceDir, "a.txt");

    await writeFile(source, "hello");
    setClipboard([source], "copy");

    const [copy] = await pasteInto(targetDir);

    expect(await exists(copy)).toBe(true);

    await undoLast();

    expect(await exists(copy)).toBe(false);
    expect(await exists(source)).toBe(true);
  });

  test("paste-cut undone moves the item back to its source", async () => {
    const sourceDir = await tempDir();
    const targetDir = await tempDir();
    const source = join(sourceDir, "a.txt");

    await writeFile(source, "hello");
    setClipboard([source], "cut");

    const [moved] = await pasteInto(targetDir);

    expect(await exists(source)).toBe(false);
    expect(await exists(moved)).toBe(true);

    await undoLast();

    expect(await exists(source)).toBe(true);
    expect(await exists(moved)).toBe(false);
  });

  test("move-paste of a copy moves the item and clears the clipboard", async () => {
    const sourceDir = await tempDir();
    const targetDir = await tempDir();
    const otherDir = await tempDir();
    const source = join(sourceDir, "a.txt");

    await writeFile(source, "hello");
    setClipboard([source], "copy");

    const [moved] = await pasteInto(targetDir, true);

    expect(await exists(source)).toBe(false);
    expect(await exists(moved)).toBe(true);
    // The move consumed the clipboard, so a second paste has nothing to do.
    expect(await pasteInto(otherDir)).toEqual([]);

    await undoLast();

    expect(await exists(source)).toBe(true);
    expect(await exists(moved)).toBe(false);
  });

  test("New Folder undone removes the empty folder", async () => {
    const dir = await tempDir();
    const folder = await createFolder(dir);

    expect(await exists(folder)).toBe(true);

    await undoLast();

    expect(await exists(folder)).toBe(false);
  });

  test("New Folder containing a file fails to undo and reports it is not empty", async () => {
    const dir = await tempDir();
    const folder = await createFolder(dir);

    await writeFile(join(folder, "kept.txt"), "x");

    const result = await undoLast();

    expect(result).toEqual({
      undone: false,
      reason: "failed",
      message: `"${basename(folder)}" is not empty`,
    });
    expect(await exists(folder)).toBe(true);
    expect(await exists(join(folder, "kept.txt"))).toBe(true);
  });

  test("Move to Trash is recorded and restored by undoLast", async () => {
    const dir = await tempDir();
    const home = await tempDir();
    const trashDir = join(home, ".Trash");
    const file = join(dir, "a.txt");

    await mkdir(trashDir, { recursive: true });
    await writeFile(file, "hello");

    const items = await trashEntries([file], home);

    expect(items).toHaveLength(1);
    expect(items[0].trashed).toBe(join(trashDir, "a.txt"));
    expect(await exists(file)).toBe(false);

    await undoLast();

    expect(await exists(file)).toBe(true);
    expect(await exists(join(trashDir, "a.txt"))).toBe(false);
  });

  test("a name collision in the trash is still found and restored", async () => {
    const dir = await tempDir();
    const home = await tempDir();
    const trashDir = join(home, ".Trash");
    const file = join(dir, "a.txt");

    await mkdir(trashDir, { recursive: true });
    // A pre-existing entry that shares the base name, so the move has to append
    // " 2" to the one being trashed.
    await writeFile(join(trashDir, "a.txt"), "pre-existing");
    await writeFile(file, "hello");

    const items = await trashEntries([file], home);

    expect(items).toHaveLength(1);
    expect(items[0].trashed).toBe(join(trashDir, "a.txt 2"));

    await undoLast();

    expect(await exists(file)).toBe(true);
    // The pre-existing entry stays in the Trash untouched.
    expect(await exists(join(trashDir, "a.txt"))).toBe(true);
    expect(await exists(join(trashDir, "a.txt 2"))).toBe(false);
  });

  test("undoLast on an empty stack returns reason empty", async () => {
    expect(await undoLast()).toEqual({ undone: false, reason: "empty" });
  });

  test("undoing a copy that is already gone succeeds", async () => {
    const dir = await tempDir();
    const original = join(dir, "a.txt");

    await writeFile(original, "hello");

    const [copy] = await duplicateEntries([original]);

    await rm(copy, { recursive: true, force: true });

    const result = await undoLast();

    expect(result.undone).toBe(true);
    expect(await exists(original)).toBe(true);
  });
});
