import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import { displayPath, formatSize, renameSelectionEnd } from "./format";

const multipliers: Record<string, number> = {
  byte: 1,
  bytes: 1,
  KB: 1e3,
  MB: 1e6,
  GB: 1e9,
  TB: 1e12,
};

function parsed(text: string): { amount: number; unit: string; bytes: number } {
  const match = /^(\d+(?:\.\d)?) (bytes?|KB|MB|GB|TB)$/.exec(text);

  if (match === null) {
    throw new Error(`"${text}" is not a size`);
  }

  const amount = Number(match[1]);
  const unit = match[2] as string;

  return { amount, unit, bytes: amount * (multipliers[unit] as number) };
}

// Sizes cluster around the unit boundaries, where the rounding used to go wrong.
const size = fc.oneof(
  fc.nat(2_000_000),
  // Terabytes are the last unit, so past 999 of them the number just grows.
  fc.integer({ min: 0, max: 999_000_000_000_000 }),
  fc
    .tuple(fc.constantFrom(1e3, 1e6, 1e9, 1e12), fc.integer({ min: -600, max: 600 }))
    .map(([unit, delta]) => Math.max(unit + Math.round((delta * unit) / 1e6), 0)),
);

describe("format properties", () => {
  // ff9c090: "Polish rename field width and file size rounding".
  test("a size never reads as 1000 of a unit: it moves up to the next one", () => {
    fc.assert(
      fc.property(size, (bytes) => {
        const { amount, unit } = parsed(formatSize(bytes));

        expect(amount).toBeLessThan(1000);
        expect(unit === "byte").toBe(bytes === 1);
      }),
      { numRuns: 2000 },
    );
  });

  test("a bigger file never reads as smaller, and the reading stays within rounding of the size", () => {
    fc.assert(
      fc.property(size, size, (a, b) => {
        const [small, large] = a <= b ? [a, b] : [b, a];
        const shown = parsed(formatSize(small as number));

        expect(shown.bytes).toBeLessThanOrEqual(parsed(formatSize(large as number)).bytes);
        // One decimal below ten of a unit, whole numbers above: at most 5% off.
        expect(Math.abs(shown.bytes - (small as number))).toBeLessThanOrEqual(
          Math.max((small as number) * 0.05, 0),
        );
      }),
      { numRuns: 2000 },
    );
  });

  // 8b8887f: rename selects the name and leaves the extension alone.
  test("rename selects the whole name of a folder and stops before a file's extension", () => {
    fc.assert(
      fc.property(fc.string({ minLength: 1, maxLength: 20 }), (name) => {
        expect(renameSelectionEnd(name, "directory")).toBe(name.length);

        const end = renameSelectionEnd(name, "file");
        const rest = name.slice(end);

        expect(end).toBeGreaterThan(0);
        expect(end).toBeLessThanOrEqual(name.length);
        // What is left unselected is nothing, or one extension with no dot inside it.
        expect(rest === "" || /^\.[^.]*$/.test(rest)).toBe(true);
      }),
    );
  });

  test("the footer shortens exactly the paths inside the home folder", () => {
    const segment = fc.string({ minLength: 1, maxLength: 6 }).filter((text) => !text.includes("/"));
    const path = fc
      .array(segment, { minLength: 1, maxLength: 4 })
      .map((parts) => `/${parts.join("/")}`);

    fc.assert(
      fc.property(path, path, (home, other) => {
        expect(displayPath(home, home)).toBe("~");
        expect(displayPath(`${home}${other}`, home)).toBe(`~${other}`);
        // A sibling that merely starts with the same letters is not inside home.
        expect(displayPath(`${home}x`, home)).toBe(`${home}x`);
        expect(displayPath(other, null)).toBe(other);
      }),
    );
  });
});
