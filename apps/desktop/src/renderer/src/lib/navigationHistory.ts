export interface NavigationHistory {
  paths: string[];
  index: number;
}

export const emptyHistory: NavigationHistory = { paths: [], index: -1 };

/** Records a visit to `path`, dropping any forward entries it replaces. */
export function pushHistory(history: NavigationHistory, path: string): NavigationHistory {
  if (history.paths[history.index] === path) {
    return history;
  }

  const paths = [...history.paths.slice(0, history.index + 1), path];

  return { paths, index: paths.length - 1 };
}

export function canGoBack(history: NavigationHistory): boolean {
  return history.index > 0;
}

export function canGoForward(history: NavigationHistory): boolean {
  return history.index < history.paths.length - 1;
}

/** The path `delta` entries away, or null when that would leave the history. */
export function historyTarget(history: NavigationHistory, delta: number): string | null {
  const index = history.index + delta;

  return index < 0 || index >= history.paths.length ? null : history.paths[index];
}
