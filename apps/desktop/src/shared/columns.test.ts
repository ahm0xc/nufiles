import { describe, expect, test } from "bun:test";
import { defaultColumns, isColumns, toggleColumn } from "./columns";

describe("defaultColumns", () => {
  test("hides date modified and shows the rest", () => {
    expect(defaultColumns).toEqual({
      name: true,
      size: true,
      modified: false,
      created: true,
      kind: true,
    });
  });

  test("is a valid column set", () => {
    expect(isColumns(defaultColumns)).toBe(true);
  });
});

describe("toggleColumn", () => {
  test("turns a hidden column back on", () => {
    expect(toggleColumn(defaultColumns, "modified").modified).toBe(true);
  });

  test("leaves every other column alone", () => {
    const next = toggleColumn(defaultColumns, "size");

    expect(next).toEqual({ ...defaultColumns, size: false });
    expect(defaultColumns.size).toBe(true);
  });

  test("never hides the name column", () => {
    expect(toggleColumn(defaultColumns, "name")).toBe(defaultColumns);
  });
});

describe("isColumns", () => {
  test("rejects a missing column", () => {
    const { kind: _kind, ...missing } = defaultColumns;

    expect(isColumns(missing)).toBe(false);
  });

  test("rejects a hidden name column", () => {
    expect(isColumns({ ...defaultColumns, name: false })).toBe(false);
  });

  test("rejects a non-boolean flag", () => {
    expect(isColumns({ ...defaultColumns, size: "yes" })).toBe(false);
  });

  test("rejects values that are not objects", () => {
    expect(isColumns(null)).toBe(false);
    expect(isColumns([])).toBe(false);
    expect(isColumns("columns")).toBe(false);
  });
});
