import { describe, expect, test } from "bun:test";
import { moveFavorite } from "./favorites";
import type { Favorite } from "./favorites";

function favorites(...paths: string[]): Favorite[] {
  return paths.map((path) => ({ kind: "folder", label: path, path }));
}

function order(list: Favorite[]): string[] {
  return list.map((favorite) => favorite.path);
}

describe("moveFavorite", () => {
  const list = favorites("a", "b", "c", "d");

  test("moves a row up, landing in front of the target index", () => {
    expect(order(moveFavorite(list, "d", 0))).toEqual(["d", "a", "b", "c"]);
    expect(order(moveFavorite(list, "c", 1))).toEqual(["a", "c", "b", "d"]);
  });

  test("moves a row down, landing in front of the target index", () => {
    expect(order(moveFavorite(list, "a", 3))).toEqual(["b", "c", "a", "d"]);
    expect(order(moveFavorite(list, "a", 4))).toEqual(["b", "c", "d", "a"]);
  });

  test("keeps the list when the row is dropped on itself", () => {
    expect(moveFavorite(list, "b", 1)).toBe(list);
    expect(moveFavorite(list, "b", 2)).toBe(list);
  });

  test("ignores a row that is no longer in the list", () => {
    expect(moveFavorite(list, "gone", 0)).toBe(list);
  });
});
