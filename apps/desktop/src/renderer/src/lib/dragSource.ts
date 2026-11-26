/**
 * Paths of the last drag started from the file list. A native drag normally
 * carries its files to the drop event, but dropping back into the window it
 * started from does not always do that, so the sidebar falls back to this.
 */
const maxAgeMs = 30_000;

let drag: { paths: string[]; startedAt: number } | null = null;

export function beginDrag(paths: string[]): void {
  drag = { paths, startedAt: Date.now() };
}

/** The paths of that drag, taken once so a stale value cannot be reused. */
export function takeDraggedPaths(): string[] {
  const current = drag;
  drag = null;

  return current !== null && Date.now() - current.startedAt < maxAgeMs ? current.paths : [];
}
