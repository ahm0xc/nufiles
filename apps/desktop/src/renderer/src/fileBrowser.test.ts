import { describe, expect, test } from "bun:test";
import type { FileEntry } from "../../shared/files";
import { selectionAfterRemoval } from "./fileBrowser";

function entries(...names: string[]): FileEntry[] {
  return names.map((name) => ({
    name,
    path: `/tmp/${name}`,
    kind: "file",
    sizeBytes: 1,
    modifiedAtMs: 0,
  }));
}

function path(name: string): string {
  return `/tmp/${name}`;
}

describe("selectionAfterRemoval", () => {
  const listing = entries("a.txt", "b.txt", "c.txt", "d.txt");

  test("selects the next entry after a removed middle entry", () => {
    expect(selectionAfterRemoval(listing, [path("c.txt")])).toBe(path("d.txt"));
  });

  test("selects the previous entry after a removed last entry", () => {
    expect(selectionAfterRemoval(listing, [path("d.txt")])).toBe(path("c.txt"));
  });

  test("selects the next entry after a removed first entry", () => {
    expect(selectionAfterRemoval(listing, [path("a.txt")])).toBe(path("b.txt"));
  });

  test("selects the entry after a removed contiguous range", () => {
    expect(selectionAfterRemoval(listing, [path("b.txt"), path("c.txt")])).toBe(path("d.txt"));
  });

  test("selects the entry before a removed contiguous range at the end", () => {
    expect(selectionAfterRemoval(listing, [path("c.txt"), path("d.txt")])).toBe(path("b.txt"));
  });

  test("selects the entry after the last removed entry in a non-contiguous selection", () => {
    expect(selectionAfterRemoval(listing, [path("a.txt"), path("c.txt")])).toBe(path("d.txt"));
  });

  test("selects nothing when every entry is removed", () => {
    expect(
      selectionAfterRemoval(
        listing,
        listing.map((entry) => entry.path),
      ),
    ).toBeNull();
  });

  test("selects nothing when no entry matches", () => {
    expect(selectionAfterRemoval(listing, [])).toBeNull();
  });
});
