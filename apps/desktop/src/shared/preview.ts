import type { FileEntry } from "./files";
import { isImageName } from "./images";
import { isVideoName } from "./videos";

/** How Quick Look renders an entry. `icon` is the metadata panel for anything else. */
export type PreviewKind = "image" | "video" | "audio" | "pdf" | "text" | "icon";

export type TextPreview =
  | { ok: true; text: string; truncated: boolean }
  | { ok: false; message: string };

const audioExtensions = new Set([
  "mp3",
  "wav",
  "m4a",
  "aac",
  "flac",
  "ogg",
  "oga",
  "opus",
  "aiff",
  "aif",
  "wma",
]);

const textExtensions = new Set([
  "txt",
  "text",
  "md",
  "mdx",
  "markdown",
  "json",
  "jsonc",
  "json5",
  "js",
  "mjs",
  "cjs",
  "jsx",
  "ts",
  "mts",
  "cts",
  "tsx",
  "css",
  "scss",
  "sass",
  "less",
  "html",
  "htm",
  "xml",
  "plist",
  "yml",
  "yaml",
  "toml",
  "ini",
  "conf",
  "cfg",
  "env",
  "sh",
  "bash",
  "zsh",
  "fish",
  "command",
  "py",
  "pyi",
  "rb",
  "go",
  "rs",
  "java",
  "kt",
  "kts",
  "swift",
  "c",
  "h",
  "cc",
  "cpp",
  "cxx",
  "hpp",
  "hh",
  "hxx",
  "cs",
  "php",
  "sql",
  "graphql",
  "gql",
  "vue",
  "svelte",
  "astro",
  "csv",
  "tsv",
  "log",
  "diff",
  "patch",
  "lock",
]);

const textFileNames = new Set([
  "makefile",
  "dockerfile",
  "license",
  "licence",
  "copying",
  "readme",
  "changelog",
  "authors",
  "procfile",
  "gemfile",
  "rakefile",
  "podfile",
  "brewfile",
  ".gitignore",
  ".gitattributes",
  ".gitmodules",
  ".npmrc",
  ".nvmrc",
  ".env",
  ".zshrc",
  ".bashrc",
  ".bash_profile",
  ".profile",
]);

function extensionOf(name: string): string | null {
  const dot = name.lastIndexOf(".");

  return dot > 0 ? name.slice(dot + 1).toLowerCase() : null;
}

export function isAudioName(name: string): boolean {
  const extension = extensionOf(name);

  return extension !== null && audioExtensions.has(extension);
}

export function isPdfName(name: string): boolean {
  return extensionOf(name) === "pdf";
}

export function isTextName(name: string): boolean {
  const lower = name.toLowerCase();

  if (textFileNames.has(lower)) {
    return true;
  }

  const extension = extensionOf(lower);

  return extension !== null && textExtensions.has(extension);
}

export function previewKindOf(entry: FileEntry): PreviewKind {
  if (entry.kind === "directory") {
    return "icon";
  }

  const { name } = entry;

  if (isImageName(name)) {
    return "image";
  }

  if (isVideoName(name)) {
    return "video";
  }

  if (isAudioName(name)) {
    return "audio";
  }

  if (isPdfName(name)) {
    return "pdf";
  }

  if (isTextName(name)) {
    return "text";
  }

  return "icon";
}

/** The local file behind `path`, served by the main process over a custom scheme. */
export function previewUrl(path: string): string {
  return `nufiles-preview://file/?path=${encodeURIComponent(path)}`;
}
