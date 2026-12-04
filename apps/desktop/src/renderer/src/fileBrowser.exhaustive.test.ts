import { describe, expect, test } from "bun:test";
import type { DirectoryListing, FileEntry } from "../../shared/files";
import { defaultSortOrder } from "../../shared/sorting";
import type { SortOrder } from "../../shared/sorting";
import type { BrowserAction, BrowserState } from "./fileBrowser";
import { fileBrowserReducer, PARENT_ROW_PATH } from "./fileBrowser";

/**
 * Not a sample: every state the reducer can reach for a folder of up to three
 * entries, under every action, is visited and checked. Within that bound the
 * selection invariants below are proven rather than tested.
 */

const folder = "/folder";
const names = ["a", "b", "c"];
const descending: SortOrder = { key: "name", direction: "descending" };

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

const listings: DirectoryListing[] = Array.from({ length: 2 ** names.length }, (_, mask) => ({
  path: folder,
  sort: defaultSortOrder,
  entries: names.filter((_name, bit) => (mask >> bit) % 2 === 1).map(entryOf),
}));

const rows = [PARENT_ROW_PATH, ...names.map((name) => `${folder}/${name}`)];

const actions: BrowserAction[] = [
  ...rows.flatMap((path): BrowserAction[] => [
    { type: "select", path },
    { type: "toggle", path },
    { type: "extend", path, parentVisible: true },
    { type: "extend", path, parentVisible: false },
  ]),
  ...listings.flatMap((listing): BrowserAction[] => [
    { type: "changed", result: { ok: true, listing } },
    ...[null, ...rows].map((select): BrowserAction => ({ type: "loaded", listing, select })),
  ]),
  {
    type: "changed",
    result: { ok: false, error: { code: "not-found", path: folder, message: "" } },
  },
  { type: "load", path: folder },
  { type: "startRename" },
  { type: "cancelRename" },
  { type: "clearSelection" },
  { type: "draft", value: "x" },
  { type: "renameFailed", message: "taken" },
  { type: "sort", path: folder, order: descending },
  { type: "sort", path: folder, order: defaultSortOrder },
];

function violation(state: BrowserState): string | null {
  if (state.phase !== "browsing" && state.phase !== "renaming") {
    return null;
  }

  const { paths, activePath } = state.selection;
  const visible = new Set([PARENT_ROW_PATH, ...state.listing.entries.map((entry) => entry.path)]);

  if (new Set(paths).size !== paths.length) {
    return "a row is selected twice";
  }

  if (paths.some((path) => !visible.has(path))) {
    return "a selected row is not in the list";
  }

  if (activePath === null ? paths.length > 0 : !paths.includes(activePath)) {
    return "the active row is not one of the selected rows";
  }

  if (
    state.phase === "renaming" &&
    (paths.length !== 1 || paths[0] !== state.entry.path || !visible.has(state.entry.path))
  ) {
    return "the row being renamed is not the one selected row";
  }

  return null;
}

describe("file browser, exhaustively", () => {
  test("every reachable state of a folder of up to three entries keeps the selection invariants", () => {
    const seen = new Set<string>();
    const queue: BrowserState[] = [{ phase: "loading", path: folder }];

    seen.add(JSON.stringify(queue[0]));

    for (let head = 0; head < queue.length; head += 1) {
      const state = queue[head] as BrowserState;

      for (const action of actions) {
        const next = fileBrowserReducer(state, action);
        const key = JSON.stringify(next);

        if (seen.has(key)) {
          continue;
        }

        const broken = violation(next);

        if (broken !== null) {
          throw new Error(`${broken}: ${JSON.stringify(action)} on ${JSON.stringify(state)}`);
        }

        seen.add(key);
        queue.push(next);
      }
    }

    // The search closed: there is no reachable state left unvisited.
    expect(queue.length).toBeGreaterThan(500);
  });
});
