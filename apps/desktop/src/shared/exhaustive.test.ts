import { describe, expect, test } from "bun:test";
import { columnKeys, isColumns, toggleColumn } from "./columns";
import type { Columns } from "./columns";
import { defaultSortOrder, isSortOrder, nextSortOrder } from "./sorting";
import type { SortKey, SortOrder } from "./sorting";

/**
 * These domains are finite, so every case is enumerated: within them the
 * claims are proven, not sampled.
 */

const sortKeys: SortKey[] = ["name", "size", "modified", "created", "kind"];
const orders: SortOrder[] = sortKeys.flatMap((key) => [
  { key, direction: "ascending" as const },
  { key, direction: "descending" as const },
]);

describe("finite domains, exhaustively", () => {
  test("from all 10 orders, clicking any of the 5 headings reaches the default within three clicks", () => {
    for (const start of orders) {
      for (const key of sortKeys) {
        const first = nextSortOrder(start, key);
        const second = nextSortOrder(first, key);
        const third = nextSortOrder(second, key);

        expect([first, second, third].every(isSortOrder)).toBe(true);
        expect([first, second, third]).toContainEqual(defaultSortOrder);
        // The first click on another heading always sorts by it, ascending.
        expect(first).toEqual(
          start.key === key
            ? start.direction === "ascending"
              ? { key, direction: "descending" }
              : defaultSortOrder
            : { key, direction: "ascending" },
        );
      }
    }
  });

  test("across all 16 column sets and 5 toggles, the name column stays on and a toggle undoes itself", () => {
    for (let mask = 0; mask < 16; mask += 1) {
      const columns: Columns = {
        name: true,
        size: mask % 2 === 1,
        modified: (mask >> 1) % 2 === 1,
        created: (mask >> 2) % 2 === 1,
        kind: (mask >> 3) % 2 === 1,
      };

      for (const key of columnKeys) {
        const toggled = toggleColumn(columns, key);

        expect(isColumns(toggled)).toBe(true);
        expect(toggled.name).toBe(true);
        expect(toggleColumn(toggled, key)).toEqual(columns);

        for (const other of columnKeys) {
          expect(toggled[other] === columns[other]).toBe(other !== key || key === "name");
        }
      }
    }
  });
});
