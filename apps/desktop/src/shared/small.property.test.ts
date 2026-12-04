import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import { columnKeys, isColumns, toggleColumn } from "./columns";
import type { Columns } from "./columns";
import { moveFavorite } from "./favorites";
import type { Favorite } from "./favorites";
import { volumeLocations } from "./locations";
import { scoreName } from "./search";
import { clampTerminalSize } from "./terminal";
import { thumbnailIdentity } from "./thumbnails";

const columns: fc.Arbitrary<Columns> = fc.record({
  name: fc.constant(true),
  size: fc.boolean(),
  modified: fc.boolean(),
  created: fc.boolean(),
  kind: fc.boolean(),
});

const favorites: fc.Arbitrary<Favorite[]> = fc
  .uniqueArray(fc.constantFrom("a", "b", "c", "d", "e", "f"), { maxLength: 6 })
  .map((names) => names.map((name) => ({ kind: "folder", label: name, path: `/${name}` })));

describe("shared properties", () => {
  // d762c79: "The name column is always on".
  test("no run of toggles hides the name column, and toggling twice changes nothing", () => {
    fc.assert(
      fc.property(
        columns,
        fc.array(fc.constantFrom(...columnKeys), { maxLength: 12 }),
        (start, keys) => {
          let current = start;

          for (const key of keys) {
            current = toggleColumn(current, key);
            expect(current.name).toBe(true);
            expect(isColumns(current)).toBe(true);
            expect(toggleColumn(toggleColumn(current, key), key)).toEqual(current);
          }
        },
      ),
    );
  });

  // 7f14b79: "reorder them by drag".
  test("moving a favorite keeps every favorite once and the others in their order", () => {
    fc.assert(
      fc.property(
        favorites,
        fc.constantFrom("a", "b", "c", "d", "e", "f"),
        fc.integer({ min: -2, max: 9 }),
        (list, name, toIndex) => {
          const path = `/${name}`;
          const moved = moveFavorite(list, path, toIndex);
          const others = (items: Favorite[]): string[] =>
            items.map((item) => item.path).filter((item) => item !== path);

          expect(moved.map((item) => item.path).toSorted()).toEqual(
            list.map((item) => item.path).toSorted(),
          );
          expect(others(moved)).toEqual(others(list));

          const from = list.findIndex((item) => item.path === path);

          if (from !== -1) {
            // It lands in front of the row that sat at `toIndex` before the move.
            const before = list
              .slice(0, Math.min(Math.max(toIndex, 0), list.length))
              .filter((item) => item.path !== path);

            expect(moved.findIndex((item) => item.path === path)).toBe(before.length);
          }
        },
      ),
    );
  });

  // aa07219: mounted volumes in the sidebar.
  test("only visible folders become locations, each once, in label order", () => {
    const entry = fc.record({
      name: fc.constantFrom("Backup", ".hidden", "USB", "Macintosh HD", "alpha", ".Trashes"),
      isDirectory: fc.boolean(),
    });

    fc.assert(
      fc.property(fc.uniqueArray(entry, { selector: (item) => item.name }), (entries) => {
        const locations = volumeLocations(entries);
        const expected = entries
          .filter((item) => item.isDirectory && !item.name.startsWith("."))
          .map((item) => item.name);

        expect(locations.map((item) => item.label).toSorted()).toEqual(expected.toSorted());

        for (const location of locations) {
          expect(location.path).toBe(`/Volumes/${location.label}`);
        }

        for (let index = 1; index < locations.length; index += 1) {
          expect(
            (locations[index - 1] as { label: string }).label.localeCompare(
              (locations[index] as { label: string }).label,
            ),
          ).toBeLessThanOrEqual(0);
        }
      }),
    );
  });

  // 8dfbd78, 18d846f: a terminal is always given a size a pty accepts.
  test("any number a layout can report becomes a whole terminal size within bounds", () => {
    const measured = fc.oneof(
      fc.double(),
      fc.integer(),
      fc.constantFrom(Number.NaN, Infinity, -Infinity, 0, -0),
    );

    fc.assert(
      fc.property(measured, measured, (cols, rows) => {
        const size = clampTerminalSize(cols, rows);

        expect(Number.isInteger(size.cols) && size.cols >= 1 && size.cols <= 500).toBe(true);
        expect(Number.isInteger(size.rows) && size.rows >= 1 && size.rows <= 300).toBe(true);
        expect(clampTerminalSize(size.cols, size.rows)).toEqual(size);
      }),
    );
  });

  // 9dc77b0: exact above prefix above substring.
  test("a score says exactly how the name contains the query", () => {
    fc.assert(
      fc.property(fc.string({ maxLength: 10 }), fc.string({ maxLength: 4 }), (name, query) => {
        const needle = query.trim().toLowerCase();
        const folded = name.toLowerCase();
        const score = scoreName(name, query);

        if (needle === "" || !folded.includes(needle)) {
          expect(score).toBeNull();
        } else {
          expect(score).toBe(folded === needle ? 0 : folded.startsWith(needle) ? 1 : 2);
        }

        expect(scoreName(name.toUpperCase(), query)).toBe(
          scoreName(name.toUpperCase(), ` ${query} `),
        );
      }),
    );
  });

  // 98b525d: a thumbnail is cached per file version, so two versions never share one.
  test("two different thumbnail requests never share a cache key", () => {
    const request = fc.record({
      path: fc.string({ maxLength: 8 }).filter((text) => !text.includes("\0")),
      mtimeMs: fc.nat(3),
      sizeBytes: fc.option(fc.nat(3), { nil: null }),
      edge: fc.constantFrom(28, 64),
    });

    fc.assert(
      fc.property(request, request, (a, b) => {
        expect(thumbnailIdentity(a) === thumbnailIdentity(b)).toBe(
          a.path === b.path &&
            a.mtimeMs === b.mtimeMs &&
            a.sizeBytes === b.sizeBytes &&
            a.edge === b.edge,
        );
      }),
    );
  });
});
