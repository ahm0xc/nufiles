export type FavoriteKind =
  | "home"
  | "documents"
  | "downloads"
  | "applications"
  | "desktop"
  | "movies"
  | "folder";

export interface Favorite {
  kind: FavoriteKind;
  label: string;
  path: string;
}

export type AddFavoritesResult =
  | { ok: true; favorites: Favorite[] }
  | { ok: false; message: string };

/**
 * Puts the favorite at `path` in front of index `toIndex` of the original list,
 * which is where the drop indicator was drawn: dropping below a row keeps it
 * after that row.
 */
export function moveFavorite(favorites: Favorite[], path: string, toIndex: number): Favorite[] {
  const from = favorites.findIndex((favorite) => favorite.path === path);

  // Dropping just before or just after its own row keeps the list as it is.
  if (from === -1 || toIndex === from || toIndex === from + 1) {
    return favorites;
  }

  const moved = favorites[from];
  const rest = favorites.filter((_, index) => index !== from);
  const target = Math.min(Math.max(toIndex > from ? toIndex - 1 : toIndex, 0), rest.length);

  return [...rest.slice(0, target), moved, ...rest.slice(target)];
}
