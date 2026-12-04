import { afterAll, beforeEach, describe, expect, mock, test } from "bun:test";
import * as fc from "fast-check";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { undoLast } from "./undo";

// `files.ts` reaches Electron through `./sorting`; nothing here reads a sort order.
mock.module("./sorting", () => ({
  readSortOrder: () => Promise.resolve({ key: "name", direction: "ascending" }),
  setSortOrder: () => Promise.resolve(),
}));

const { createFolder, duplicateEntries, pasteInto, renameEntry, setClipboard, trashEntries } =
  await import("./files");

const roots: string[] = [];

async function tempDir(): Promise<string> {
  const dir = await mkdtemp(join(tmpdir(), "nufiles-undo-property-"));

  roots.push(dir);

  return dir;
}

/** Every path under `directory` with what it holds, so two trees can be compared. */
async function snapshot(directory: string, prefix = ""): Promise<string[]> {
  const lines: string[] = [];

  for (const dirent of (await readdir(directory, { withFileTypes: true })).toSorted((a, b) =>
    a.name < b.name ? -1 : 1,
  )) {
    const relativePath = `${prefix}${dirent.name}`;

    if (dirent.isDirectory()) {
      lines.push(
        `${relativePath}/`,
        ...(await snapshot(join(directory, dirent.name), `${relativePath}/`)),
      );
    } else {
      lines.push(`${relativePath}=${await readFile(join(directory, dirent.name), "utf8")}`);
    }
  }

  return lines;
}

type Operation =
  | { kind: "rename"; pick: number; name: string }
  | { kind: "duplicate"; picks: number[] }
  | { kind: "trash"; picks: number[] }
  | { kind: "new-folder" }
  | { kind: "paste"; picks: number[]; cut: boolean; move: boolean; into: number };

const picks = fc.array(fc.nat(20), { minLength: 1, maxLength: 3 });

const operation: fc.Arbitrary<Operation> = fc.oneof(
  fc.record({
    kind: fc.constant("rename" as const),
    pick: fc.nat(20),
    name: fc.constantFrom("a.txt", "b.txt", "renamed", "A.TXT", "New Folder", "x copy.txt"),
  }),
  fc.record({ kind: fc.constant("duplicate" as const), picks }),
  fc.record({ kind: fc.constant("trash" as const), picks }),
  fc.constant({ kind: "new-folder" as const }),
  fc.record({
    kind: fc.constant("paste" as const),
    picks,
    cut: fc.boolean(),
    move: fc.boolean(),
    into: fc.nat(20),
  }),
);

beforeEach(async () => {
  while ((await undoLast()).undone) {
    // Drain steps an earlier test left behind.
  }
});

afterAll(async () => {
  await Promise.all(roots.map((root) => rm(root, { recursive: true, force: true })));
});

describe("undo properties", () => {
  // 6af3de3, 64a9341: "Every mutation in the main process now records how to
  // reverse it, so undo never has to guess".
  test("undoing everything that was done puts the folder back exactly as it was", async () => {
    await fc.assert(
      fc.asyncProperty(fc.array(operation, { maxLength: 8 }), async (operations) => {
        const home = await tempDir();
        const work = join(home, "work");

        await mkdir(join(home, ".Trash"));
        await mkdir(join(work, "docs", "inner"), { recursive: true });
        await mkdir(join(work, "empty"));
        await writeFile(join(work, "a.txt"), "a");
        await writeFile(join(work, "b.txt"), "b");
        await writeFile(join(work, "docs", "c.txt"), "c");
        await writeFile(join(work, "docs", "inner", "d.txt"), "d");

        const before = await snapshot(work);
        const names = async (): Promise<string[]> => (await readdir(work)).toSorted();
        const chosen = (all: string[], indexes: number[]): string[] => [
          ...new Set(indexes.map((index) => join(work, all[index % all.length] as string))),
        ];

        for (const next of operations) {
          const all = await names();

          if (all.length === 0 && next.kind !== "new-folder") {
            continue;
          }

          // An operation the app refuses (a name that is taken, a folder pasted
          // into itself) must leave nothing half-recorded behind.
          try {
            switch (next.kind) {
              case "rename":
                await renameEntry(join(work, all[next.pick % all.length] as string), next.name);
                break;
              case "duplicate":
                await duplicateEntries(chosen(all, next.picks));
                break;
              case "trash":
                await trashEntries(chosen(all, next.picks), home);
                break;
              case "new-folder":
                await createFolder(work);
                break;
              case "paste":
                setClipboard(chosen(all, next.picks), next.cut ? "cut" : "copy");
                await pasteInto(
                  next.into % 2 === 0 ? work : join(work, all[next.into % all.length] as string),
                  next.move,
                );
                break;
            }
          } catch {
            // Refused or failed part-way: whatever did happen was recorded.
          }
        }

        for (;;) {
          const result = await undoLast();

          if (!result.undone) {
            // Nothing else touched the folder, so no step may fail to reverse.
            expect(result).toEqual({ undone: false, reason: "empty" });
            break;
          }
        }

        expect(await snapshot(work)).toEqual(before);
        expect(await readdir(join(home, ".Trash"))).toEqual([]);
      }),
      { numRuns: 150 },
    );
  });

  test("a rename that only changes the case of a name can be undone", async () => {
    const dir = await tempDir();

    await writeFile(join(dir, "notes.txt"), "n");

    // Only a case-insensitive volume, the macOS default, can show the bug.
    const insensitive =
      (await readdir(dir)).length === 1 &&
      (await readFile(join(dir, "NOTES.TXT"), "utf8").catch(() => null)) === "n";

    await renameEntry(join(dir, "notes.txt"), "Notes.TXT");
    expect(await readdir(dir)).toEqual(["Notes.TXT"]);

    const result = await undoLast();

    expect(result.undone).toBe(true);
    expect(await readdir(dir)).toEqual(["notes.txt"]);
    expect(insensitive || process.platform !== "darwin").toBe(true);
  });

  test("renaming an item to the name it already has records nothing to undo", async () => {
    const dir = await tempDir();

    await writeFile(join(dir, "same.txt"), "s");
    await renameEntry(join(dir, "same.txt"), " same.txt ");

    expect(await undoLast()).toEqual({ undone: false, reason: "empty" });
  });
});
