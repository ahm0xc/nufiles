import { describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import { isAbsolute, resolve } from "node:path";
import { expandPath, splitCompletionInput } from "./pathCompletion";
import { parseByteRange } from "./previewProtocol";
import { fileShortcutFor } from "./shortcuts";

const digits = fc.oneof(
  fc.constant(""),
  fc.nat(5000).map(String),
  fc.constantFrom("0", "007", "9".repeat(30)),
);
const rangeHeader = fc.oneof(
  fc.tuple(digits, digits).map(([start, end]) => `bytes=${start}-${end}`),
  fc.string({ maxLength: 16 }),
  fc.constantFrom("bytes=0-0,5-9", " bytes=1-2 ", "bytes=-0", "bytes=5-2", "items=0-1"),
);

describe("main process properties", () => {
  // aa07219: "Serve preview files with byte-range support so video and audio can seek".
  test("a parsed range always names bytes that exist in the file", () => {
    fc.assert(
      fc.property(
        fc.option(rangeHeader, { nil: null }),
        fc.integer({ min: -5, max: 6000 }),
        (header, size) => {
          const range = parseByteRange(header, size);

          if (range === null) {
            return;
          }

          expect(Number.isInteger(range.start) && Number.isInteger(range.end)).toBe(true);
          expect(range.start).toBeGreaterThanOrEqual(0);
          expect(range.end).toBeGreaterThanOrEqual(range.start);
          expect(range.end).toBeLessThan(size);
        },
      ),
      { numRuns: 2000 },
    );
  });

  test("a well-formed range inside the file is served as asked", () => {
    fc.assert(
      fc.property(fc.integer({ min: 1, max: 6000 }), fc.nat(), fc.nat(), (size, a, b) => {
        const start = a % size;
        const end = start + (b % (size - start));

        expect(parseByteRange(`bytes=${start}-${end}`, size)).toEqual({ start, end });
        expect(parseByteRange(`bytes=${start}-`, size)).toEqual({ start, end: size - 1 });
        // Asking past the end is trimmed to the end, not refused.
        expect(parseByteRange(`bytes=${start}-${size + b}`, size)).toEqual({
          start,
          end: size - 1,
        });
        expect(parseByteRange(`bytes=-${end - start + 1}`, size)).toEqual({
          start: size - (end - start + 1),
          end: size - 1,
        });
      }),
    );
  });

  // c103869: "Resolve ~, relative, and absolute paths".
  const segment = fc.constantFrom("a", "b", "Documents", ".config", "..", ".", "~", "x y");
  const typed = fc
    .tuple(
      fc.constantFrom("", "/", "~/", "~", "./", "../"),
      fc.array(segment, { maxLength: 4 }),
      fc.boolean(),
    )
    .map(
      ([lead, parts, slash]) => `${lead}${parts.join("/")}${slash && parts.length > 0 ? "/" : ""}`,
    );
  const folder = fc
    .array(fc.constantFrom("u", "v", "w"), { maxLength: 3 })
    .map((parts) => `/${parts.join("/")}`);

  test("typed text always expands to an absolute path, and ~ is the home folder", () => {
    fc.assert(
      fc.property(typed, folder, folder, (text, base, home) => {
        const expanded = expandPath(text, base, home);

        expect(isAbsolute(expanded)).toBe(true);
        expect(expandPath(`  ${text}  `, base, home)).toBe(expanded);

        if (text === "~" || text.startsWith("~/")) {
          expect(
            expanded === home ||
              expanded.startsWith(home === "/" ? "/" : `${home}/`) ||
              text.includes(".."),
          ).toBe(true);
        }
      }),
    );
  });

  test("the folder read plus the prefix typed is the path that was typed", () => {
    fc.assert(
      fc.property(typed, folder, folder, (text, base, home) => {
        const { directory, prefix } = splitCompletionInput(text, base, home);

        expect(isAbsolute(directory)).toBe(true);
        expect(prefix.includes("/")).toBe(false);
        expect(resolve(directory, prefix)).toBe(
          prefix === "" ? directory : expandPath(text, base, home),
        );

        if (prefix === "") {
          expect(directory).toBe(expandPath(text, base, home));
        }
      }),
    );
  });

  // 5ea3ad6, 64a9341, 82d0f9f: ⌘C/⌘X/⌘V/⌘Z are claimed, and ⌘⌥V by its physical key.
  const input = fc.record({
    type: fc.constantFrom("keyDown", "keyUp", "rawKeyDown"),
    key: fc.oneof(
      fc.constantFrom(
        "c",
        "C",
        "v",
        "V",
        "x",
        "z",
        "√",
        "constructor",
        "__proto__",
        "toString",
        "Enter",
      ),
      fc.string({ maxLength: 3 }),
    ),
    code: fc.option(fc.constantFrom("KeyV", "KeyC", "KeyZ", "Enter"), { nil: undefined }),
    meta: fc.boolean(),
    control: fc.boolean(),
    alt: fc.boolean(),
    shift: fc.boolean(),
    isAutoRepeat: fc.boolean(),
  });

  test("a keystroke is claimed only as one of the five file shortcuts, and only for plain ⌘ or ⌘⌥", () => {
    fc.assert(
      fc.property(
        input,
        fc.constantFrom<NodeJS.Platform>("darwin", "linux", "win32"),
        (event, platform) => {
          const shortcut = fileShortcutFor(event, platform);

          expect([null, "copy", "cut", "paste", "paste-move", "undo"]).toContain(shortcut);

          if (shortcut === null) {
            return;
          }

          expect(platform).toBe("darwin");
          expect(event.type).toBe("keyDown");
          expect(event.meta && !event.control && !event.shift && !event.isAutoRepeat).toBe(true);
          // Option held means move-paste and nothing else.
          expect(shortcut === "paste-move").toBe(event.alt);
        },
      ),
      { numRuns: 3000 },
    );
  });

  test("⌘⌥V is a move whatever character the layout makes of Option-V", () => {
    fc.assert(
      fc.property(fc.string({ maxLength: 2 }), (key) => {
        expect(
          fileShortcutFor(
            {
              type: "keyDown",
              key,
              code: "KeyV",
              meta: true,
              control: false,
              alt: true,
              shift: false,
              isAutoRepeat: false,
            },
            "darwin",
          ),
        ).toBe("paste-move");
      }),
    );
  });
});
