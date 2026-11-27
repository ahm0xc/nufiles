import { describe, expect, test } from "bun:test";
import type { DirectoryListing, FileEntry } from "./files";
import {
  compareEntries,
  defaultSortOrder,
  isDefaultSortOrder,
  isSortOrder,
  nextSortOrder,
  sortEntries,
  withSortOrder,
} from "./sorting";
import type { SortOrder } from "./sorting";

function entry(name: string, extra: Partial<FileEntry> = {}): FileEntry {
  return {
    name,
    path: `/tmp/${name}`,
    kind: "file",
    sizeBytes: 100,
    modifiedAtMs: 1_000,
    createdAtMs: 1_000,
    ...extra,
  };
}

function folder(name: string, extra: Partial<FileEntry> = {}): FileEntry {
  return entry(name, { kind: "directory", sizeBytes: null, ...extra });
}

function names(entries: FileEntry[], order: SortOrder): string[] {
  return sortEntries(entries, order).map((item) => item.name);
}

describe("defaultSortOrder", () => {
  test("sorts by name with folders above files", () => {
    const entries = [entry("a.txt"), folder("Zebra"), entry("b.txt"), folder("apple")];

    expect(names(entries, defaultSortOrder)).toEqual(["apple", "Zebra", "a.txt", "b.txt"]);
  });

  test("orders names naturally and ignoring case", () => {
    const entries = [entry("file10.txt"), entry("File2.txt"), entry("file1.txt")];

    expect(names(entries, defaultSortOrder)).toEqual(["file1.txt", "File2.txt", "file10.txt"]);
  });

  test("keeps folders on top when the direction is reversed", () => {
    const entries = [entry("a.txt"), folder("Zebra"), entry("b.txt"), folder("apple")];
    const order: SortOrder = { key: "name", direction: "descending" };

    expect(names(entries, order)).toEqual(["Zebra", "apple", "b.txt", "a.txt"]);
  });
});

describe("sorting by another key", () => {
  const entries = [
    folder("folder-new", { modifiedAtMs: 5_000, createdAtMs: 5_000 }),
    entry("small-old.txt", { sizeBytes: 10, modifiedAtMs: 1_000, createdAtMs: 3_000 }),
    entry("large-new.txt", { sizeBytes: 900, modifiedAtMs: 9_000, createdAtMs: 1_000 }),
  ];

  test("mixes folders and files by size", () => {
    expect(names(entries, { key: "size", direction: "ascending" })).toEqual([
      "folder-new",
      "small-old.txt",
      "large-new.txt",
    ]);
    expect(names(entries, { key: "size", direction: "descending" })).toEqual([
      "large-new.txt",
      "small-old.txt",
      "folder-new",
    ]);
  });

  test("mixes folders and files by date modified", () => {
    expect(names(entries, { key: "modified", direction: "ascending" })).toEqual([
      "small-old.txt",
      "folder-new",
      "large-new.txt",
    ]);
  });

  test("mixes folders and files by date created", () => {
    expect(names(entries, { key: "created", direction: "descending" })).toEqual([
      "folder-new",
      "small-old.txt",
      "large-new.txt",
    ]);
  });

  test("groups entries of the same kind together", () => {
    const mixed = [
      entry("photo.png"),
      folder("Projects"),
      entry("notes.md"),
      entry("archive.zip"),
      entry("notes.txt"),
    ];

    expect(names(mixed, { key: "kind", direction: "ascending" })).toEqual([
      "Projects",
      "notes.md",
      "photo.png",
      "notes.txt",
      "archive.zip",
    ]);
  });

  test("breaks ties with the name, whatever the direction", () => {
    const tied = [entry("c.txt"), entry("a.txt"), entry("b.txt")];

    expect(names(tied, { key: "size", direction: "descending" })).toEqual([
      "a.txt",
      "b.txt",
      "c.txt",
    ]);
  });

  test("does not depend on the order the entries arrive in", () => {
    const order: SortOrder = { key: "modified", direction: "descending" };
    const reversed = entries.toReversed();

    expect(names(entries, order)).toEqual(names(reversed, order));
  });
});

describe("compareEntries", () => {
  test("reports zero for entries that tie", () => {
    expect(compareEntries(entry("a.txt"), entry("a.txt"), defaultSortOrder)).toBe(0);
  });
});

describe("nextSortOrder", () => {
  test("starts a new column ascending", () => {
    expect(nextSortOrder({ key: "name", direction: "descending" }, "modified")).toEqual({
      key: "modified",
      direction: "ascending",
    });
  });

  test("runs the same column ascending, then descending", () => {
    const ascending = nextSortOrder(defaultSortOrder, "name");

    expect(ascending).toEqual({ key: "name", direction: "descending" });
  });

  test("a third click on the same column puts the folder back on the default order", () => {
    const descending: SortOrder = { key: "size", direction: "descending" };

    expect(nextSortOrder(descending, "size")).toBe(defaultSortOrder);
  });

  test("resets the name column to the default as well", () => {
    expect(nextSortOrder({ key: "name", direction: "descending" }, "name")).toBe(defaultSortOrder);
  });

  test("cycles through all three states without drifting", () => {
    let order = defaultSortOrder;

    order = nextSortOrder(order, "created");
    expect(order).toEqual({ key: "created", direction: "ascending" });

    order = nextSortOrder(order, "created");
    expect(order).toEqual({ key: "created", direction: "descending" });

    order = nextSortOrder(order, "created");
    expect(order).toBe(defaultSortOrder);

    order = nextSortOrder(order, "created");
    expect(order).toEqual({ key: "created", direction: "ascending" });
  });
});

describe("withSortOrder", () => {
  test("returns the listing in the new order with the order recorded", () => {
    const listing: DirectoryListing = {
      path: "/tmp",
      sort: defaultSortOrder,
      entries: [entry("a.txt"), entry("b.txt")],
    };
    const order: SortOrder = { key: "name", direction: "descending" };
    const sorted = withSortOrder(listing, order);

    expect(sorted.sort).toEqual(order);
    expect(sorted.entries.map((item) => item.name)).toEqual(["b.txt", "a.txt"]);
    expect(listing.entries.map((item) => item.name)).toEqual(["a.txt", "b.txt"]);
  });
});

describe("isSortOrder", () => {
  test("accepts every key and both directions", () => {
    expect(isSortOrder({ key: "created", direction: "descending" })).toBe(true);
    expect(isSortOrder(defaultSortOrder)).toBe(true);
  });

  test("rejects anything else", () => {
    expect(isSortOrder(null)).toBe(false);
    expect(isSortOrder({ key: "owner", direction: "ascending" })).toBe(false);
    expect(isSortOrder({ key: "name", direction: "sideways" })).toBe(false);
    expect(isSortOrder({ key: "name" })).toBe(false);
  });
});

describe("isDefaultSortOrder", () => {
  test("only the name ascending order is the default", () => {
    expect(isDefaultSortOrder(defaultSortOrder)).toBe(true);
    expect(isDefaultSortOrder({ key: "name", direction: "descending" })).toBe(false);
    expect(isDefaultSortOrder({ key: "kind", direction: "ascending" })).toBe(false);
  });
});
