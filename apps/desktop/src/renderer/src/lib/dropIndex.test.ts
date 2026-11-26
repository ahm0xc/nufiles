import { describe, expect, test } from "bun:test";
import { dropIndexAt } from "./dropIndex";
import type { RowBox } from "./dropIndex";

// Three 32px rows with a 2px gap between them, as in the sidebar.
const rows: RowBox[] = [
  { top: 0, height: 32 },
  { top: 34, height: 32 },
  { top: 68, height: 32 },
];

describe("dropIndexAt", () => {
  test("uses the midpoint of each row", () => {
    expect(dropIndexAt(rows, 0)).toBe(0);
    expect(dropIndexAt(rows, 15)).toBe(0);
    expect(dropIndexAt(rows, 17)).toBe(1);
    expect(dropIndexAt(rows, 49)).toBe(1);
    expect(dropIndexAt(rows, 51)).toBe(2);
  });

  test("resolves the gap between two rows to the slot between them", () => {
    expect(dropIndexAt(rows, 33)).toBe(1);
    expect(dropIndexAt(rows, 67)).toBe(2);
  });

  test("only reaches the end slot past the last row", () => {
    expect(dropIndexAt(rows, 83)).toBe(2);
    expect(dropIndexAt(rows, 84)).toBe(3);
    expect(dropIndexAt(rows, 400)).toBe(3);
  });

  test("handles an empty list", () => {
    expect(dropIndexAt([], 120)).toBe(0);
  });
});
