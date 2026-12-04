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

// One collator for every comparison: `localeCompare` with options builds a new
// one per call, which made sorting a big folder take hundreds of milliseconds.
const nameCollator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });
const kindCollator = new Intl.Collator(undefined, { sensitivity: "base" });

function compareNames(a: FileEntry, b: FileEntry): number {
  return nameCollator.compare(a.name, b.name);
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
      return kindCollator.compare(kindLabel(a), kindLabel(b));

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
  if (order.key !== "kind") {
    return entries.toSorted((a, b) => compareEntries(a, b, order));
  }

  // Kind labels are derived from the name, so each is worked out once and the
  // distinct labels are ranked once, instead of both on every comparison.
  const flip = order.direction === "descending" ? -1 : 1;
  const labels = entries.map(kindLabel);
  const rank = new Map<string, number>();
  let next = 0;
  let previous: string | undefined;

  for (const label of [...new Set(labels)].toSorted(kindCollator.compare)) {
    // Labels the collator calls equal ("PNG file", "png file") share a rank.
    if (previous !== undefined && kindCollator.compare(previous, label) !== 0) {
      next += 1;
    }

    rank.set(label, next);
    previous = label;
  }

  return entries
    .map((entry, index) => ({ entry, rank: rank.get(labels[index] as string) as number }))
    .toSorted((a, b) => flip * (a.rank - b.rank) || compareNames(a.entry, b.entry))
    .map((item) => item.entry);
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
