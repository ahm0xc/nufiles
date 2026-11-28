import { describe, expect, test } from "bun:test";
import { parseByteRange } from "./previewProtocol";

describe("parseByteRange", () => {
  const size = 1000;

  test("returns null without a range header", () => {
    expect(parseByteRange(null, size)).toBeNull();
  });

  test("reads an open-ended range", () => {
    expect(parseByteRange("bytes=0-", size)).toEqual({ start: 0, end: 999 });
    expect(parseByteRange("bytes=200-", size)).toEqual({ start: 200, end: 999 });
  });

  test("reads a bounded range", () => {
    expect(parseByteRange("bytes=0-99", size)).toEqual({ start: 0, end: 99 });
    expect(parseByteRange("bytes=10-10", size)).toEqual({ start: 10, end: 10 });
  });

  test("clamps an end past the file", () => {
    expect(parseByteRange("bytes=900-5000", size)).toEqual({ start: 900, end: 999 });
  });

  test("reads a suffix range", () => {
    expect(parseByteRange("bytes=-100", size)).toEqual({ start: 900, end: 999 });
    expect(parseByteRange("bytes=-5000", size)).toEqual({ start: 0, end: 999 });
  });

  test("rejects ranges it cannot satisfy", () => {
    expect(parseByteRange("bytes=1000-", size)).toBeNull();
    expect(parseByteRange("bytes=500-100", size)).toBeNull();
    expect(parseByteRange("bytes=-0", size)).toBeNull();
    expect(parseByteRange("bytes=-", size)).toBeNull();
    expect(parseByteRange("items=0-10", size)).toBeNull();
    expect(parseByteRange("bytes=0-", 0)).toBeNull();
  });
});
