import { describe, expect, test } from "bun:test";
import { foldForTypeAhead, typeAheadAppend, typeAheadBackspace } from "./typeAhead";
import type { TypeAheadState } from "./typeAhead";

function session(prefix: string, at = 1000): TypeAheadState {
  return { prefix, at };
}

describe("foldForTypeAhead", () => {
  test("ignores case and accents", () => {
    expect(foldForTypeAhead("PERSONAL")).toBe("personal");
    expect(foldForTypeAhead("Écran")).toBe("ecran");
  });
});

describe("typeAheadAppend", () => {
  test("focuses the first entry that starts with the typed letter", () => {
    const outcome = typeAheadAppend(null, "p", ["Documents", "Personal", "Projects"], -1, 1000);

    expect(outcome.index).toBe(1);
    expect(outcome.state.prefix).toBe("p");
  });

  test("builds a prefix from rapid keystrokes", () => {
    const first = typeAheadAppend(null, "p", ["Documents", "Personal", "Projects"], -1, 1000);
    const second = typeAheadAppend(
      first.state,
      "e",
      ["Documents", "Personal", "Projects"],
      1,
      1100,
    );

    expect(second.index).toBe(1);
    expect(second.state.prefix).toBe("pe");
  });

  test("is case-insensitive, so Shift+letter still matches", () => {
    const outcome = typeAheadAppend(null, "P", ["Documents", "personal"], -1, 1000);

    expect(outcome.index).toBe(1);
  });

  test("matches names with spaces", () => {
    const outcome = typeAheadAppend(session("my "), "n", ["my notes", "Photos"], -1, 1100);

    expect(outcome.index).toBe(0);
    expect(outcome.state.prefix).toBe("my n");
  });

  test("folds accents so plain letters match accented names", () => {
    const outcome = typeAheadAppend(session("ec"), "r", ["École", "Écran"], -1, 1100);

    expect(outcome.index).toBe(1);
  });

  test("keeps the active entry while the prefix still matches it", () => {
    const outcome = typeAheadAppend(session("p"), "e", ["apple", "pear", "peach"], 1, 1100);

    expect(outcome.index).toBe(1);
  });

  test("searches after the active entry and wraps around the list", () => {
    const outcome = typeAheadAppend(session("p"), "h", ["Photos", "zebra"], 1, 1100);

    expect(outcome.index).toBe(0);
  });

  test("a repeated letter cycles through the entries that start with it", () => {
    const second = typeAheadAppend(session("a"), "a", ["alpha", "apricot", "banana"], 0, 1100);

    expect(second.index).toBe(1);
    expect(second.state.prefix).toBe("a");

    const third = typeAheadAppend(second.state, "a", ["alpha", "apricot", "banana"], 1, 1200);

    expect(third.index).toBe(0);
  });

  test("a name that really starts with the repeated letters wins over cycling", () => {
    const outcome = typeAheadAppend(session("a"), "a", ["aa tools", "apple"], 1, 1100);

    expect(outcome.index).toBe(0);
    expect(outcome.state.prefix).toBe("aa");
  });

  test("does not cycle for two different letters", () => {
    const outcome = typeAheadAppend(session("x"), "y", ["apple", "banana"], 1, 1100);

    expect(outcome.index).toBeNull();
    expect(outcome.state.prefix).toBe("xy");
  });

  test("starts a new search after a pause", () => {
    const outcome = typeAheadAppend(session("a", 1000), "b", ["apple", "banana"], 0, 1801);

    expect(outcome.index).toBe(1);
    expect(outcome.state.prefix).toBe("b");
  });

  test("extends the search at the timeout boundary", () => {
    const outcome = typeAheadAppend(session("a", 1000), "b", ["apple", "banana"], 0, 1800);

    expect(outcome.index).toBeNull();
    expect(outcome.state.prefix).toBe("ab");
  });

  test("keeps the typed prefix when nothing matches yet", () => {
    const outcome = typeAheadAppend(null, "z", ["apple"], -1, 1000);

    expect(outcome.index).toBeNull();
    expect(outcome.state.prefix).toBe("z");
  });

  test("has nothing to focus in an empty folder", () => {
    const outcome = typeAheadAppend(null, "a", [], -1, 1000);

    expect(outcome.index).toBeNull();
    expect(outcome.state.prefix).toBe("a");
  });
});

describe("typeAheadBackspace", () => {
  test("removes the last character and re-resolves the match", () => {
    const outcome = typeAheadBackspace(session("pro"), ["Personal", "Projects", "report"], 1, 1100);

    expect(outcome?.index).toBe(1);
    expect(outcome?.state.prefix).toBe("pr");
  });

  test("re-filters from the top when the shortened prefix no longer matches the active entry", () => {
    const outcome = typeAheadBackspace(session("rep"), ["report", "zebra"], 1, 1100);

    expect(outcome?.index).toBe(0);
    expect(outcome?.state.prefix).toBe("re");
  });

  test("clears the search when the last character is removed", () => {
    const outcome = typeAheadBackspace(session("p"), ["Personal"], 0, 1100);

    expect(outcome).not.toBeNull();
    expect(outcome?.index).toBeNull();
    expect(outcome?.state.prefix).toBe("");
  });

  test("ignores Backspace without an active search", () => {
    expect(typeAheadBackspace(null, ["Personal"], 0, 1100)).toBeNull();
    expect(typeAheadBackspace(session(""), ["Personal"], 0, 1100)).toBeNull();
  });

  test("ignores Backspace after the search timed out", () => {
    expect(typeAheadBackspace(session("pe", 1000), ["Personal"], 0, 1801)).toBeNull();
  });
});
