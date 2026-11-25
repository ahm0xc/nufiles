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

export interface FilesApi {
  home(): Promise<string>;
  list(path: string): Promise<ListResult>;
  rename(path: string, newName: string): Promise<void>;
  openPermissionSettings(): Promise<void>;
}

export const permissionsSettingsUrl =
  "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";

export const filesChannel = {
  home: "files:home",
  list: "files:list",
  rename: "files:rename",
  openPermissions: "files:openPermissions",
} as const;
