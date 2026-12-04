import { isAppBundleName } from "../../../shared/files";
import type { FileEntry } from "../../../shared/files";

const iconUrls = import.meta.glob("../assets/fileIcons/*.svg", {
  eager: true,
  query: "?url",
  import: "default",
}) as Record<string, string>;

// The same icons as data URLs, which canvas can draw without tainting.
const iconSources = import.meta.glob("../assets/fileIcons/*.svg", {
  eager: true,
  query: "?inline",
  import: "default",
}) as Record<string, string>;

function iconPath(id: string): string {
  return `../assets/fileIcons/${id}.svg`;
}

function resolve(id: string): string {
  return iconUrls[iconPath(id)] ?? iconUrls[iconPath("file")] ?? "";
}

/** Every icon as an inline SVG data URL, keyed by id. */
export const fileIconSources: Record<string, string> = Object.fromEntries(
  Object.entries(iconSources).map(([path, url]) => [
    path.slice(path.lastIndexOf("/") + 1, -4),
    url,
  ]),
);

export const folderIconUrl = resolve("folder");

const fileNameIcons: Record<string, string> = {
  dockerfile: "docker",
  makefile: "makefile",
  license: "license",
  licence: "license",
  copying: "license",
  readme: "readme",
  "readme.md": "readme",
  "readme.markdown": "readme",
  ".gitignore": "git",
  ".gitattributes": "git",
  ".gitmodules": "git",
  "tsconfig.json": "tsconfig",
  "package.json": "json",
  "cargo.toml": "rust",
  "go.mod": "go",
  "requirements.txt": "python",
  ".env": "settings",
  ".env.local": "settings",
  ".zshrc": "console",
  ".bashrc": "console",
  ".bash_profile": "console",
  ".profile": "console",
};

const extensionIcons: Record<string, string> = {
  ts: "typescript",
  mts: "typescript",
  cts: "typescript",
  tsx: "react_ts",
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  jsx: "react",
  json: "json",
  jsonc: "json",
  json5: "json",
  html: "html",
  htm: "html",
  css: "css",
  scss: "sass",
  sass: "sass",
  less: "less",
  md: "markdown",
  mdx: "markdown",
  markdown: "markdown",
  txt: "document",
  rtf: "document",
  log: "document",
  pdf: "pdf",
  doc: "word",
  docx: "word",
  pages: "word",
  xls: "table",
  xlsx: "table",
  csv: "table",
  numbers: "table",
  ppt: "powerpoint",
  pptx: "powerpoint",
  key: "powerpoint",
  yaml: "yaml",
  yml: "yaml",
  toml: "toml",
  xml: "xml",
  plist: "xml",
  sh: "console",
  zsh: "console",
  bash: "console",
  fish: "console",
  command: "console",
  py: "python",
  pyi: "python",
  rb: "ruby",
  rake: "ruby",
  go: "go",
  rs: "rust",
  java: "java",
  kt: "kotlin",
  kts: "kotlin",
  swift: "swift",
  c: "c",
  h: "c",
  cpp: "cpp",
  cc: "cpp",
  cxx: "cpp",
  hpp: "cpp",
  hh: "cpp",
  hxx: "cpp",
  cs: "csharp",
  php: "php",
  sql: "database",
  db: "database",
  sqlite: "database",
  sqlite3: "database",
  graphql: "graphql",
  gql: "graphql",
  vue: "vue",
  svelte: "svelte",
  astro: "astro",
  ipynb: "jupyter",
  png: "image",
  jpg: "image",
  jpeg: "image",
  gif: "image",
  webp: "image",
  svg: "image",
  heic: "image",
  heif: "image",
  avif: "image",
  bmp: "image",
  tif: "image",
  tiff: "image",
  ico: "image",
  mp4: "video",
  mov: "video",
  mkv: "video",
  avi: "video",
  webm: "video",
  m4v: "video",
  mpg: "video",
  mpeg: "video",
  mp3: "audio",
  wav: "audio",
  flac: "audio",
  aac: "audio",
  m4a: "audio",
  ogg: "audio",
  oga: "audio",
  opus: "audio",
  zip: "zip",
  tar: "zip",
  gz: "zip",
  tgz: "zip",
  bz2: "zip",
  xz: "zip",
  rar: "zip",
  "7z": "zip",
  jar: "zip",
  dmg: "disc",
  iso: "disc",
  img: "disc",
  ttf: "font",
  otf: "font",
  woff: "font",
  woff2: "font",
  eot: "font",
  lock: "lock",
  env: "settings",
};

export function fileIconId(entry: FileEntry): string {
  if (entry.kind === "directory") {
    return isAppBundleName(entry.name) ? "app" : "folder";
  }

  const name = entry.name.toLowerCase();
  // `Object.hasOwn` on both lookups: a file named `constructor` would
  // otherwise find a property every object inherits instead of an icon.
  if (Object.hasOwn(fileNameIcons, name)) {
    return fileNameIcons[name] as string;
  }

  const dot = name.lastIndexOf(".");

  if (dot > 0) {
    const extension = name.slice(dot + 1);

    if (Object.hasOwn(extensionIcons, extension)) {
      return extensionIcons[extension] as string;
    }
  }

  return "file";
}

export function fileIconUrl(entry: FileEntry): string {
  return resolve(fileIconId(entry));
}
