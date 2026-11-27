/** The columns the list can show, in heading order. */
export const columnKeys = ["name", "size", "modified", "created", "kind"] as const;

export type ColumnKey = (typeof columnKeys)[number];

/** Which columns the list shows. The name column is always on. */
export type Columns = Record<ColumnKey, boolean>;

export const defaultColumns: Columns = {
  name: true,
  size: true,
  modified: false,
  created: true,
  kind: true,
};

export function isColumns(value: unknown): value is Columns {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return false;
  }

  const record = value as Record<string, unknown>;

  return record["name"] === true && columnKeys.every((key) => typeof record[key] === "boolean");
}

/** Flips one column, leaving the name column alone. */
export function toggleColumn(columns: Columns, key: ColumnKey): Columns {
  return key === "name" ? columns : { ...columns, [key]: !columns[key] };
}
