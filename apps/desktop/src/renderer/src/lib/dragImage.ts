import { isAppBundleName } from "../../../shared/files";
import type { FileEntry } from "../../../shared/files";
import folderSvgUrl from "../assets/fileIcons/folder.svg?inline";

const edge = 64;

let folderIcon: string | null = null;

/**
 * Rasterizes the folder SVG once at startup: `webContents.startDrag` runs in the
 * main process and only takes bitmaps, so the renderer has to hand it a PNG.
 */
async function rasterizeFolderIcon(svgUrl: string): Promise<void> {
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
  folderIcon = canvas.toDataURL("image/png");
}

void rasterizeFolderIcon(folderSvgUrl);

/**
 * The image under the cursor while dragging: the row's thumbnail when it has
 * one, the folder icon for folders, otherwise null so the app icon is used.
 */
export function dragImageDataUrl(entry: FileEntry, thumbnailUrl: string | null): string | null {
  if (thumbnailUrl?.startsWith("data:image/png")) {
    return thumbnailUrl;
  }

  return entry.kind === "directory" && !isAppBundleName(entry.name) ? folderIcon : null;
}
