import { describe, expect, test } from "bun:test";
import type { SearchBatch, SearchHit } from "../../../shared/search";
import { emptySearch, matchRange, mergeHits, searchReducer } from "./search";
import type { SearchView } from "./search";

function hit(name: string, score: SearchHit["score"] = 1, parent = "/root"): SearchHit {
  return {
    name,
    path: `${parent}/${name}`,
    kind: "file",
    sizeBytes: 0,
    modifiedAtMs: 0,
    createdAtMs: 0,
    relativePath: name,
    score,
  };
}

function batch(query: string, hits: SearchHit[], done = false, truncated = false): SearchBatch {
  return { root: "/root", query, hits, done, truncated };
}

function searching(query: string): SearchView {
  return searchReducer(emptySearch, { type: "query", query });
}

describe("searchReducer", () => {
  test("typing a query clears the old results and starts searching", () => {
    const before: SearchView = { ...searching("a"), hits: [hit("a.txt")], truncated: true };
    const after = searchReducer(before, { type: "query", query: "ab" });

    expect(after.phase).toBe("searching");
    expect(after.hits).toEqual([]);
    expect(after.truncated).toBe(false);
  });

  test("an empty query goes back to idle", () => {
    expect(searchReducer(searching("a"), { type: "query", query: "   " }).phase).toBe("idle");
  });

  test("whitespace alone does not throw the results away", () => {
    const before: SearchView = { ...searching("a"), hits: [hit("a.txt")] };
    const after = searchReducer(before, { type: "query", query: "a " });

    expect(after.hits).toHaveLength(1);
    expect(after.query).toBe("a ");
  });

  test("merges batches and drops duplicate paths", () => {
    const state = searchReducer(searching("t"), {
      type: "batch",
      batch: batch("t", [hit("zebra.ts"), hit("alpha.ts")]),
    });
    const after = searchReducer(state, {
      type: "batch",
      batch: batch("t", [hit("alpha.ts"), hit("middle.ts")]),
    });

    expect(after.hits.map((entry) => entry.name)).toEqual(["alpha.ts", "zebra.ts", "middle.ts"]);
  });

  test("puts an exact name above a prefix, and a prefix above a substring", () => {
    const merged = mergeHits(
      [],
      [hit("notes.ts", 2), hit("tsconfig.json", 1), hit("types.ts", 1), hit("ts", 0)],
    );

    expect(merged.map((entry) => entry.name)).toEqual([
      "ts",
      "types.ts",
      "tsconfig.json",
      "notes.ts",
    ]);
  });

  test("drops a batch from a query that has been left behind", () => {
    const state = searching("ab");
    const after = searchReducer(state, { type: "batch", batch: batch("a", [hit("a.txt")]) });

    expect(after).toBe(state);
  });

  test("a done batch moves to results and keeps truncation", () => {
    const state = searchReducer(searching("t"), {
      type: "batch",
      batch: batch("t", [hit("t.ts")], true, true),
    });

    expect(state.phase).toBe("results");
    expect(state.truncated).toBe(true);
  });

  test("an empty done batch still ends up in results", () => {
    const state = searchReducer(searching("zzz"), { type: "batch", batch: batch("zzz", [], true) });

    expect(state.phase).toBe("results");
    expect(state.hits).toEqual([]);
  });

  test("never shows more rows than the walk's limit", () => {
    const many = Array.from({ length: 5 }, (_, index) => hit(`f${index}.txt`));

    expect(mergeHits([], many, 3)).toHaveLength(3);
  });
});

describe("matchRange", () => {
  test("marks a match at the start, in the middle and at the end", () => {
    expect(matchRange("search.ts", "sea")).toEqual({ start: 0, end: 3 });
    expect(matchRange("typeAhead.ts", "ahead")).toEqual({ start: 4, end: 9 });
    expect(matchRange("search.ts", "ts")).toEqual({ start: 7, end: 9 });
  });

  test("matches regardless of case, keeping the name's own letters", () => {
    expect(matchRange("README.md", "readme")).toEqual({ start: 0, end: 6 });
  });

  test("has nothing to mark when the name does not match", () => {
    expect(matchRange("search.ts", "zzz")).toBeNull();
    expect(matchRange("search.ts", "  ")).toBeNull();
  });
});
