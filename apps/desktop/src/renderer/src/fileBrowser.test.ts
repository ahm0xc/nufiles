import { describe, expect, test } from "bun:test";
import type { DirectoryListing, FileEntry } from "../../shared/files";
import { defaultSortOrder } from "../../shared/sorting";
import type { BrowserState } from "./fileBrowser";
import { fileBrowserReducer, selectionAfterRemoval } from "./fileBrowser";

function entries(...names: string[]): FileEntry[] {
  return names.map((name) => ({
    name,
    path: `/tmp/${name}`,
    kind: "file",
    sizeBytes: 1,
    modifiedAtMs: 0,
    createdAtMs: 0,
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

describe("fileBrowserReducer changed", () => {
  const listing: DirectoryListing = {
    path: "/tmp",
    sort: defaultSortOrder,
    entries: entries("a.txt", "b.txt", "c.txt"),
  };
  const browsing: BrowserState = {
    phase: "browsing",
    listing,
    selection: { paths: [path("b.txt")], anchorPath: path("b.txt"), activePath: path("b.txt") },
  };

  test("replaces the listing and keeps a still-existing selection", () => {
    const next: DirectoryListing = {
      path: "/tmp",
      sort: defaultSortOrder,
      entries: [...entries("a.txt", "b.txt"), { ...entries("new.txt")[0], path: path("new.txt") }],
    };
    const state = fileBrowserReducer(browsing, {
      type: "changed",
      result: { ok: true, listing: next },
    });

    expect(state).toMatchObject({ phase: "browsing", listing: next });
    expect(state.phase === "browsing" && state.selection.activePath).toBe(path("b.txt"));
  });

  test("moves selection to the neighbour when the selected file is deleted externally", () => {
    const state = fileBrowserReducer(browsing, {
      type: "changed",
      result: {
        ok: true,
        listing: { path: "/tmp", sort: defaultSortOrder, entries: entries("a.txt", "c.txt") },
      },
    });

    expect(state.phase === "browsing" && state.selection.paths).toEqual([path("c.txt")]);
  });

  test("ignores updates for a different directory", () => {
    const state = fileBrowserReducer(browsing, {
      type: "changed",
      result: {
        ok: true,
        listing: { path: "/other", sort: defaultSortOrder, entries: entries("x.txt") },
      },
    });

    expect(state).toBe(browsing);
  });

  test("shows an error when the watched directory disappears", () => {
    const error = {
      code: "not-found" as const,
      path: "/tmp",
      message: "This folder no longer exists.",
    };
    const state = fileBrowserReducer(browsing, {
      type: "changed",
      result: { ok: false, error },
    });

    expect(state).toEqual({ phase: "error", path: "/tmp", error });
  });

  test("leaves rename mode when the renamed item disappears", () => {
    const renaming: BrowserState = {
      phase: "renaming",
      listing,
      selection: { paths: [path("b.txt")], anchorPath: path("b.txt"), activePath: path("b.txt") },
      entry: listing.entries[1],
      draft: "b",
      error: null,
    };
    const state = fileBrowserReducer(renaming, {
      type: "changed",
      result: {
        ok: true,
        listing: { path: "/tmp", sort: defaultSortOrder, entries: entries("a.txt", "c.txt") },
      },
    });

    expect(state.phase).toBe("browsing");
    expect(state.phase === "browsing" && state.selection.paths).toEqual([path("c.txt")]);
  });

  test("selects nothing when the fallback neighbour was removed too", () => {
    const last: BrowserState = {
      ...browsing,
      selection: { paths: [path("c.txt")], anchorPath: path("c.txt"), activePath: path("c.txt") },
    };
    const state = fileBrowserReducer(last, {
      type: "changed",
      result: { ok: true, listing: { path: "/tmp", sort: defaultSortOrder, entries: [] } },
    });

    expect(state.phase === "browsing" && state.selection).toEqual({
      paths: [],
      anchorPath: null,
      activePath: null,
    });
  });

  test("leaves rename mode without a stale selection when the neighbour is gone too", () => {
    const renaming: BrowserState = {
      phase: "renaming",
      listing,
      selection: { paths: [path("c.txt")], anchorPath: path("c.txt"), activePath: path("c.txt") },
      entry: listing.entries[2],
      draft: "c",
      error: null,
    };
    const state = fileBrowserReducer(renaming, {
      type: "changed",
      result: { ok: true, listing: { path: "/tmp", sort: defaultSortOrder, entries: [] } },
    });

    expect(state.phase).toBe("browsing");
    expect(state.phase === "browsing" && state.selection.paths).toEqual([]);
  });
});

describe("fileBrowserReducer sort", () => {
  const listing: DirectoryListing = {
    path: "/tmp",
    sort: defaultSortOrder,
    entries: entries("a.txt", "b.txt", "c.txt"),
  };
  const browsing: BrowserState = {
    phase: "browsing",
    listing,
    selection: { paths: [path("b.txt")], anchorPath: path("b.txt"), activePath: path("b.txt") },
  };

  test("re-orders the listing and records the new order", () => {
    const order = { key: "name", direction: "descending" } as const;
    const state = fileBrowserReducer(browsing, { type: "sort", path: "/tmp", order });

    expect(state.phase === "browsing" && state.listing.sort).toEqual(order);
    expect(state.phase === "browsing" && state.listing.entries.map((entry) => entry.name)).toEqual([
      "c.txt",
      "b.txt",
      "a.txt",
    ]);
  });

  test("keeps the selection while the rows move around", () => {
    const state = fileBrowserReducer(browsing, {
      type: "sort",
      path: "/tmp",
      order: { key: "name", direction: "descending" },
    });

    expect(state.phase === "browsing" && state.selection.paths).toEqual([path("b.txt")]);
  });

  test("does nothing before the listing arrives", () => {
    const loading: BrowserState = { phase: "loading", path: "/tmp" };
    const state = fileBrowserReducer(loading, {
      type: "sort",
      path: "/tmp",
      order: { key: "size", direction: "descending" },
    });

    expect(state).toBe(loading);
  });

  test("ignores a sort meant for a folder the user already left", () => {
    const state = fileBrowserReducer(browsing, {
      type: "sort",
      path: "/other",
      order: { key: "size", direction: "descending" },
    });

    expect(state).toBe(browsing);
  });
});

describe("fileBrowserReducer toggle", () => {
  const listing: DirectoryListing = {
    path: "/tmp",
    sort: defaultSortOrder,
    entries: entries("a.txt", "b.txt", "c.txt"),
  };
  const browsing: BrowserState = {
    phase: "browsing",
    listing,
    selection: { paths: [path("a.txt")], anchorPath: path("a.txt"), activePath: path("a.txt") },
  };

  test("adds an unselected entry to the selection", () => {
    const state = fileBrowserReducer(browsing, { type: "toggle", path: path("c.txt") });

    expect(state.phase === "browsing" && state.selection).toEqual({
      paths: [path("a.txt"), path("c.txt")],
      anchorPath: path("c.txt"),
      activePath: path("c.txt"),
    });
  });

  test("removes a selected entry from the selection", () => {
    const selected: BrowserState = {
      ...browsing,
      selection: {
        paths: [path("a.txt"), path("c.txt")],
        anchorPath: path("c.txt"),
        activePath: path("c.txt"),
      },
    };
    const state = fileBrowserReducer(selected, { type: "toggle", path: path("c.txt") });

    expect(state.phase === "browsing" && state.selection).toEqual({
      paths: [path("a.txt")],
      anchorPath: path("c.txt"),
      activePath: path("a.txt"),
    });
  });

  test("deselects the last entry down to an empty selection", () => {
    const state = fileBrowserReducer(browsing, { type: "toggle", path: path("a.txt") });

    expect(state.phase === "browsing" && state.selection).toEqual({
      paths: [],
      anchorPath: path("a.txt"),
      activePath: null,
    });
  });

  test("ignores an entry that is not in the listing", () => {
    const state = fileBrowserReducer(browsing, { type: "toggle", path: path("gone.txt") });

    expect(state).toBe(browsing);
  });
});
