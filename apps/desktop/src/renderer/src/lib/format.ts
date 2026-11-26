import { isAppBundleName } from "../../../shared/files";
import type { EntryKind, FileEntry } from "../../../shared/files";

const sizeUnits = ["KB", "MB", "GB", "TB"];

const dateFormatter = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const kindLabels: Record<string, string> = {
  png: "PNG image",
  jpg: "JPEG image",
  jpeg: "JPEG image",
  gif: "GIF image",
  webp: "WebP image",
  heic: "HEIC image",
  svg: "SVG image",
  pdf: "PDF document",
  md: "Markdown",
  ts: "TypeScript",
  tsx: "TypeScript",
  js: "JavaScript",
  jsx: "JavaScript",
  json: "Text file",
  css: "Text file",
  html: "Text file",
  txt: "Text file",
  zip: "ZIP archive",
  tar: "Tar archive",
  gz: "Gzip archive",
  mp4: "Movie",
  mov: "Movie",
  mp3: "Audio",
  wav: "Audio",
  sh: "Shell script",
  yml: "YAML",
  yaml: "YAML",
  toml: "TOML",
};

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

export function formatModified(ms: number): string {
  return dateFormatter.format(ms);
}

export function kindLabel(entry: FileEntry): string {
  if (entry.kind === "directory") {
    return isAppBundleName(entry.name) ? "Application" : "Folder";
  }

  const dot = entry.name.lastIndexOf(".");

  if (dot <= 0) {
    return "File";
  }

  const extension = entry.name.slice(dot + 1).toLowerCase();

  return kindLabels[extension] ?? `${extension.toUpperCase()} file`;
}

export function renameSelectionEnd(name: string, kind: EntryKind): number {
  if (kind === "directory") {
    return name.length;
  }

  const dot = name.lastIndexOf(".");

  return dot > 0 ? dot : name.length;
}
