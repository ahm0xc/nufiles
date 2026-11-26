const imageExtensions = new Set([
  "png",
  "jpg",
  "jpeg",
  "gif",
  "webp",
  "heic",
  "heif",
  "avif",
  "bmp",
  "tif",
  "tiff",
  "ico",
  "svg",
]);

export function isImageName(name: string): boolean {
  const lower = name.toLowerCase();
  const dot = lower.lastIndexOf(".");

  if (dot <= 0) {
    return false;
  }

  return imageExtensions.has(lower.slice(dot + 1));
}
