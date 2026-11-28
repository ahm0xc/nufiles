import type { EntryKind } from "../../../shared/files";

const sizeUnits = ["KB", "MB", "GB", "TB"];

const dateFormatter = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function formatSize(sizeBytes: number | null): string {
  if (sizeBytes === null) {
    return "--";
  }

  if (sizeBytes < 1000) {
    return `${sizeBytes} ${sizeBytes === 1 ? "byte" : "bytes"}`;
  }

  let value = sizeBytes / 1000;
  let unit = 0;

  while (unit < sizeUnits.length - 1 && Math.round(Math.round(value * 10) / 10) >= 1000) {
    value /= 1000;
    unit += 1;
  }

  const rounded = Math.round(value * 10) / 10;
  const amount = rounded < 10 ? String(rounded) : String(Math.round(rounded));

  return `${amount} ${sizeUnits[unit]}`;
}

export function formatDate(ms: number): string {
  return dateFormatter.format(ms);
}

/** The path as the user thinks of it, with the home folder shortened to `~`. */
export function displayPath(path: string, home: string | null): string {
  if (!home || home === "/") {
    return path;
  }

  if (path === home) {
    return "~";
  }

  if (path.startsWith(`${home}/`)) {
    return `~${path.slice(home.length)}`;
  }

  return path;
}

export function renameSelectionEnd(name: string, kind: EntryKind): number {
  if (kind === "directory") {
    return name.length;
  }

  const dot = name.lastIndexOf(".");

  return dot > 0 ? dot : name.length;
}
