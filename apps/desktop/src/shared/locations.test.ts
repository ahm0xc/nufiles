import { describe, expect, test } from "bun:test";
import { volumeLocations } from "./locations";
import type { VolumeEntry } from "./locations";

function volumes(...entries: [string, boolean][]): VolumeEntry[] {
  return entries.map(([name, isDirectory]) => ({ name, isDirectory }));
}

describe("volumeLocations", () => {
  test("lists mounted folders with their labels and paths, sorted by label", () => {
    expect(
      volumeLocations(volumes(["SanDisk", true], ["Time Machine", true], ["Backup", true])),
    ).toEqual([
      { kind: "volume", label: "Backup", path: "/Volumes/Backup" },
      { kind: "volume", label: "SanDisk", path: "/Volumes/SanDisk" },
      { kind: "volume", label: "Time Machine", path: "/Volumes/Time Machine" },
    ]);
  });

  test("skips files, hidden mounts and the boot disk symlink", () => {
    expect(
      volumeLocations(
        volumes(
          ["SanDisk", true],
          ["notes.txt", false],
          [".timemachine", true],
          ["Macintosh HD", false],
        ),
      ),
    ).toEqual([{ kind: "volume", label: "SanDisk", path: "/Volumes/SanDisk" }]);
  });

  test("returns nothing when nothing is mounted", () => {
    expect(volumeLocations([])).toEqual([]);
  });
});
