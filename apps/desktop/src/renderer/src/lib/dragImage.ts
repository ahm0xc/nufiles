import type { FileEntry } from "../../../shared/files";
import { fileIconId, fileIconSources } from "./fileIcons";

const edge = 64;

const bitmaps = new Map<string, string>();

/**
 * Rasterizes an SVG icon into a PNG once at startup: `webContents.startDrag`
 * runs in the main process and only takes bitmaps, so the renderer has to hand
 * it a PNG for every row that has no thumbnail.
 */
async function rasterizeIcon(id: string, svgUrl: string): Promise<void> {
  const image = new Image();
  image.src = svgUrl;

  try {
    await image.decode();
  } catch {
    return;
  }

  const canvas = document.createElement("canvas");
  canvas.width = edge;
  canvas.height = edge;

  const context = canvas.getContext("2d");

  if (context === null) {
    return;
  }

  context.drawImage(image, 0, 0, edge, edge);
  bitmaps.set(id, canvas.toDataURL("image/png"));
}

async function rasterizeIcons(): Promise<void> {
  await Promise.all(
    Object.entries(fileIconSources).map(([id, svgUrl]) => rasterizeIcon(id, svgUrl)),
  );
}

void rasterizeIcons();

/**
 * The image under the cursor while dragging: the row's thumbnail when it has
 * one, otherwise the icon the row shows (folder, video, audio, document, ...),
 * and null only if neither is ready, so the app icon is used.
 */
export function dragImageDataUrl(entry: FileEntry, thumbnailUrl: string | null): string | null {
  if (thumbnailUrl?.startsWith("data:image/png")) {
    return thumbnailUrl;
  }

  return bitmaps.get(fileIconId(entry)) ?? null;
}
