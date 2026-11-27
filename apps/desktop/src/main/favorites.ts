import { app } from "electron";
import { promises as fs } from "node:fs";
import { basename, isAbsolute, join } from "node:path";
import { moveFavorite as reorder } from "../shared/favorites";
import type { AddFavoritesResult, Favorite, FavoriteKind } from "../shared/favorites";

const kinds = new Set<FavoriteKind>([
  "home",
  "documents",
  "downloads",
  "applications",
  "desktop",
  "movies",
  "folder",
]);

/** Shown until the user drags their own folders in or reorders the list. */
function defaults(): Favorite[] {
  return [
    { kind: "home", label: "Home", path: app.getPath("home") },
    { kind: "documents", label: "Documents", path: app.getPath("documents") },
    { kind: "downloads", label: "Downloads", path: app.getPath("downloads") },
    { kind: "applications", label: "Applications", path: "/Applications" },
    { kind: "desktop", label: "Desktop", path: app.getPath("desktop") },
    { kind: "movies", label: "Movies", path: app.getPath("videos") },
  ];
}

function isFavorite(value: unknown): value is Favorite {
  if (typeof value !== "object" || value === null) {
    return false;
  }

  const { kind, label, path } = value as Record<string, unknown>;

  return (
    typeof label === "string" &&
    typeof path === "string" &&
    typeof kind === "string" &&
    kinds.has(kind as FavoriteKind)
  );
}

function storePath(): string {
  return join(app.getPath("userData"), "favorites.json");
}

let cached: Favorite[] | null = null;

async function load(): Promise<Favorite[]> {
  if (cached !== null) {
    return cached;
  }

  try {
    const parsed: unknown = JSON.parse(await fs.readFile(storePath(), "utf8"));

    if (Array.isArray(parsed)) {
      const stored = parsed.filter(isFavorite);

      if (stored.length > 0) {
        cached = stored;
        return stored;
      }
    }
  } catch {
    // First run, or an unreadable file: start from the system folders.
  }

  cached = defaults();
  return cached;
}

async function save(favorites: Favorite[]): Promise<Favorite[]> {
  cached = favorites;

  try {
    await fs.writeFile(storePath(), `${JSON.stringify(favorites, null, 2)}\n`);
  } catch {
    // Keep the in-memory order; the next write may succeed.
  }

  return favorites;
}

export function readFavorites(): Promise<Favorite[]> {
  return load();
}

export async function moveFavorite(path: string, toIndex: number): Promise<Favorite[]> {
  const favorites = await load();
  const moved = reorder(favorites, path, toIndex);

  return moved === favorites ? favorites : save(moved);
}

export async function removeFavorite(path: string): Promise<Favorite[]> {
  const favorites = await load();
  const next = favorites.filter((favorite) => favorite.path !== path);

  return next.length === favorites.length ? favorites : save(next);
}

/** Adds back any system folder the user removed, keeping custom ones in place. */
export async function restoreDefaults(): Promise<Favorite[]> {
  const favorites = await load();
  const missing = defaults().filter(
    (favorite) => !favorites.some((existing) => existing.path === favorite.path),
  );

  return missing.length === 0 ? favorites : save([...favorites, ...missing]);
}

export async function addFavorites(paths: string[], index: number): Promise<AddFavoritesResult> {
  const favorites = await load();
  const next = [...favorites];
  let insertAt = Math.min(Math.max(index, 0), next.length);
  let added = 0;
  let duplicate = false;

  for (const path of paths) {
    if (!isAbsolute(path)) {
      continue;
    }

    if (next.some((favorite) => favorite.path === path)) {
      duplicate = true;
      continue;
    }

    try {
      // Only folders belong in the sidebar; files are silently skipped.
      if (!(await fs.stat(path)).isDirectory()) {
        continue;
      }
    } catch {
      continue;
    }

    next.splice(insertAt, 0, { kind: "folder", label: basename(path) || path, path });
    insertAt += 1;
    added += 1;
  }

  if (added === 0) {
    return duplicate
      ? { ok: true, favorites }
      : { ok: false, message: "Only folders can be added to the sidebar" };
  }

  return { ok: true, favorites: await save(next) };
}
