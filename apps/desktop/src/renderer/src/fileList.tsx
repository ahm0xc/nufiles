/* oxlint-disable jsx-a11y/prefer-tag-over-role, jsx-a11y/interactive-supports-focus, jsx-a11y/click-events-have-key-events -- keyboard-driven listbox; focus stays on the document */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { RefObject } from "react";
import { ChevronDown, ChevronUp } from "lucide-react";
import { isHiddenName, kindLabel } from "../../shared/files";
import type { DirectoryListing, FileEntry } from "../../shared/files";
import type { ColumnKey, Columns } from "../../shared/columns";
import type { SortKey, SortOrder } from "../../shared/sorting";
import { PARENT_ROW_PATH } from "./fileBrowser";
import type { Selection } from "./fileBrowser";
import { menuAnchorOf, openCommandMenu } from "./lib/commandMenu";
import { dragImageDataUrl } from "./lib/dragImage";
import { beginDrag } from "./lib/dragSource";
import {
  backgroundCommandGroups,
  entryCommandGroups,
  isFileCommandDisabled,
} from "./lib/fileCommands";
import type { FileCommandId, MenuTarget } from "./lib/fileCommands";
import { formatDate, formatSize, renameSelectionEnd } from "./lib/format";
import { fileIconUrl, folderIconUrl } from "./lib/fileIcons";
import { rowHeight, scrollTopToReveal, visibleRange } from "./lib/listWindow";
import { useThumbnail } from "./lib/thumbnails";

const rowGrid = "grid items-center gap-3 px-4";

type SelectionShape = "single" | "first" | "middle" | "last";

const shapeClasses: Record<SelectionShape, string> = {
  single: "rounded-md",
  first: "rounded-t-md",
  middle: "rounded-none",
  last: "rounded-b-md",
};

interface RenameFieldProps {
  entry: FileEntry;
  draft: string;
  onDraft: (value: string) => void;
  onCommit: (value: string) => void;
  onCancel: () => void;
}

function RenameField({
  entry,
  draft,
  onDraft,
  onCommit,
  onCancel,
}: RenameFieldProps): React.JSX.Element {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const input = inputRef.current;

    if (!input) {
      return;
    }

    input.focus();
    input.setSelectionRange(0, renameSelectionEnd(entry.name, entry.kind));
  }, [entry]);

  return (
    <input
      ref={inputRef}
      value={draft}
      autoComplete="off"
      spellCheck={false}
      onChange={(event) => onDraft(event.target.value)}
      onBlur={() => onCommit(draft)}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          onCommit(draft);
        } else if (event.key === "Escape") {
          event.preventDefault();
          onCancel();
        }
      }}
      className="max-w-full min-w-[6ch] select-text rounded-md bg-transparent px-1 text-[13px] text-foreground outline-none ring-1 ring-primary [field-sizing:content]"
    />
  );
}

interface ColumnDefinition {
  key: ColumnKey;
  label: string;
  /** CSS track width, wide enough for the heading and its value. */
  width: string;
  align?: "end";
}

const columnDefinitions: ColumnDefinition[] = [
  { key: "name", label: "Name", width: "minmax(0,1fr)" },
  { key: "size", label: "Size", width: "6rem", align: "end" },
  { key: "modified", label: "Date Modified", width: "10rem" },
  { key: "created", label: "Date Created", width: "10rem" },
  { key: "kind", label: "Kind", width: "7rem" },
];

function visibleColumns(columns: Columns): ColumnDefinition[] {
  return columnDefinitions.filter((column) => columns[column.key]);
}

function gridTemplate(visible: ColumnDefinition[]): string {
  return visible.map((column) => column.width).join(" ");
}

interface ListHeaderProps {
  sort: SortOrder;
  columns: Columns;
  onSort: (key: SortKey) => void;
  onToggleColumn: (key: ColumnKey) => void;
}

/**
 * Column headings sort the folder; the active one shows which way it runs.
 * Right-clicking the header picks which columns the list shows.
 */
function ListHeader({ sort, columns, onSort, onToggleColumn }: ListHeaderProps): React.JSX.Element {
  const visible = visibleColumns(columns);

  const columnMenu = (event: React.MouseEvent): void => {
    event.preventDefault();
    openCommandMenu(
      menuAnchorOf(event),
      [
        columnDefinitions.map(({ key, label }) => ({
          id: key,
          label,
          type: "checkbox" as const,
          checked: columns[key],
        })),
      ],
      onToggleColumn,
      (key) => key === "name",
    );
  };

  return (
    <div className="shrink-0 border-b border-border px-2" onContextMenu={columnMenu}>
      <div
        className={`${rowGrid} h-8 text-[11px] font-medium text-muted-foreground`}
        style={{ gridTemplateColumns: gridTemplate(visible) }}
      >
        {visible.map(({ key, label, align }) => {
          const active = sort.key === key;
          const Icon = sort.direction === "ascending" ? ChevronUp : ChevronDown;
          const title = !active
            ? `Sort by ${label.toLowerCase()}`
            : sort.direction === "ascending"
              ? `Sort by ${label.toLowerCase()}, descending`
              : "Reset to the default order";

          return (
            <button
              key={key}
              type="button"
              title={title}
              onClick={() => onSort(key)}
              className={`flex min-w-0 cursor-default items-center gap-0.5 outline-none focus-visible:text-foreground ${
                align === "end" ? "justify-end" : ""
              } ${active ? "text-foreground" : "hover:text-foreground"}`}
            >
              <span className="truncate">{label}</span>
              {active ? (
                <Icon className="size-3 shrink-0" strokeWidth={1.5} aria-hidden="true" />
              ) : null}
            </button>
          );
        })}
      </div>
    </div>
  );
}

interface ParentRowProps {
  selected: boolean;
  shape: SelectionShape;
  columns: Columns;
  onOpen: () => void;
}

function ParentRow({ selected, shape, columns, onOpen }: ParentRowProps): React.JSX.Element {
  const secondary = selected ? "text-primary-foreground" : "text-muted-foreground";
  const surface = selected
    ? `bg-primary text-primary-foreground ${shapeClasses[shape]}`
    : "rounded-md";

  return (
    <div className="px-2">
      <div
        role="option"
        aria-selected={selected}
        onClick={onOpen}
        className={`${rowGrid} h-9 cursor-default text-[13px] ${surface}`}
        style={{ gridTemplateColumns: gridTemplate(visibleColumns(columns)) }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <div className="flex size-7 shrink-0 items-center justify-center">
            <img
              src={folderIconUrl}
              alt=""
              aria-hidden="true"
              draggable={false}
              className={`size-[18px] shrink-0 ${selected ? "brightness-0 invert" : ""}`}
            />
          </div>
          <span className="block min-w-0 truncate">..</span>
        </div>
        {columns.size ? <span className={`text-right tabular-nums ${secondary}`}>--</span> : null}
        {columns.modified ? <span className={secondary} /> : null}
        {columns.created ? <span className={secondary} /> : null}
        {columns.kind ? <span className={`truncate ${secondary}`}>Folder</span> : null}
      </div>
    </div>
  );
}

interface SelectModifiers {
  shiftKey: boolean;
  metaKey: boolean;
}

interface FileRowProps {
  entry: FileEntry;
  selected: boolean;
  shape: SelectionShape;
  renaming: { draft: string } | null;
  cut: boolean;
  menu: boolean;
  columns: Columns;
  selectionEntries: FileEntry[];
  onMenuCommand: (id: FileCommandId, target: MenuTarget) => void;
  onSelect: (path: string, modifiers: SelectModifiers) => void;
  onOpen: (entry: FileEntry) => void;
  onDraft: (value: string) => void;
  onCommit: (value: string) => void;
  onCancel: () => void;
}

function FileRow({
  entry,
  selected,
  shape,
  renaming,
  cut,
  menu,
  columns,
  selectionEntries,
  onMenuCommand,
  onSelect,
  onOpen,
  onDraft,
  onCommit,
  onCancel,
}: FileRowProps): React.JSX.Element {
  const secondary = selected && !renaming ? "text-primary-foreground" : "text-muted-foreground";
  const surface = renaming
    ? "bg-muted text-foreground rounded-md"
    : selected
      ? `bg-primary text-primary-foreground ${shapeClasses[shape]}`
      : "rounded-md";
  const { url: thumbnailUrl, targetRef } = useThumbnail(entry, 28);
  // A dimmed row is one the list would normally keep out of sight.
  const dimmed = (cut || isHiddenName(entry.name)) && !renaming;

  return (
    <div
      className="px-2"
      onContextMenu={
        menu
          ? (event) => {
              event.preventDefault();
              event.stopPropagation();

              if (!selected) {
                onSelect(entry.path, { shiftKey: false, metaKey: false });
              }

              const entries = selected ? selectionEntries : [entry];

              openCommandMenu(
                menuAnchorOf(event),
                entryCommandGroups,
                (id) => onMenuCommand(id, { kind: "selection", entries }),
                (id) => isFileCommandDisabled(id, entries.length),
              );
            }
          : undefined
      }
    >
      <div
        role="option"
        aria-selected={selected}
        draggable={!renaming}
        onClick={(event) =>
          onSelect(entry.path, { shiftKey: event.shiftKey, metaKey: event.metaKey })
        }
        onDoubleClick={() => onOpen(entry)}
        onDragStart={(event) => {
          // Cancel the HTML5 drag (it would carry text) and hand the real
          // files to the OS instead, so drops land as files anywhere.
          event.preventDefault();

          if (!selected) {
            onSelect(entry.path, { shiftKey: false, metaKey: false });
          }

          // `selectionEntries` are the selected rows, so a selected row drags them all.
          const paths = selected
            ? selectionEntries.map((selectionEntry) => selectionEntry.path)
            : [entry.path];

          beginDrag(paths);
          window.api.files.startDrag({
            paths,
            icon: dragImageDataUrl(entry, thumbnailUrl),
          });
        }}
        className={`${rowGrid} h-9 cursor-default text-[13px] ${surface} ${dimmed ? "opacity-60" : ""}`}
        style={{ gridTemplateColumns: gridTemplate(visibleColumns(columns)) }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <div ref={targetRef} className="flex size-7 shrink-0 items-center justify-center">
            {thumbnailUrl ? (
              <img
                src={thumbnailUrl}
                className={`max-h-7 max-w-7 rounded-sm object-contain ring-1 ${selected && !renaming ? "ring-white/25" : "ring-border/60"}`}
                decoding="async"
                draggable={false}
                alt=""
                aria-hidden="true"
              />
            ) : (
              <img
                src={fileIconUrl(entry)}
                alt=""
                aria-hidden="true"
                draggable={false}
                className={`size-[18px] shrink-0 ${
                  selected && !renaming && entry.kind === "directory" ? "brightness-0 invert" : ""
                }`}
              />
            )}
          </div>
          {renaming ? (
            <div className="min-w-0 flex-1">
              <RenameField
                entry={entry}
                draft={renaming.draft}
                onDraft={onDraft}
                onCommit={onCommit}
                onCancel={onCancel}
              />
            </div>
          ) : (
            <span className="block min-w-0 truncate">{entry.name}</span>
          )}
        </div>
        {columns.size ? (
          <span className={`text-right tabular-nums ${secondary}`}>
            {formatSize(entry.sizeBytes)}
          </span>
        ) : null}
        {columns.modified ? (
          <span className={`truncate ${secondary}`}>{formatDate(entry.modifiedAtMs)}</span>
        ) : null}
        {columns.created ? (
          <span className={`truncate ${secondary}`}>{formatDate(entry.createdAtMs)}</span>
        ) : null}
        {columns.kind ? <span className={`truncate ${secondary}`}>{kindLabel(entry)}</span> : null}
      </div>
    </div>
  );
}

interface FileListProps {
  listing: DirectoryListing;
  selection: Selection;
  /** The element of the active row, so a keyboard command can anchor its menu to it. */
  activeRowRef: RefObject<HTMLDivElement | null>;
  renaming: { entry: FileEntry; draft: string } | null;
  cutPaths: string[];
  dimmed: boolean;
  showParent: boolean;
  columns: Columns;
  onSort: (key: SortKey) => void;
  onToggleColumn: (key: ColumnKey) => void;
  onSelect: (path: string, modifiers: SelectModifiers) => void;
  onOpenParent: () => void;
  onOpenEntry: (entry: FileEntry) => void;
  onMenuCommand: (id: FileCommandId, target: MenuTarget) => void;
  onDraft: (value: string) => void;
  onCommit: (value: string) => void;
  onCancel: () => void;
}

export function FileList({
  listing,
  selection,
  activeRowRef,
  renaming,
  cutPaths,
  dimmed,
  showParent,
  columns,
  onSort,
  onToggleColumn,
  onSelect,
  onOpenParent,
  onOpenEntry,
  onMenuCommand,
  onDraft,
  onCommit,
  onCancel,
}: FileListProps): React.JSX.Element {
  const listRef = useRef<HTMLDivElement | null>(null);
  const resizeRef = useRef<ResizeObserver | null>(null);
  // What the list is scrolled to and how tall it is, which decides the rows drawn.
  const [viewport, setViewport] = useState({ top: 0, height: 0 });

  const measure = useCallback((): void => {
    const list = listRef.current;

    if (list === null) {
      return;
    }

    const top = list.scrollTop;
    const height = list.clientHeight;

    setViewport((current) =>
      current.top === top && current.height === height ? current : { top, height },
    );
  }, []);

  const attachList = useCallback(
    (list: HTMLDivElement | null): void => {
      resizeRef.current?.disconnect();
      resizeRef.current = null;
      listRef.current = list;

      if (list !== null) {
        // The terminal split and the window both resize the list.
        resizeRef.current = new ResizeObserver(measure);
        resizeRef.current.observe(list);
        measure();
      }
    },
    [measure],
  );

  const entries = listing.entries;
  const offset = showParent ? 1 : 0;
  const rowCount = entries.length + offset;
  const selectedSet = useMemo(() => new Set(selection.paths), [selection.paths]);
  const cutSet = useMemo(() => new Set(cutPaths), [cutPaths]);
  const selectedEntries = useMemo(
    () => entries.filter((entry) => selectedSet.has(entry.path)),
    [entries, selectedSet],
  );
  const rowIndexes = useMemo(() => {
    const indexes = new Map<string, number>();

    if (offset === 1) {
      indexes.set(PARENT_ROW_PATH, 0);
    }

    for (let index = 0; index < entries.length; index += 1) {
      indexes.set((entries[index] as FileEntry).path, index + offset);
    }

    return indexes;
  }, [entries, offset]);

  const revealedRef = useRef<string | null>(null);

  // Only the rows in view exist, so the active one is brought into view by
  // position. Layout timing draws its rows in the same frame as the scroll.
  useLayoutEffect(() => {
    const active = selection.activePath;

    // Only a move of the active row scrolls: a refresh must not pull the list
    // back to a row the user scrolled away from.
    if (active === revealedRef.current) {
      return;
    }

    revealedRef.current = active;

    const list = listRef.current;
    const index = active === null ? undefined : rowIndexes.get(active);

    if (list === null || index === undefined) {
      return;
    }

    const top = scrollTopToReveal(index, rowCount, list.scrollTop, list.clientHeight);

    if (top !== list.scrollTop) {
      list.scrollTop = top;
      measure();
    }
  }, [selection.activePath, rowIndexes, rowCount, measure]);

  const empty = listing.entries.length === 0;

  const backgroundContextMenu = (event: React.MouseEvent): void => {
    if (renaming !== null) {
      return;
    }

    event.preventDefault();

    openCommandMenu(menuAnchorOf(event), backgroundCommandGroups, (id) =>
      onMenuCommand(id, { kind: "background", directory: listing.path }),
    );
  };

  if (empty && !showParent) {
    return (
      <div className="flex min-h-0 flex-1 flex-col" onContextMenu={backgroundContextMenu}>
        <ListHeader
          sort={listing.sort}
          columns={columns}
          onSort={onSort}
          onToggleColumn={onToggleColumn}
        />
        <div className="flex flex-1 flex-col items-center justify-center gap-4 px-8 pb-10 text-center">
          <img
            src={folderIconUrl}
            alt=""
            aria-hidden="true"
            draggable={false}
            className="size-14"
          />
          <div className="flex flex-col gap-1">
            <p className="text-[13px] font-medium text-foreground">This folder is empty</p>
            <p className="text-[12px] text-muted-foreground">
              Files and folders you add will show up here
            </p>
          </div>
        </div>
      </div>
    );
  }

  const menuEnabled = renaming === null;
  const pathAt = (index: number): string | undefined =>
    index < offset ? (index === 0 ? PARENT_ROW_PATH : undefined) : entries[index - offset]?.path;
  const selectedAt = (index: number): boolean => {
    const path = pathAt(index);

    return path !== undefined && selectedSet.has(path);
  };

  const shapeFor = (index: number): SelectionShape => {
    const before = selectedAt(index - 1);
    const after = selectedAt(index + 1);

    if (before && after) return "middle";
    if (before) return "last";
    if (after) return "first";
    return "single";
  };

  const range = visibleRange(viewport.top, viewport.height, rowCount);
  const drawn = Array.from({ length: range.end - range.start }, (_, step) => range.start + step);
  // The row being renamed stays mounted when scrolled away, so its field keeps
  // its focus and its draft.
  const renamingIndex = renaming === null ? undefined : rowIndexes.get(renaming.entry.path);

  if (renamingIndex !== undefined && (renamingIndex < range.start || renamingIndex >= range.end)) {
    drawn.push(renamingIndex);
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col" onContextMenu={backgroundContextMenu}>
      <ListHeader
        sort={listing.sort}
        columns={columns}
        onSort={onSort}
        onToggleColumn={onToggleColumn}
      />
      <div
        ref={attachList}
        role="listbox"
        aria-label="Files"
        onScroll={measure}
        className={`${empty ? "shrink-0" : "flex-1"} overflow-y-auto py-1 ${dimmed ? "pointer-events-none opacity-60" : ""}`}
      >
        <div className="relative" style={{ height: rowCount * rowHeight }}>
          {drawn.map((index) => {
            const entry = index < offset ? null : (entries[index - offset] as FileEntry);
            const path = entry === null ? PARENT_ROW_PATH : entry.path;

            return (
              <div
                key={path}
                ref={selection.activePath === path ? activeRowRef : null}
                className="absolute inset-x-0"
                style={{ top: index * rowHeight, height: rowHeight }}
              >
                {entry === null ? (
                  <ParentRow
                    selected={selectedSet.has(PARENT_ROW_PATH)}
                    shape={shapeFor(index)}
                    columns={columns}
                    onOpen={onOpenParent}
                  />
                ) : (
                  <FileRow
                    entry={entry}
                    selected={selectedSet.has(entry.path)}
                    shape={shapeFor(index)}
                    renaming={renaming?.entry.path === entry.path ? renaming : null}
                    cut={cutSet.has(entry.path)}
                    menu={menuEnabled}
                    columns={columns}
                    selectionEntries={selectedEntries}
                    onMenuCommand={onMenuCommand}
                    onSelect={onSelect}
                    onOpen={onOpenEntry}
                    onDraft={onDraft}
                    onCommit={onCommit}
                    onCancel={onCancel}
                  />
                )}
              </div>
            );
          })}
        </div>
      </div>
      {empty ? (
        <div className="flex flex-1 items-center justify-center px-8 pb-10 text-[12px] text-muted-foreground">
          No files in this folder
        </div>
      ) : null}
    </div>
  );
}
