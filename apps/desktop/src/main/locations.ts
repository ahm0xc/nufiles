import { app } from "electron";
import { promises as fs, watch } from "node:fs";
import { join } from "node:path";
import { volumeLocations } from "../shared/locations";
import type { LocationEntry, VolumeEntry } from "../shared/locations";

const volumesPath = "/Volumes";
const debounceMs = 200;

async function isDirectory(path: string): Promise<boolean> {
  try {
    return (await fs.stat(path)).isDirectory();
  } catch {
    return false;
  }
}

/** iCloud Drive only exists once the user turns it on, so it is stat-checked. */
function iCloudPath(): string {
  return join(app.getPath("home"), "Library", "Mobile Documents", "com~apple~CloudDocs");
}

export async function readLocations(): Promise<LocationEntry[]> {
  const locations: LocationEntry[] = [];
  const icloud = iCloudPath();

  if (await isDirectory(icloud)) {
    locations.push({ kind: "icloud", label: "iCloud Drive", path: icloud });
  }

  let volumes: VolumeEntry[] = [];

  try {
    const entries = await fs.readdir(volumesPath, { withFileTypes: true });

    volumes = entries.map((entry) => ({ name: entry.name, isDirectory: entry.isDirectory() }));
  } catch {
    // No readable `/Volumes` here, so the iCloud entry stands on its own.
  }

  return [...locations, ...volumeLocations(volumes)];
}

/** Mounts change in bursts, so one refetch stands in for the whole burst. */
export function watchLocations(onChange: () => void): () => void {
  let timer: ReturnType<typeof setTimeout> | null = null;

  try {
    const watcher = watch(volumesPath, () => {
      if (timer !== null) {
        clearTimeout(timer);
      }

      timer = setTimeout(() => {
        timer = null;
        onChange();
      }, debounceMs);
    });

    return () => {
      if (timer !== null) {
        clearTimeout(timer);
      }

      watcher.close();
    };
  } catch {
    return () => undefined;
  }
}
