import { createHash } from "node:crypto";
import { promises as fs } from "node:fs";
import { join } from "node:path";
import { nativeImage } from "electron";
import { isDocumentName } from "../shared/documents";
import { isAppBundleName } from "../shared/files";
import { isImageName } from "../shared/images";
import { thumbnailIdentity } from "../shared/thumbnails";
import { isVideoName } from "../shared/videos";
import type { ThumbnailRequest, ThumbnailResult } from "../shared/thumbnails";

const memoryLimit = 128;

function validRequest(request: ThumbnailRequest): boolean {
  return (
    request.path.length > 0 &&
    Number.isFinite(request.mtimeMs) &&
    Number.isInteger(request.edge) &&
    request.edge > 0 &&
    (request.sizeBytes === null || (Number.isFinite(request.sizeBytes) && request.sizeBytes >= 0))
  );
}

function isThumbnailable(path: string): boolean {
  return isImageName(path) || isVideoName(path) || isDocumentName(path) || isAppBundleName(path);
}

function dataUrlOf(png: Buffer): string {
  return `data:image/png;base64,${png.toString("base64")}`;
}

async function persist(cacheDir: string, key: string, png: Buffer): Promise<void> {
  try {
    await fs.mkdir(cacheDir, { recursive: true });
    await fs.writeFile(join(cacheDir, `${key}.png`), png);
  } catch {
    return;
  }
}

export function createThumbnailer(cacheDir: string): {
  thumbnail(request: ThumbnailRequest): Promise<ThumbnailResult>;
} {
  const memory = new Map<string, string>();
  const inFlight = new Map<string, Promise<ThumbnailResult>>();

  function remember(key: string, dataUrl: string): void {
    if (memory.size >= memoryLimit) {
      const oldest = memory.keys().next().value;

      if (oldest !== undefined) {
        memory.delete(oldest);
      }
    }

    memory.set(key, dataUrl);
  }

  async function generate(request: ThumbnailRequest, key: string): Promise<ThumbnailResult> {
    const started = Date.now();
    const image = await nativeImage.createThumbnailFromPath(request.path, {
      width: request.edge * 2,
      height: request.edge * 2,
    });

    if (image.isEmpty()) {
      return { ok: false };
    }

    const png = image.toPNG();

    await persist(cacheDir, key, png);

    if (process.env["NUFILES_THUMB_DEBUG"]) {
      console.log(`[thumbnails] generated ${key} in ${Date.now() - started}ms`);
    }

    return { ok: true, dataUrl: dataUrlOf(png) };
  }

  async function resolve(request: ThumbnailRequest, key: string): Promise<ThumbnailResult> {
    try {
      const cached = await fs.readFile(join(cacheDir, `${key}.png`));
      return { ok: true, dataUrl: dataUrlOf(cached) };
    } catch {
      return generate(request, key);
    }
  }

  async function thumbnail(request: ThumbnailRequest): Promise<ThumbnailResult> {
    if (!validRequest(request) || !isThumbnailable(request.path)) {
      return { ok: false };
    }

    const key = createHash("sha1").update(thumbnailIdentity(request)).digest("hex");
    const cached = memory.get(key);

    if (cached !== undefined) {
      return { ok: true, dataUrl: cached };
    }

    const pending = inFlight.get(key);

    if (pending) {
      return pending;
    }

    const task = (async (): Promise<ThumbnailResult> => {
      try {
        const result = await resolve(request, key);

        if (result.ok) {
          remember(key, result.dataUrl);
        }

        return result;
      } catch {
        return { ok: false };
      }
    })();

    inFlight.set(key, task);

    try {
      return await task;
    } finally {
      inFlight.delete(key);
    }
  }

  return { thumbnail };
}
