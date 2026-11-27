import { describe, expect, test } from "bun:test";
import {
  canGoBack,
  canGoForward,
  emptyHistory,
  historyTarget,
  pushHistory,
} from "./navigationHistory";

describe("navigation history", () => {
  test("records visits in order", () => {
    const history = pushHistory(pushHistory(pushHistory(emptyHistory, "/a"), "/a/b"), "/a/b/c");

    expect(history.paths).toEqual(["/a", "/a/b", "/a/b/c"]);
    expect(history.index).toBe(2);
    expect(canGoBack(history)).toBe(true);
    expect(canGoForward(history)).toBe(false);
  });

  test("ignores a repeat visit to the current path", () => {
    const history = pushHistory(pushHistory(emptyHistory, "/a"), "/a");

    expect(history.paths).toEqual(["/a"]);
    expect(history.index).toBe(0);
  });

  test("a new visit after going back drops the forward entries", () => {
    const history = { paths: ["/a", "/a/b", "/a/b/c"], index: 0 };
    const next = pushHistory(history, "/d");

    expect(next.paths).toEqual(["/a", "/d"]);
    expect(next.index).toBe(1);
    expect(canGoForward(next)).toBe(false);
  });

  test("steps back and forward within the entries", () => {
    const history = { paths: ["/a", "/a/b", "/a/b/c"], index: 2 };

    expect(historyTarget(history, -1)).toBe("/a/b");
    expect(historyTarget(history, -2)).toBe("/a");
    expect(historyTarget(history, 1)).toBe(null);
  });

  test("has nowhere to go while empty", () => {
    expect(canGoBack(emptyHistory)).toBe(false);
    expect(canGoForward(emptyHistory)).toBe(false);
    expect(historyTarget(emptyHistory, 1)).toBe(null);
  });
});
