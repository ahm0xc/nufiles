export interface RowBox {
  top: number;
  height: number;
}

/**
 * The insertion slot under `clientY`: the index of the first row whose midpoint
 * is below the pointer. Measuring rows rather than the hovered element means the
 * gaps between rows, the sidebar padding and a pointer that never left the list
 * all resolve to the slot they visually sit in.
 */
export function dropIndexAt(rows: RowBox[], clientY: number): number {
  for (const [index, row] of rows.entries()) {
    if (clientY < row.top + row.height / 2) {
      return index;
    }
  }

  return rows.length;
}
