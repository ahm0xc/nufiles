import { app } from "electron";
import type { Favorite, FavoriteId } from "../shared/favorites";

const sources: { id: FavoriteId; label: string; path: () => string }[] = [
  { id: "home", label: "Home", path: () => app.getPath("home") },
  { id: "documents", label: "Documents", path: () => app.getPath("documents") },
  { id: "downloads", label: "Downloads", path: () => app.getPath("downloads") },
  { id: "applications", label: "Applications", path: () => "/Applications" },
  { id: "desktop", label: "Desktop", path: () => app.getPath("desktop") },
  { id: "movies", label: "Movies", path: () => app.getPath("videos") },
];

export function readFavorites(): Favorite[] {
  return sources.map(({ id, label, path }) => ({ id, label, path: path() }));
}
