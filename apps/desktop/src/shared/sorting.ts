import { kindLabel } from "./files";
import type { DirectoryListing, FileEntry } from "./files";

export type SortKey = "name" | "size" | "modified" | "created" | "kind";

export type SortDirection = "ascending" | "descending";

export interface SortOrder {
  key: SortKey;
  direction: SortDirection;
}

/** Name with folders on top: what every folder shows until the user picks another order. */
export const defaultSortOrder: SortOrder = { key: "name", direction: "ascending" };

const sortKeys = new Set<string>(["name", "size", "modified", "created", "kind"]);

export function isSortOrder(value: unknown): value is SortOrder {
  if (typeof value !== "object" || value === null) {
    return false;
  }

  const { key, direction } = value as Record<string, unknown>;

  return (
    typeof key === "string" &&
    sortKeys.has(key) &&
    (direction === "ascending" || direction === "descending")
  );
}

export function isDefaultSortOrder(order: SortOrder): boolean {
  return order.key === defaultSortOrder.key && order.direction === defaultSortOrder.direction;
}

function compareNames(a: FileEntry, b: FileEntry): number {
  return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
}

function compareBy(a: FileEntry, b: FileEntry, key: SortKey): number {
  switch (key) {
    case "size":
      // Folders report no size, so they count as the smallest.
      return (a.sizeBytes ?? 0) - (b.sizeBytes ?? 0);

    case "modified":
      return a.modifiedAtMs - b.modifiedAtMs;

    case "created":
      return a.createdAtMs - b.createdAtMs;

    case "kind":
      return kindLabel(a).localeCompare(kindLabel(b), undefined, { sensitivity: "base" });

    case "name":
      return compareNames(a, b);
  }
}

/**
 * By name, folders stay above files whatever the direction. By anything else
 * the two kinds mix, and entries that tie fall back to their names.
 */
export function compareEntries(a: FileEntry, b: FileEntry, order: SortOrder): number {
  const flip = order.direction === "descending" ? -1 : 1;

  if (order.key === "name") {
    if (a.kind !== b.kind) {
      return a.kind === "directory" ? -1 : 1;
    }

    return flip * compareNames(a, b);
  }

  const primary = flip * compareBy(a, b, order.key);

  return primary === 0 ? compareNames(a, b) : primary;
}

export function sortEntries(entries: FileEntry[], order: SortOrder): FileEntry[] {
  return entries.toSorted((a, b) => compareEntries(a, b, order));
}

/** The listing re-ordered, with the order it is now in recorded on it. */
export function withSortOrder(listing: DirectoryListing, order: SortOrder): DirectoryListing {
  return { ...listing, sort: order, entries: sortEntries(listing.entries, order) };
}

/**
 * Clicking a column runs it ascending, then descending, then puts the folder
 * back on the default order, which forgets the sort it had.
 */
export function nextSortOrder(current: SortOrder, key: SortKey): SortOrder {
  if (current.key !== key) {
    return { key, direction: "ascending" };
  }

  return current.direction === "ascending" ? { key, direction: "descending" } : defaultSortOrder;
}
