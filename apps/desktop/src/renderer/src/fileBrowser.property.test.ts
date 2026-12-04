import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import type { DirectoryListing, FileEntry } from "../../shared/files";
import { defaultSortOrder } from "../../shared/sorting";
import type { BrowserAction, BrowserState } from "./fileBrowser";
import { fileBrowserReducer, PARENT_ROW_PATH, selectionAfterRemoval } from "./fileBrowser";

const folder = "/folder";
const pool = ["a", "b", "c", "d", "e", "f", "g", "h"];

function entryOf(name: string): FileEntry {
  return {
    name,
    path: `${folder}/${name}`,
    kind: "file",
    sizeBytes: 1,
    modifiedAtMs: 0,
    createdAtMs: 0,
  };
}

const listing: fc.Arbitrary<DirectoryListing> = fc
  .subarray(pool)
  .map((names) => ({ path: folder, sort: defaultSortOrder, entries: names.map(entryOf) }));

/** Any row a click or key could name, including ones a refresh just removed. */
const rowPath = fc.constantFrom(PARENT_ROW_PATH, ...pool.map((name) => `${folder}/${name}`));

const action: fc.Arbitrary<BrowserAction> = fc.oneof(
  rowPath.map((path) => ({ type: "select" as const, path })),
  rowPath.map((path) => ({ type: "toggle" as const, path })),
  fc.record({ type: fc.constant("extend" as const), path: rowPath, parentVisible: fc.boolean() }),
  listing.map((next) => ({
    type: "changed" as const,
    result: { ok: true as const, listing: next },
  })),
  fc.record({
    type: fc.constant("loaded" as const),
    listing,
    select: fc.option(rowPath, { nil: null }),
  }),
  fc.constant({ type: "startRename" as const }),
  fc.constant({ type: "cancelRename" as const }),
  fc.constant({ type: "clearSelection" as const }),
  fc.string({ maxLength: 4 }).map((value) => ({ type: "draft" as const, value })),
  fc.constant({
    type: "sort" as const,
    path: folder,
    order: { key: "name" as const, direction: "descending" as const },
  }),
);

/** What every state the list can be in has to satisfy. */
function checkInvariants(state: BrowserState): void {
  if (state.phase !== "browsing" && state.phase !== "renaming") {
    return;
  }

  const { paths, activePath } = state.selection;
  const visible = new Set([PARENT_ROW_PATH, ...state.listing.entries.map((item) => item.path)]);

  // No row is selected twice, and no selected row is missing from the list.
  expect(new Set(paths).size).toBe(paths.length);
  expect(paths.filter((path) => !visible.has(path))).toEqual([]);

  // The active row is one of the selected rows, and exists whenever any does.
  if (activePath === null) {
    expect(paths).toEqual([]);
  } else {
    expect(paths).toContain(activePath);
  }

  if (state.phase === "renaming") {
    // Exactly the row being renamed is selected, and it is still in the list.
    expect(paths).toEqual([state.entry.path]);
    expect(visible.has(state.entry.path)).toBe(true);
  }
}

describe("file browser properties", () => {
  // 5ea3ad6, c1d8f3d, 869e36d: selection survives clicks, ranges and refreshes.
  test("no sequence of actions leaves a selection pointing at rows that are not there", () => {
    fc.assert(
      fc.property(listing, fc.array(action, { maxLength: 30 }), (first, actions) => {
        let state = fileBrowserReducer(
          { phase: "loading", path: folder },
          { type: "loaded", listing: first, select: null },
        );

        checkInvariants(state);

        for (const next of actions) {
          state = fileBrowserReducer(state, next);
          checkInvariants(state);
        }
      }),
      { numRuns: 500 },
    );
  });

  // 3451cc6: "Select the nearest row after trashing entries".
  test("after a removal the selection lands on a row that is still there, whenever one is", () => {
    fc.assert(
      fc.property(fc.subarray(pool), fc.subarray(pool), (names, removedNames) => {
        const entries = names.map(entryOf);
        const removed = removedNames.map((item) => `${folder}/${item}`);
        const survivors = entries.filter((item) => !removed.includes(item.path));
        const anyRemoved = entries.some((item) => removed.includes(item.path));
        const next = selectionAfterRemoval(entries, removed);

        if (!anyRemoved || survivors.length === 0) {
          expect(next).toBeNull();
          return;
        }

        expect(survivors.map((item) => item.path)).toContain(next as string);
      }),
    );
  });

  test("the row after the removed block is preferred, then the row before it", () => {
    fc.assert(
      fc.property(
        fc.subarray(pool, { minLength: 1 }),
        fc.nat(),
        fc.nat(),
        (names, from, length) => {
          const entries = names.map(entryOf);
          const start = from % entries.length;
          const end = Math.min(start + 1 + (length % entries.length), entries.length);
          const removed = entries.slice(start, end).map((item) => item.path);
          const expected = entries[end]?.path ?? entries[start - 1]?.path ?? null;

          expect(selectionAfterRemoval(entries, removed)).toBe(expected);
        },
      ),
    );
  });

  test("removing a very large selection does not overflow the stack", () => {
    const entries = Array.from({ length: 200_000 }, (_, index) => entryOf(`file-${index}`));
    const removed = entries.slice(0, 199_999).map((item) => item.path);

    expect(selectionAfterRemoval(entries, removed)).toBe(`${folder}/file-199999`);
  });
});
