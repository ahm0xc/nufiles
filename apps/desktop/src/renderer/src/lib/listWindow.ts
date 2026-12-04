/** Every row is this tall (`h-9`), which is what lets the list skip rows it is not showing. */
export const rowHeight = 36;

/** The list's own padding above the first row and below the last (`py-1`). */
export const listPadding = 4;

/** Rows drawn beyond each edge, so a fast scroll does not outrun the next render. */
export const overscan = 8;

export interface RowRange {
  /** The first row to draw. */
  start: number;
  /** One past the last row to draw. */
  end: number;
}

/**
 * The rows to draw for a list scrolled to `scrollTop`: every row that touches
 * the viewport plus the overscan on either side. A folder of twenty thousand
 * files then costs the same to render as one of fifty.
 */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  rowCount: number,
): RowRange {
  const contentHeight = rowCount * rowHeight + 2 * listPadding;
  // A list that just got shorter can still report the scroll offset it had.
  const top = Math.min(Math.max(scrollTop, 0), Math.max(contentHeight - viewportHeight, 0));
  const first = Math.floor((top - listPadding) / rowHeight) - overscan;
  const last = Math.ceil((top - listPadding + Math.max(viewportHeight, 0)) / rowHeight) + overscan;
  const start = Math.min(Math.max(first, 0), rowCount);

  return { start, end: Math.min(Math.max(last, start), rowCount) };
}

/**
 * Where to scroll so row `index` is fully in view, moving as little as possible
 * and not at all when it already is. The first and last rows take the list's
 * padding with them, so the list comes to rest at its very top or bottom.
 */
export function scrollTopToReveal(
  index: number,
  rowCount: number,
  scrollTop: number,
  viewportHeight: number,
): number {
  if (index < 0 || index >= rowCount || viewportHeight <= 0) {
    return scrollTop;
  }

  const top = index === 0 ? 0 : listPadding + index * rowHeight;
  const bottom = listPadding + (index + 1) * rowHeight + (index === rowCount - 1 ? listPadding : 0);

  if (top < scrollTop) {
    return top;
  }

  if (bottom > scrollTop + viewportHeight) {
    // A row taller than the viewport shows its top rather than its bottom.
    return Math.max(Math.min(bottom - viewportHeight, top), 0);
  }

  return scrollTop;
}
