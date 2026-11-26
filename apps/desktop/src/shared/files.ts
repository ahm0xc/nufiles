import type { Favorite } from "./favorites";
import type { ThumbnailRequest, ThumbnailResult } from "./thumbnails";

export type EntryKind = "directory" | "file";

export interface FileEntry {
  name: string;
  path: string;
  kind: EntryKind;
  sizeBytes: number | null;
  modifiedAtMs: number;
}

export interface DirectoryListing {
  path: string;
  entries: FileEntry[];
}

export type ListFailureCode = "permission-denied" | "not-found" | "unknown";

export interface ListFailure {
  code: ListFailureCode;
  path: string;
  message: string;
}

export type ListResult =
  | { ok: true; listing: DirectoryListing }
  | { ok: false; error: ListFailure };

export type OpenResult = { ok: true } | { ok: false; message: string };

export interface FilesApi {
  home(): Promise<string>;
  list(path: string): Promise<ListResult>;
  rename(path: string, newName: string): Promise<void>;
  openPath(path: string): Promise<OpenResult>;
  openPermissionSettings(): Promise<void>;
  thumbnail(request: ThumbnailRequest): Promise<ThumbnailResult>;
  favorites(): Promise<Favorite[]>;
}

export const permissionsSettingsUrl =
  "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";

export const filesChannel = {
  home: "files:home",
  list: "files:list",
  rename: "files:rename",
  openPath: "files:openPath",
  openPermissions: "files:openPermissions",
  thumbnail: "files:thumbnail",
  favorites: "files:favorites",
} as const;
