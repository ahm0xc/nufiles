/* oxlint-disable jsx-a11y/prefer-tag-over-role, jsx-a11y/no-static-element-interactions, jsx-a11y/no-noninteractive-element-interactions -- the palette is a modal overlay; focus and keys are owned by the command input */
import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { Search } from "lucide-react";
import type { SearchHit } from "../../shared/search";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from "./components/ui/command";
import { parentPath } from "./fileBrowser";
import { displayPath } from "./lib/format";
import { fileIconUrl } from "./lib/fileIcons";
import { emptySearch, matchRange, searchReducer } from "./lib/search";
import { Keycap } from "./keycap";

/** Long enough to swallow a burst of keys, short enough to feel immediate. */
const searchDebounceMs = 80;

interface SearchPaletteProps {
  /** The folder the walk starts at. */
  root: string;
  home: string | null;
  onClose: () => void;
  /** `openWithApp` is set by ⌘Enter and only means something for a file. */
  onChoose: (hit: SearchHit, openWithApp: boolean) => void;
}

/** The name with the part the query matched marked. */
function HitName({ name, query }: { name: string; query: string }): React.JSX.Element {
  const range = matchRange(name, query);

  if (range === null) {
    return <>{name}</>;
  }

  return (
    <>
      {name.slice(0, range.start)}
      <span className="rounded-[3px] bg-primary/15 text-foreground">
        {name.slice(range.start, range.end)}
      </span>
      {name.slice(range.end)}
    </>
  );
}

/**
 * Finder's search, as a palette over the folder that is open. Typing walks the
 * tree below it and matches stream in as they are found.
 */
export function SearchPalette({
  root,
  home,
  onClose,
  onChoose,
}: SearchPaletteProps): React.JSX.Element {
  const inputRef = useRef<HTMLInputElement>(null);
  const [view, dispatch] = useReducer(searchReducer, emptySearch);
  const [selectedPath, setSelectedPath] = useState("");
  const query = view.query.trim();
  const { hits } = view;

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(
    () => window.api.files.onSearchResults((batch) => dispatch({ type: "batch", batch })),
    [],
  );

  // A new query stops the old walk on the keystroke, not after the debounce.
  useEffect(() => {
    if (query === "") {
      return;
    }

    const timer = setTimeout(() => window.api.files.search(root, query), searchDebounceMs);

    return () => {
      clearTimeout(timer);
      window.api.files.cancelSearch();
    };
  }, [query, root]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") {
        return;
      }

      event.preventDefault();
      onClose();
    };

    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose]);

  // Keep a row highlighted, so Enter always has somewhere to go. A selection
  // that is no longer in the list falls back to the first row as it changes.
  const activePath = hits.some((hit) => hit.path === selectedPath)
    ? selectedPath
    : (hits[0]?.path ?? "");
  const selected = hits.find((hit) => hit.path === activePath) ?? null;

  const choose = useCallback(
    (hit: SearchHit): void => {
      onChoose(hit, false);
    },
    [onChoose],
  );

  function onInputKeyDown(event: React.KeyboardEvent<HTMLInputElement>): void {
    if (event.nativeEvent.isComposing) {
      return;
    }

    // Enter alone is cmdk's select, which takes the hit to its folder.
    if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && selected !== null) {
      event.preventDefault();
      event.stopPropagation();
      onChoose(selected, true);
    }
  }

  const emptyMessage =
    query === ""
      ? "Type to search this folder."
      : view.phase === "results"
        ? "No matches."
        : "Searching…";

  const status =
    view.phase === "idle"
      ? "Type a name to search this folder"
      : view.phase === "searching"
        ? hits.length === 0
          ? "Searching…"
          : `${hits.length} found, still searching…`
        : view.truncated
          ? `${hits.length} results, keep typing`
          : `${hits.length} ${hits.length === 1 ? "result" : "results"}`;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/25 px-6 pt-[12vh] dark:bg-black/55"
      onMouseDown={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Search"
        className="w-full max-w-[600px] overflow-hidden rounded-xl border border-border bg-card shadow-[0_24px_70px_-24px_rgba(15,23,42,0.5)] dark:shadow-[0_24px_70px_-24px_rgba(0,0,0,0.85)]"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <Command
          label="Search"
          shouldFilter={false}
          loop
          value={activePath}
          onValueChange={setSelectedPath}
        >
          <div className="flex items-center gap-2.5 border-b border-border px-3.5">
            <Search className="size-4 shrink-0 text-muted-foreground" strokeWidth={1.5} />
            <CommandInput
              ref={inputRef}
              value={view.query}
              onValueChange={(next) => dispatch({ type: "query", query: next })}
              placeholder="Search this folder"
              onKeyDown={onInputKeyDown}
            />
          </div>

          <CommandList label="Results">
            <CommandEmpty>{emptyMessage}</CommandEmpty>
            {hits.map((hit) => (
              <CommandItem
                key={hit.path}
                value={hit.path}
                onSelect={() => choose(hit)}
                className="px-3.5"
              >
                <img src={fileIconUrl(hit)} alt="" className="size-4 shrink-0" />
                <span className="min-w-0 flex-1 truncate">
                  <HitName name={hit.name} query={view.query} />
                </span>
                <span className="max-w-[50%] shrink-0 truncate font-mono text-[11px] text-muted-foreground">
                  {displayPath(parentPath(hit.path), home)}
                </span>
              </CommandItem>
            ))}
          </CommandList>
        </Command>

        <div className="flex items-center gap-3 border-t border-border px-3.5 py-2 text-[11px] text-muted-foreground">
          <span className="min-w-0 flex-1 truncate tabular-nums">{status}</span>
          <span className="flex shrink-0 items-center gap-1">
            <Keycap>↑</Keycap>
            <Keycap>↓</Keycap>
            <span>move</span>
          </span>
          <span className="flex shrink-0 items-center gap-1.5">
            <Keycap>↵</Keycap>
            <span>go to</span>
          </span>
          <span className="flex shrink-0 items-center gap-1.5">
            <Keycap>⌘↵</Keycap>
            <span>open</span>
          </span>
          <span className="flex shrink-0 items-center gap-1.5">
            <Keycap>esc</Keycap>
            <span>close</span>
          </span>
        </div>
      </div>
    </div>
  );
}
