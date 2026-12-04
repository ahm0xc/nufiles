import { createReadStream, promises as fs } from "node:fs";
import { extname } from "node:path";
import { Readable } from "node:stream";

export interface ByteRange {
  start: number;
  end: number;
}

const mimeTypes: Record<string, string> = {
  // Video
  mp4: "video/mp4",
  m4v: "video/x-m4v",
  mov: "video/quicktime",
  mkv: "video/x-matroska",
  webm: "video/webm",
  avi: "video/x-msvideo",
  mpg: "video/mpeg",
  mpeg: "video/mpeg",
  wmv: "video/x-ms-wmv",
  flv: "video/x-flv",
  "3gp": "video/3gpp",
  ogv: "video/ogg",
  // Audio
  mp3: "audio/mpeg",
  wav: "audio/wav",
  m4a: "audio/mp4",
  aac: "audio/aac",
  flac: "audio/flac",
  ogg: "audio/ogg",
  oga: "audio/ogg",
  opus: "audio/ogg",
  aiff: "audio/aiff",
  aif: "audio/aiff",
  wma: "audio/x-ms-wma",
  // Images
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  avif: "image/avif",
  bmp: "image/bmp",
  svg: "image/svg+xml",
  ico: "image/x-icon",
  tif: "image/tiff",
  tiff: "image/tiff",
  heic: "image/heic",
  // Documents and text
  pdf: "application/pdf",
  txt: "text/plain; charset=utf-8",
  text: "text/plain; charset=utf-8",
  md: "text/plain; charset=utf-8",
  json: "application/json; charset=utf-8",
  xml: "application/xml; charset=utf-8",
  html: "text/html; charset=utf-8",
  htm: "text/html; charset=utf-8",
  css: "text/css; charset=utf-8",
  js: "text/javascript; charset=utf-8",
  mjs: "text/javascript; charset=utf-8",
  ts: "text/plain; charset=utf-8",
  tsx: "text/plain; charset=utf-8",
  jsx: "text/plain; charset=utf-8",
  yml: "text/plain; charset=utf-8",
  yaml: "text/plain; charset=utf-8",
  toml: "text/plain; charset=utf-8",
  csv: "text/csv; charset=utf-8",
  log: "text/plain; charset=utf-8",
};

function mimeTypeOf(path: string): string {
  const extension = extname(path).slice(1).toLowerCase();

  // `Object.hasOwn` so `clip.constructor` is not served with an inherited property as its type.
  return Object.hasOwn(mimeTypes, extension)
    ? (mimeTypes[extension] as string)
    : "application/octet-stream";
}

/**
 * Parses one `bytes=` range against a file's size. Returns null when the header
 * cannot be satisfied, which the caller answers with 416 so the player stops
 * asking for bytes that do not exist.
 */
export function parseByteRange(header: string | null, size: number): ByteRange | null {
  if (header === null || size <= 0) {
    return null;
  }

  const match = /^bytes=(\d*)-(\d*)$/.exec(header.trim());

  if (match === null) {
    return null;
  }

  const [, startText, endText] = match;

  if (startText === "" && endText === "") {
    return null;
  }

  if (startText === "") {
    // `bytes=-N` asks for the last N bytes.
    const suffix = Number(endText);

    if (!Number.isFinite(suffix) || suffix <= 0) {
      return null;
    }

    return { start: Math.max(0, size - suffix), end: size - 1 };
  }

  const start = Number(startText);
  const end = endText === "" ? size - 1 : Math.min(Number(endText), size - 1);

  if (!Number.isFinite(start) || start >= size || end < start) {
    return null;
  }

  return { start, end };
}

function bodyOf(path: string, range: ByteRange | null): ReadableStream<Uint8Array> {
  const stream = createReadStream(path, range ?? {});

  return Readable.toWeb(stream) as unknown as ReadableStream<Uint8Array>;
}

/**
 * Serves a file for Quick Look. Chromium seeks media by re-requesting byte
 * ranges, so a plain 200 response leaves every video stuck at the start; each
 * answer has to advertise `Accept-Ranges` and honour `Range` with a 206.
 */
export async function previewFileResponse(request: Request): Promise<Response> {
  const path = new URL(request.url).searchParams.get("path");

  if (path === null || path === "") {
    return new Response("Not found", { status: 404 });
  }

  let size: number;

  try {
    const stats = await fs.stat(path);

    if (!stats.isFile()) {
      throw new Error("Not a file");
    }

    size = stats.size;
  } catch {
    return new Response("Not found", { status: 404 });
  }

  const headers = new Headers({
    "Accept-Ranges": "bytes",
    "Content-Type": mimeTypeOf(path),
  });

  const requested = request.headers.get("Range");

  if (size === 0) {
    return new Response(null, { status: 200, headers });
  }

  const range = parseByteRange(requested, size);

  if (range === null) {
    if (requested !== null) {
      headers.set("Content-Range", `bytes */${size}`);

      return new Response(null, { status: 416, headers });
    }

    headers.set("Content-Length", String(size));

    return new Response(bodyOf(path, null), { status: 200, headers });
  }

  headers.set("Content-Length", String(range.end - range.start + 1));
  headers.set("Content-Range", `bytes ${range.start}-${range.end}/${size}`);

  return new Response(bodyOf(path, range), { status: 206, headers });
}
