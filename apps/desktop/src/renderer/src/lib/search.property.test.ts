import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import { scoreName } from "../../../shared/search";
import type { MatchScore, SearchBatch, SearchHit } from "../../../shared/search";
import { compareHits, emptySearch, matchRange, mergeHits, searchReducer } from "./search";
import type { SearchAction } from "./search";

const names = ["a", "ab", "abc", "Report.pdf", "report", "b"];

const hit: fc.Arbitrary<SearchHit> = fc
  .record({
    name: fc.constantFrom(...names),
    folder: fc.constantFrom("", "x/", "y/", "x/y/"),
    score: fc.constantFrom<MatchScore>(0, 1, 2),
  })
  .map(({ name, folder, score }) => ({
    name,
    path: `/root/${folder}${name}`,
    relativePath: `${folder}${name}`,
    kind: "file" as const,
    sizeBytes: 1,
    modifiedAtMs: 0,
    createdAtMs: 0,
    score,
  }));

/** One walk never reports the same path twice. */
const hits = fc.uniqueArray(hit, { selector: (item) => item.path, maxLength: 20 });

describe("search palette properties", () => {
  // 9dc77b0: "Rank search results".
  test("however a walk's hits are split into batches, the list ends up the same", () => {
    fc.assert(
      fc.property(hits, fc.nat(), fc.integer({ min: 1, max: 25 }), (all, cut, limit) => {
        const at = all.length === 0 ? 0 : cut % (all.length + 1);
        const split = mergeHits(mergeHits([], all.slice(0, at), limit), all.slice(at), limit);
        const whole = all.toSorted(compareHits).slice(0, limit);

        expect(split).toEqual(whole);
        expect(split.length).toBeLessThanOrEqual(limit);
        expect(new Set(split.map((item) => item.path)).size).toBe(split.length);
      }),
    );
  });

  test("a better match is never listed below a worse one", () => {
    fc.assert(
      fc.property(hits, (all) => {
        const scores = mergeHits([], all).map((item) => item.score);

        expect(scores).toEqual(scores.toSorted((a, b) => a - b));
      }),
    );
  });

  // 28378c1: "a window never shows results from a query it left".
  test("a batch for another query never changes what the palette shows", () => {
    const query = fc.constantFrom("", "a", "ab", " ab ", "b");
    const batch: fc.Arbitrary<SearchBatch> = fc.record({
      root: fc.constant("/root"),
      query: fc.constantFrom("a", "ab", "b"),
      hits,
      done: fc.boolean(),
      truncated: fc.boolean(),
    });
    const action: fc.Arbitrary<SearchAction> = fc.oneof(
      query.map((next) => ({ type: "query" as const, query: next })),
      batch.map((next) => ({ type: "batch" as const, batch: next })),
    );

    fc.assert(
      fc.property(fc.array(action, { maxLength: 20 }), (actions) => {
        let state = emptySearch;

        for (const next of actions) {
          const before = state;

          state = searchReducer(state, next);

          if (next.type === "batch" && next.batch.query !== before.query.trim()) {
            expect(state).toBe(before);
          }

          // Idle means no query, and an idle palette lists nothing.
          expect(state.phase === "idle").toBe(state.query.trim() === "");

          if (state.phase === "idle") {
            expect(state.hits).toEqual([]);
          }

          // Every row shown came from a batch for the query now in the field.
          if (next.type === "query" && next.query.trim() !== before.query.trim()) {
            expect(state.hits).toEqual([]);
            expect(state.truncated).toBe(false);
          }
        }
      }),
      { numRuns: 300 },
    );
  });

  test("the marked part of a name is the query, wherever a name matches", () => {
    fc.assert(
      fc.property(fc.string({ maxLength: 12 }), fc.string({ maxLength: 4 }), (name, query) => {
        const range = matchRange(name, query);

        if (range === null) {
          // No mark means no match, unless folding changed the name's length.
          expect(scoreName(name, query) === null || name.toLowerCase().length !== name.length).toBe(
            true,
          );
          return;
        }

        expect(scoreName(name, query)).not.toBeNull();
        expect(name.slice(range.start, range.end).toLowerCase()).toBe(query.trim().toLowerCase());
      }),
      { numRuns: 1000 },
    );
  });
});
