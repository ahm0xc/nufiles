/* oxlint-disable jsx-a11y/prefer-tag-over-role, jsx-a11y/no-static-element-interactions, jsx-a11y/no-noninteractive-element-interactions -- the palette is a modal overlay; focus and keys are owned by the command input */
import { useCallback, useEffect, useRef, useState } from "react";
import { Folder, Search } from "lucide-react";
import type { PathCompletion, PathCompletionResult, PathTarget } from "../../shared/files";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from "./components/ui/command";
import { displayPath } from "./lib/format";
import { Keycap } from "./keycap";

const completionDelayMs = 80;

interface GoToPathDialogProps {
  baseDirectory: string;
  home: string | null;
  onClose: () => void;
  onGo: (target: PathTarget) => void;
}

/**
 * Finder's Go to Folder: type any path, with the folders that match it listed
 * as you type. Relative paths start at the folder that was open.
 */
export function GoToPathDialog({
  baseDirectory,
  home,
  onClose,
  onGo,
}: GoToPathDialogProps): React.JSX.Element {
  const inputRef = useRef<HTMLInputElement>(null);
  const [value, setValue] = useState(() => displayPath(baseDirectory, home));
  const [result, setResult] = useState<PathCompletionResult | null>(null);
  const [selectedPath, setSelectedPath] = useState("");
  // Whether the highlight came from the arrow keys rather than the first match.
  const [navigated, setNavigated] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const entries = result?.entries ?? [];
  const selectedEntry = entries.find((entry) => entry.path === selectedPath) ?? null;

  useEffect(() => {
    const input = inputRef.current;

    if (!input) {
      return;
    }

    input.focus();
    input.select();
  }, []);

  useEffect(() => {
    let active = true;
    // Waiting out a burst of keystrokes keeps one folder read per pause rather
    // than one per character.
    const timer = setTimeout(() => {
      void (async () => {
        let completion: PathCompletionResult;

        try {
          completion = await window.api.files.completePath(value, baseDirectory);
        } catch {
          completion = { directory: null, entries: [] };
        }

        if (!active) {
          return;
        }

        setResult(completion);
      })();
    }, completionDelayMs);

    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [value, baseDirectory]);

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

  /** Fills in a suggestion, leaving the caret after a trailing slash. */
  const accept = useCallback(
    (entry: PathCompletion): void => {
      setValue(`${displayPath(entry.path, home)}/`);
      setNavigated(false);
      setError(null);
      inputRef.current?.focus();
    },
    [home],
  );

  const submit = useCallback(
    async (text: string, fallback: PathCompletion | null): Promise<void> => {
      const target = text.trim() === "" ? baseDirectory : text;

      try {
        const resolved = await window.api.files.resolvePath(target, baseDirectory);

        if (resolved.ok) {
          onGo(resolved.target);
          return;
        }

        // The typed path may only be a prefix while a match is highlighted, so
        // Enter still opens that match when the text itself names nothing.
        if (fallback) {
          onGo({ path: fallback.path, kind: "directory" });
          return;
        }

        setError(resolved.message);
      } catch {
        setError("Couldn't open that path.");
      }
    },
    [baseDirectory, onGo],
  );

  function onInputKeyDown(event: React.KeyboardEvent<HTMLInputElement>): void {
    if (event.nativeEvent.isComposing) {
      return;
    }

    switch (event.key) {
      case "ArrowDown":
      case "ArrowUp":
      case "Home":
      case "End":
        // cmdk moves the highlight; this only records that the user chose it.
        setNavigated(true);
        break;

      case "Tab": {
        // Tab completes instead of leaving the dialog.
        event.preventDefault();
        const entry = selectedEntry ?? entries[0];

        if (entry) {
          accept(entry);
        }
        break;
      }

      case "Enter": {
        event.preventDefault();

        if (navigated && selectedEntry) {
          onGo({ path: selectedEntry.path, kind: "directory" });
        } else {
          void submit(value, selectedEntry);
        }
        break;
      }
    }
  }

  const emptyMessage =
    result === null
      ? "Looking for folders…"
      : result.directory === null
        ? "Can’t read this folder."
        : "No matching folders.";

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/25 px-6 pt-[12vh] dark:bg-black/55"
      onMouseDown={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Go to folder"
        className="w-full max-w-[560px] overflow-hidden rounded-xl border border-border bg-card shadow-[0_24px_70px_-24px_rgba(15,23,42,0.5)] dark:shadow-[0_24px_70px_-24px_rgba(0,0,0,0.85)]"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <Command
          label="Go to folder"
          shouldFilter={false}
          loop
          value={selectedPath}
          onValueChange={setSelectedPath}
        >
          <div className="flex items-center gap-2.5 border-b border-border px-3.5">
            <Search className="size-4 shrink-0 text-muted-foreground" strokeWidth={1.5} />
            <CommandInput
              ref={inputRef}
              value={value}
              onValueChange={(next) => {
                setValue(next);
                setNavigated(false);
                setError(null);
              }}
              placeholder="Enter a path"
              onKeyDown={onInputKeyDown}
            />
          </div>

          <CommandList label="Folders">
            <CommandEmpty>{emptyMessage}</CommandEmpty>
            {entries.map((entry) => (
              <CommandItem
                key={entry.path}
                value={entry.path}
                onSelect={() => accept(entry)}
                onMouseMove={() => setNavigated(true)}
              >
                <Folder className="size-4 shrink-0 text-muted-foreground" strokeWidth={1.5} />
                <span className="min-w-0 flex-1 truncate">{entry.name}</span>
                <span className="max-w-[45%] shrink-0 truncate font-mono text-[11px] text-muted-foreground">
                  {displayPath(entry.path, home)}
                </span>
              </CommandItem>
            ))}
          </CommandList>

          {error ? (
            <p className="border-t border-border px-3.5 py-2 text-[12px] text-destructive">
              {error}
            </p>
          ) : null}
        </Command>

        <div className="flex items-center gap-3 border-t border-border px-3.5 py-2 text-[11px] text-muted-foreground">
          <span className="flex items-center gap-1">
            <Keycap>↑</Keycap>
            <Keycap>↓</Keycap>
            <span>move</span>
          </span>
          <span className="flex items-center gap-1.5">
            <Keycap>Tab</Keycap>
            <span>complete</span>
          </span>
          <span className="flex items-center gap-1.5">
            <Keycap>↵</Keycap>
            <span>open</span>
          </span>
          <span className="ml-auto flex items-center gap-1.5">
            <Keycap>esc</Keycap>
            <span>cancel</span>
          </span>
        </div>
      </div>
    </div>
  );
}
