import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import type { FileEntry } from "./files";
import { kindLabel } from "./files";
import {
  compareEntries,
  defaultSortOrder,
  isSortOrder,
  nextSortOrder,
  sortEntries,
} from "./sorting";
import type { SortKey, SortOrder } from "./sorting";

// Names that have tripped a lookup or a comparison before, plus arbitrary ones.
const name = fc.oneof(
  fc.constantFrom(
    "a.txt",
    "A.txt",
    "b.PNG",
    "b.png",
    "file10.md",
    "file9.md",
    "Tools.app",
    "notes.constructor",
    "notes.__proto__",
    "constructor",
    ".env",
    "noext",
    "é.txt",
    "e.txt",
  ),
  fc.string({ minLength: 1, maxLength: 12 }).filter((text) => !/[/\0]/.test(text)),
);

const entry: fc.Arbitrary<FileEntry> = fc
  .record({
    name,
    kind: fc.constantFrom("file" as const, "directory" as const),
    size: fc.nat(5),
    modified: fc.nat(5),
    created: fc.nat(5),
  })
  .map(({ name: entryName, kind, size, modified, created }) => ({
    name: entryName,
    path: `/folder/${entryName}`,
    kind,
    sizeBytes: kind === "directory" ? null : size,
    modifiedAtMs: modified,
    createdAtMs: created,
  }));

/** One folder's worth: no two entries share a name. */
const entries = fc.uniqueArray(entry, { selector: (item) => item.name, maxLength: 25 });

const sortKey = fc.constantFrom<SortKey>("name", "size", "modified", "created", "kind");

const order: fc.Arbitrary<SortOrder> = fc.record({
  key: sortKey,
  direction: fc.constantFrom("ascending" as const, "descending" as const),
});

describe("sorting properties", () => {
  // 698981c: any column sorts the folder, whatever the names in it are.
  test("the Kind column has a label for every name, so sorting by it cannot throw", () => {
    fc.assert(
      fc.property(entry, (item) => {
        expect(typeof kindLabel(item)).toBe("string");
        expect(kindLabel(item).length).toBeGreaterThan(0);
      }),
    );
  });

  test("the comparison is a consistent order: antisymmetric and transitive", () => {
    fc.assert(
      fc.property(entry, entry, entry, order, (a, b, c, by) => {
        // `+ 0` folds the -0 a flipped tie produces into 0.
        expect(Math.sign(compareEntries(a, b, by)) + 0).toBe(
          -Math.sign(compareEntries(b, a, by)) + 0,
        );

        if (compareEntries(a, b, by) <= 0 && compareEntries(b, c, by) <= 0) {
          expect(compareEntries(a, c, by)).toBeLessThanOrEqual(0);
        }
      }),
    );
  });

  test("sorting keeps every entry, puts each pair in order, and is the plain comparison sort", () => {
    fc.assert(
      fc.property(entries, order, (items, by) => {
        const sorted = sortEntries(items, by);

        expect(sorted).toHaveLength(items.length);
        expect(new Set(sorted)).toEqual(new Set(items));

        for (let index = 1; index < sorted.length; index += 1) {
          expect(
            compareEntries(sorted[index - 1] as FileEntry, sorted[index] as FileEntry, by),
          ).toBeLessThanOrEqual(0);
        }

        // The faster Kind path must agree with the comparator it replaces.
        expect(sorted).toEqual(items.toSorted((a, b) => compareEntries(a, b, by)));
        expect(sortEntries(sorted, by)).toEqual(sorted);
      }),
    );
  });

  test("by name, folders stay above files in either direction", () => {
    fc.assert(
      fc.property(
        entries,
        fc.constantFrom("ascending" as const, "descending" as const),
        (items, direction) => {
          const kinds = sortEntries(items, { key: "name", direction }).map((item) => item.kind);

          expect(kinds.lastIndexOf("directory")).toBeLessThan(
            kinds.includes("file") ? kinds.indexOf("file") : kinds.length,
          );
        },
      ),
    );
  });

  test("clicking one heading always comes back to the default order within three clicks", () => {
    fc.assert(
      fc.property(order, sortKey, (current, key) => {
        const first = nextSortOrder(current, key);
        const second = nextSortOrder(first, key);
        const third = nextSortOrder(second, key);

        for (const step of [first, second, third]) {
          expect(isSortOrder(step)).toBe(true);
        }

        expect([first, second, third]).toContainEqual(defaultSortOrder);
      }),
    );
  });
});
