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

export interface FilesApi {
  home(): Promise<string>;
  list(path: string): Promise<DirectoryListing>;
  rename(path: string, newName: string): Promise<void>;
}

export const filesChannel = {
  home: "files:home",
  list: "files:list",
  rename: "files:rename",
} as const;
