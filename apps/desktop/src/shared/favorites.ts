export type FavoriteId = "home" | "documents" | "downloads" | "applications" | "desktop" | "movies";

export interface Favorite {
  id: FavoriteId;
  label: string;
  path: string;
}
