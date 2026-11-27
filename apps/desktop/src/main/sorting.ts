import { app } from "electron";
import { promises as fs } from "node:fs";
import { join } from "node:path";
import { defaultSortOrder, isDefaultSortOrder, isSortOrder } from "../shared/sorting";
import type { SortOrder } from "../shared/sorting";

/** One order per folder, keyed by its path. */
type StoredOrders = Record<string, SortOrder>;

function storePath(): string {
  return join(app.getPath("userData"), "sorting.json");
}

let cached: StoredOrders | null = null;

async function load(): Promise<StoredOrders> {
  if (cached !== null) {
    return cached;
  }

  try {
    const parsed: unknown = JSON.parse(await fs.readFile(storePath(), "utf8"));

    if (typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)) {
      cached = Object.fromEntries(
        Object.entries(parsed).filter(([, order]) => isSortOrder(order)),
      ) as StoredOrders;

      return cached;
    }
  } catch {
    // First run, or an unreadable file: every folder starts at the default.
  }

  cached = {};
  return cached;
}

/** Folders the user never sorted are not stored at all. */
export async function readSortOrder(path: string): Promise<SortOrder> {
  return (await load())[path] ?? defaultSortOrder;
}

export async function setSortOrder(path: string, order: SortOrder): Promise<void> {
  if (!isSortOrder(order)) {
    return;
  }

  const orders = await load();
  const next = { ...orders };

  if (isDefaultSortOrder(order)) {
    delete next[path];
  } else {
    next[path] = order;
  }

  cached = next;

  try {
    await fs.writeFile(storePath(), `${JSON.stringify(next, null, 2)}\n`);
  } catch {
    // Keep the in-memory order; the next write may succeed.
  }
}
