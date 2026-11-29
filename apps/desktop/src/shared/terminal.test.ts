import { describe, expect, test } from "bun:test";
import { clampTerminalSize } from "./terminal";

describe("clampTerminalSize", () => {
  test("keeps a size that is already in range", () => {
    expect(clampTerminalSize(80, 24)).toEqual({ cols: 80, rows: 24 });
  });

  test("keeps every dimension at least one cell", () => {
    expect(clampTerminalSize(0, -5)).toEqual({ cols: 1, rows: 1 });
  });

  test("caps a size a window cannot show", () => {
    expect(clampTerminalSize(9999, 9999)).toEqual({ cols: 500, rows: 300 });
  });

  test("rounds a fractional size down to whole cells", () => {
    expect(clampTerminalSize(80.9, 24.4)).toEqual({ cols: 80, rows: 24 });
  });

  test("falls back to one cell when a dimension is not a number", () => {
    expect(clampTerminalSize(Number.NaN, Number.NaN)).toEqual({ cols: 1, rows: 1 });
  });

  test("caps an infinite dimension", () => {
    expect(clampTerminalSize(Number.POSITIVE_INFINITY, Number.POSITIVE_INFINITY)).toEqual({
      cols: 500,
      rows: 300,
    });
  });
});
