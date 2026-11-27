import { app } from "electron";
import { promises as fs } from "node:fs";
import { join } from "node:path";
import { defaultColumns, isColumns } from "../shared/columns";
import type { Columns } from "../shared/columns";

function storePath(): string {
  return join(app.getPath("userData"), "columns.json");
}

let cached: Columns | null = null;

async function load(): Promise<Columns> {
  if (cached !== null) {
    return cached;
  }

  try {
    const parsed: unknown = JSON.parse(await fs.readFile(storePath(), "utf8"));

    if (isColumns(parsed)) {
      cached = parsed;
      return cached;
    }
  } catch {
    // First run, or an unreadable file: every column starts at its default.
  }

  cached = defaultColumns;
  return cached;
}

export function readColumns(): Promise<Columns> {
  return load();
}

export async function setColumns(columns: Columns): Promise<void> {
  if (!isColumns(columns)) {
    return;
  }

  cached = columns;

  try {
    await fs.writeFile(storePath(), `${JSON.stringify(columns, null, 2)}\n`);
  } catch {
    // Keep the in-memory columns; the next write may succeed.
  }
}
