/** How long a pause ends a search, in milliseconds. */
export const typeAheadTimeoutMs = 800;

export interface TypeAheadState {
  /** The keys typed since the search started, in order. */
  prefix: string;
  /** When the last key arrived, in epoch milliseconds. */
  at: number;
}

export interface TypeAheadOutcome {
  state: TypeAheadState;
  /** Index into the listing entries to focus, or null when nothing matches. */
  index: number | null;
}

/**
 * The form of a name a search compares against, so "pe" finds "Personal" and
 * "ecran" finds "Écran".
 */
export function foldForTypeAhead(value: string): string {
  return value
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

function matches(name: string, foldedPrefix: string): boolean {
  // A search made only of accents folds to nothing, and nothing must not match
  // every name in the folder.
  return foldedPrefix !== "" && foldForTypeAhead(name).startsWith(foldedPrefix);
}

/** The first entry that starts with `prefix`, scanning `from` and wrapping. */
function firstMatch(names: string[], prefix: string, from: number): number | null {
  if (names.length === 0 || prefix === "") {
    return null;
  }

  const foldedPrefix = foldForTypeAhead(prefix);

  for (let offset = 0; offset < names.length; offset += 1) {
    const index = (from + offset) % names.length;

    if (matches(names[index] ?? "", foldedPrefix)) {
      return index;
    }
  }

  return null;
}

/**
 * The entry a prefix picks: the active entry while it still matches, otherwise
 * the first match at or after `from`, wrapping around the end of the list.
 * Keeping the active entry is what lets a longer prefix refine the selection
 * instead of jumping back to the top for every letter.
 */
function matchFrom(
  names: string[],
  prefix: string,
  activeIndex: number,
  from: number,
): number | null {
  const foldedPrefix = foldForTypeAhead(prefix);

  if (
    prefix !== "" &&
    activeIndex >= 0 &&
    activeIndex < names.length &&
    matches(names[activeIndex] ?? "", foldedPrefix)
  ) {
    return activeIndex;
  }

  return firstMatch(names, prefix, from);
}

/** True when every character is the newest one, as in a repeated key. */
function isRepeatedPrefix(prefix: string, key: string): boolean {
  const foldedKey = foldForTypeAhead(key);

  return foldedKey.length > 0 && [...foldForTypeAhead(prefix)].every((char) => char === foldedKey);
}

/**
 * Extends the search with a typed character and resolves the entry to focus.
 * A repeated character cycles through the entries that start with it, but only
 * when no entry really starts with the repeated letters.
 */
export function typeAheadAppend(
  state: TypeAheadState | null,
  key: string,
  names: string[],
  activeIndex: number,
  now: number,
  timeoutMs = typeAheadTimeoutMs,
): TypeAheadOutcome {
  const earlier = state !== null && now - state.at <= timeoutMs ? state.prefix : "";
  const prefix = earlier + key;
  const index = matchFrom(names, prefix, activeIndex, activeIndex + 1);

  if (index !== null) {
    return { state: { prefix, at: now }, index };
  }

  if (prefix.length > 1 && isRepeatedPrefix(prefix, key)) {
    const cycled = firstMatch(names, key, activeIndex + 1);

    if (cycled !== null) {
      return { state: { prefix: key, at: now }, index: cycled };
    }
  }

  return { state: { prefix, at: now }, index: null };
}

/**
 * Drops the last character of an active search and resolves the entry again,
 * or null when there is no search to shorten.
 */
export function typeAheadBackspace(
  state: TypeAheadState | null,
  names: string[],
  activeIndex: number,
  now: number,
  timeoutMs = typeAheadTimeoutMs,
): TypeAheadOutcome | null {
  if (state === null || now - state.at > timeoutMs || state.prefix.length === 0) {
    return null;
  }

  const prefix = state.prefix.slice(0, -1);
  // A shorter prefix re-filters from the top, so entries before the active one
  // are reachable again without starting over.
  const index = matchFrom(names, prefix, activeIndex, 0);

  return { state: { prefix, at: now }, index };
}
