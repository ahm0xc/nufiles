import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import {
  foldForTypeAhead,
  typeAheadAppend,
  typeAheadBackspace,
  typeAheadTimeoutMs,
} from "./typeAhead";
import type { TypeAheadState } from "./typeAhead";

const character = fc.constantFrom("a", "A", "b", "é", "E", "p", "1", ".", "́", "ß");
const name = fc.array(character, { minLength: 1, maxLength: 5 }).map((parts) => parts.join(""));
const names = fc.array(name, { maxLength: 12 });

type Key = { kind: "type"; key: string; wait: number } | { kind: "backspace"; wait: number };

const key: fc.Arbitrary<Key> = fc.oneof(
  fc.record({ kind: fc.constant("type" as const), key: character, wait: fc.nat(1200) }),
  fc.record({ kind: fc.constant("backspace" as const), wait: fc.nat(1200) }),
);

describe("type-ahead properties", () => {
  // 0fde14f: type-ahead with a session timeout, cycling and Backspace.
  test("whatever is typed, the row it lands on exists and starts with the search", () => {
    fc.assert(
      fc.property(
        names,
        fc.array(key, { maxLength: 15 }),
        fc.integer({ min: -1, max: 12 }),
        (list, keys, start) => {
          let state: TypeAheadState | null = null;
          let active = start < list.length ? start : -1;
          let now = 0;

          for (const next of keys) {
            now += next.wait;

            const outcome =
              next.kind === "type"
                ? typeAheadAppend(state, next.key, list, active, now)
                : typeAheadBackspace(state, list, active, now);

            if (outcome === null) {
              // Backspace only has nothing to do when no search is running.
              expect(next.kind).toBe("backspace");
              expect(
                state === null || now - state.at > typeAheadTimeoutMs || state.prefix === "",
              ).toBe(true);
              continue;
            }

            expect(outcome.state.at).toBe(now);

            if (outcome.index !== null) {
              const folded = foldForTypeAhead(outcome.state.prefix);

              expect(outcome.index).toBeGreaterThanOrEqual(0);
              expect(outcome.index).toBeLessThan(list.length);
              // A search that folds to nothing matches nothing, not everything.
              expect(folded).not.toBe("");
              expect(foldForTypeAhead(list[outcome.index] as string).startsWith(folded)).toBe(true);
              active = outcome.index;
            }

            state = outcome.state;
          }
        },
      ),
      { numRuns: 1000 },
    );
  });

  test("a longer search stays on the active row while that row still matches", () => {
    fc.assert(
      fc.property(names, fc.nat(), character, character, (list, seed, first, second) => {
        fc.pre(list.length > 0);

        const active = seed % list.length;
        const prefix = first + second;

        fc.pre(foldForTypeAhead(first) !== "");
        fc.pre(foldForTypeAhead(list[active] as string).startsWith(foldForTypeAhead(prefix)));

        const outcome = typeAheadAppend({ prefix: first, at: 0 }, second, list, active, 1);

        expect(outcome.index).toBe(active);
      }),
    );
  });

  test("a pause longer than the timeout starts a new search from the key just typed", () => {
    fc.assert(
      fc.property(
        names,
        name,
        character,
        fc.integer({ min: 1, max: 5000 }),
        (list, earlier, typed, late) => {
          const outcome = typeAheadAppend(
            { prefix: earlier, at: 0 },
            typed,
            list,
            -1,
            typeAheadTimeoutMs + late,
          );

          expect(outcome.state.prefix).toBe(typed);
        },
      ),
    );
  });
});
