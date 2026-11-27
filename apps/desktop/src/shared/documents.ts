const documentExtensions = new Set(["pdf", "epub"]);

export function isDocumentName(name: string): boolean {
  const lower = name.toLowerCase();
  const dot = lower.lastIndexOf(".");

  if (dot <= 0) {
    return false;
  }

  return documentExtensions.has(lower.slice(dot + 1));
}
