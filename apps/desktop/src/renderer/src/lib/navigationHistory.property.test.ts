import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import {
  canGoBack,
  canGoForward,
  emptyHistory,
  historyTarget,
  pushHistory,
} from "./navigationHistory";
import type { NavigationHistory } from "./navigationHistory";

type Step = { kind: "visit"; path: string } | { kind: "travel"; delta: -1 | 1 };

const step: fc.Arbitrary<Step> = fc.oneof(
  fc.constantFrom("/a", "/b", "/c", "/d").map((path) => ({ kind: "visit" as const, path })),
  fc.constantFrom(-1 as const, 1 as const).map((delta) => ({ kind: "travel" as const, delta })),
);

/** What the app does with a step: ⌘[ and ⌘] move the index, a visit records. */
function apply(history: NavigationHistory, next: Step): NavigationHistory {
  if (next.kind === "visit") {
    return pushHistory(history, next.path);
  }

  return historyTarget(history, next.delta) === null
    ? history
    : { ...history, index: history.index + next.delta };
}

describe("navigation history properties", () => {
  // 8540f82: back and forward, dropping forward entries on a new visit.
  test("the history behaves like a browser's, checked against a plain model", () => {
    fc.assert(
      fc.property(fc.array(step, { maxLength: 40 }), (steps) => {
        let history = emptyHistory;
        // The model: everything behind the current folder, and everything ahead.
        const back: string[] = [];
        let forward: string[] = [];
        let current: string | null = null;

        for (const next of steps) {
          history = apply(history, next);

          if (next.kind === "visit") {
            if (next.path !== current) {
              if (current !== null) {
                back.push(current);
              }

              current = next.path;
              forward = [];
            }
          } else if (next.delta === -1 && back.length > 0) {
            forward.unshift(current as string);
            current = back.pop() as string;
          } else if (next.delta === 1 && forward.length > 0) {
            back.push(current as string);
            current = forward.shift() as string;
          }

          expect(history.paths).toEqual(current === null ? [] : [...back, current, ...forward]);
          expect(history.index).toBe(back.length - (current === null ? 1 : 0));
          expect(canGoBack(history)).toBe(back.length > 0);
          expect(canGoForward(history)).toBe(forward.length > 0);
          expect(historyTarget(history, 0)).toBe(current);

          // The same folder is never recorded twice in a row.
          for (let index = 1; index < history.paths.length; index += 1) {
            expect(history.paths[index]).not.toBe(history.paths[index - 1]);
          }
        }
      }),
      { numRuns: 500 },
    );
  });
});
