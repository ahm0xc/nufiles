import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import { listPadding, overscan, rowHeight, scrollTopToReveal, visibleRange } from "./listWindow";

const rowCount = fc.integer({ min: 0, max: 50_000 });
const scrollTop = fc.double({ min: -500, max: 2_000_000, noNaN: true });
const viewportHeight = fc.double({ min: 0, max: 3000, noNaN: true });

describe("list window properties", () => {
  test("the drawn range is inside the list and never leaves out a row that is in view", () => {
    fc.assert(
      fc.property(scrollTop, viewportHeight, rowCount, (top, height, count) => {
        const { start, end } = visibleRange(top, height, count);

        expect(start).toBeGreaterThanOrEqual(0);
        expect(end).toBeGreaterThanOrEqual(start);
        expect(end).toBeLessThanOrEqual(count);

        // What the browser shows once it has clamped the offset to the content.
        const content = count * rowHeight + 2 * listPadding;
        const shownTop = Math.min(Math.max(top, 0), Math.max(content - height, 0));
        const firstInView = Math.floor((shownTop - listPadding) / rowHeight);
        const lastInView = Math.ceil((shownTop + height - listPadding) / rowHeight) - 1;

        for (const index of [firstInView, lastInView]) {
          if (index >= 0 && index < count && height > 0) {
            expect(index).toBeGreaterThanOrEqual(start);
            expect(index).toBeLessThan(end);
          }
        }
      }),
    );
  });

  test("the range is bounded by the viewport, however long the folder is", () => {
    fc.assert(
      fc.property(scrollTop, viewportHeight, rowCount, (top, height, count) => {
        const { start, end } = visibleRange(top, height, count);

        expect(end - start).toBeLessThanOrEqual(Math.ceil(height / rowHeight) + 2 * overscan + 2);
      }),
    );
  });

  test("revealing a row puts all of it in view, and a second reveal moves nothing", () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 1, max: 50_000 }),
        fc.nat(),
        fc.double({ min: 0, max: 2_000_000, noNaN: true }),
        fc.double({ min: rowHeight + 2 * listPadding, max: 3000, noNaN: true }),
        (count, seed, top, height) => {
          const index = seed % count;
          const revealed = scrollTopToReveal(index, count, top, height);
          const rowTop = listPadding + index * rowHeight;

          expect(revealed).toBeGreaterThanOrEqual(0);
          expect(rowTop).toBeGreaterThanOrEqual(revealed);
          expect(rowTop + rowHeight).toBeLessThanOrEqual(revealed + height + 1e-6);
          expect(scrollTopToReveal(index, count, revealed, height)).toBe(revealed);
          // It was drawn too: the range for that offset holds the row.
          expect(visibleRange(revealed, height, count).start).toBeLessThanOrEqual(index);
          expect(visibleRange(revealed, height, count).end).toBeGreaterThan(index);
        },
      ),
    );
  });

  test("a row already in view leaves the scroll where the user put it", () => {
    fc.assert(
      fc.property(
        fc.integer({ min: 3, max: 50_000 }),
        fc.nat(),
        fc.double({ min: 0, max: 400, noNaN: true }),
        (count, seed, slack) => {
          const index = 1 + (seed % (count - 2));
          const height = rowHeight + 400;
          const top = Math.max(listPadding + index * rowHeight - Math.min(slack, 399), 0);

          expect(scrollTopToReveal(index, count, top, height)).toBe(top);
        },
      ),
    );
  });

  test("a row that is not in the list never moves the scroll", () => {
    fc.assert(
      fc.property(rowCount, scrollTop, viewportHeight, (count, top, height) => {
        expect(scrollTopToReveal(-1, count, top, height)).toBe(top);
        expect(scrollTopToReveal(count, count, top, height)).toBe(top);
      }),
    );
  });
});
