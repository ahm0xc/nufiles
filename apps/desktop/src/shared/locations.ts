/** Where a sidebar location comes from, which picks its icon. */
export type LocationKind = "icloud" | "volume";

export interface LocationEntry {
  kind: LocationKind;
  label: string;
  path: string;
}

/** What a `/Volumes` readdir tells us about one mount. */
export interface VolumeEntry {
  name: string;
  isDirectory: boolean;
}

/**
 * The mounted volumes worth listing: folders only, no hidden mounts, sorted by
 * label. The boot disk's `/Volumes/Macintosh HD` is a symlink, so a readdir
 * reports it as not a directory and it drops out with the files.
 */
export function volumeLocations(entries: VolumeEntry[]): LocationEntry[] {
  return entries
    .filter((entry) => entry.isDirectory && !entry.name.startsWith("."))
    .toSorted((a, b) => a.name.localeCompare(b.name))
    .map((entry) => ({ kind: "volume", label: entry.name, path: `/Volumes/${entry.name}` }));
}
