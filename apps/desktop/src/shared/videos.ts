const videoExtensions = new Set([
  "mp4",
  "mov",
  "m4v",
  "mkv",
  "webm",
  "avi",
  "mpg",
  "mpeg",
  "wmv",
  "flv",
  "3gp",
  "ogv",
]);

export function isVideoName(name: string): boolean {
  const lower = name.toLowerCase();
  const dot = lower.lastIndexOf(".");

  if (dot <= 0) {
    return false;
  }

  return videoExtensions.has(lower.slice(dot + 1));
}
