import { describe, expect, test } from "bun:test";
import { matchesName, scoreName } from "./search";

describe("scoreName", () => {
  test("scores the whole name first, then a prefix, then a substring", () => {
    expect(scoreName("search.ts", "search.ts")).toBe(0);
    expect(scoreName("search.ts", "sea")).toBe(1);
    expect(scoreName("typeAhead.ts", "ahead")).toBe(2);
  });

  test("ignores case on both sides", () => {
    expect(scoreName("README.md", "readme")).toBe(1);
    expect(scoreName("readme.md", "README")).toBe(1);
  });

  test("trims the query before matching", () => {
    expect(scoreName("search.ts", "  search  ")).toBe(1);
  });

  test("matches nothing for an empty query", () => {
    expect(scoreName("search.ts", "")).toBeNull();
    expect(scoreName("search.ts", "   ")).toBeNull();
  });

  test("matches nothing when the name does not contain the query", () => {
    expect(scoreName("search.ts", "zzz")).toBeNull();
  });
});

describe("matchesName", () => {
  test("is the same answer as scoring, as a yes or no", () => {
    expect(matchesName("Report.pdf", "port")).toBe(true);
    expect(matchesName("Report.pdf", "zzz")).toBe(false);
    expect(matchesName("Report.pdf", "")).toBe(false);
  });
});
