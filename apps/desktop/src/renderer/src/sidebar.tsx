/* oxlint-disable jsx-a11y/no-noninteractive-element-interactions -- the whole sidebar is a drop target for folders */
import { Fragment, useRef, useState } from "react";
import { AppWindow, Download, Film, Folder, House, Monitor } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { Favorite, FavoriteKind } from "../../shared/favorites";
import { CommandContextMenu } from "./components/commandContextMenu";
import { dropIndexAt } from "./lib/dropIndex";
import { takeDraggedPaths } from "./lib/dragSource";
import { favoriteCommandGroups, sidebarCommandGroups } from "./lib/favoriteCommands";
import type { FavoriteCommandId } from "./lib/favoriteCommands";

const icons: Record<FavoriteKind, LucideIcon> = {
  home: House,
  documents: Folder,
  downloads: Download,
  applications: AppWindow,
  desktop: Monitor,
  movies: Film,
  folder: Folder,
};

/** Marks a drag that started on a sidebar row, so a drop can reorder it. */
const favoriteDragType = "application/x-nufiles-favorite";

function DropSlot({ active }: { active: boolean }): React.JSX.Element {
  return (
    <div
      aria-hidden="true"
      className={`h-0.5 shrink-0 rounded-full ${active ? "bg-primary" : "bg-transparent"}`}
    />
  );
}

interface SidebarProps {
  favorites: Favorite[];
  activePath: string | null;
  disabled: boolean;
  onOpen: (favorite: Favorite) => void;
  onMove: (path: string, toIndex: number) => void;
  onAddFolders: (paths: string[], index: number) => void;
  onCommand: (id: FavoriteCommandId, favorite: Favorite) => void;
  onRestoreDefaults: () => void;
}

export function Sidebar({
  favorites,
  activePath,
  disabled,
  onOpen,
  onMove,
  onAddFolders,
  onCommand,
  onRestoreDefaults,
}: SidebarProps): React.JSX.Element {
  const [dragging, setDragging] = useState<string | null>(null);
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const navRef = useRef<HTMLElement>(null);

  /**
   * Insertion slot under the pointer. Measuring the rows instead of the hovered
   * element keeps the gaps, the padding and the empty area below the list from
   * reading as "append at the end".
   */
  const indexAt = (clientY: number): number => {
    const rows = navRef.current?.querySelectorAll<HTMLElement>("[data-favorite-row]");

    return rows === undefined
      ? 0
      : dropIndexAt(
          [...rows].map((row) => row.getBoundingClientRect()),
          clientY,
        );
  };

  const over = (event: React.DragEvent): void => {
    if (disabled) {
      return;
    }

    event.preventDefault();
    event.dataTransfer.dropEffect = dragging === null ? "copy" : "move";
    setDropIndex(indexAt(event.clientY));
  };

  const finish = (event: React.DragEvent): void => {
    if (disabled) {
      return;
    }

    event.preventDefault();
    setDragging(null);
    setDropIndex(null);

    const index = indexAt(event.clientY);
    const reordered = event.dataTransfer.getData(favoriteDragType);

    if (reordered !== "") {
      onMove(reordered, index);
      return;
    }

    const dropped = [...event.dataTransfer.files]
      .map((file) => window.api.files.pathForFile(file))
      .filter((path): path is string => path !== null);
    // Dropping back into our own window can come without the file list, so the
    // file browser's last native drag is the fallback.
    const paths = dropped.length > 0 ? dropped : takeDraggedPaths();

    if (paths.length > 0) {
      onAddFolders(paths, index);
    }
  };

  return (
    <aside className="flex w-56 shrink-0 flex-col border-r border-sidebar-border bg-sidebar">
      <div className="h-10 shrink-0 [app-region:drag]" />
      <nav
        ref={navRef}
        onDragOver={over}
        onDragLeave={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
            setDropIndex(null);
          }
        }}
        onDrop={finish}
        className={`flex flex-1 flex-col px-2 pb-2 ${disabled ? "pointer-events-none opacity-60" : ""}`}
      >
        {favorites.map((favorite, index) => {
          const Icon = icons[favorite.kind];
          const active = favorite.path === activePath;

          return (
            <Fragment key={favorite.path}>
              <DropSlot active={dropIndex === index} />
              <CommandContextMenu
                groups={favoriteCommandGroups}
                onCommand={(id) => onCommand(id, favorite)}
              >
                <button
                  type="button"
                  tabIndex={-1}
                  data-favorite-row=""
                  draggable={!disabled}
                  aria-current={active ? "page" : undefined}
                  onDragStart={(event) => {
                    event.dataTransfer.effectAllowed = "move";
                    event.dataTransfer.setData(favoriteDragType, favorite.path);
                    setDragging(favorite.path);
                  }}
                  onDragEnd={() => {
                    setDragging(null);
                    setDropIndex(null);
                  }}
                  onClick={(event) => {
                    onOpen(favorite);
                    // Keep the document focused so file shortcuts keep working.
                    event.currentTarget.blur();
                  }}
                  className={`flex h-8 shrink-0 items-center gap-2.5 rounded-md px-2.5 text-left text-[13px] outline-none ${
                    active
                      ? "bg-sidebar-accent text-sidebar-foreground"
                      : "text-sidebar-foreground/75 hover:bg-sidebar-accent/60 hover:text-sidebar-foreground"
                  }`}
                >
                  <Icon className="size-4 shrink-0" strokeWidth={1.75} />
                  <span className="truncate">{favorite.label}</span>
                </button>
              </CommandContextMenu>
            </Fragment>
          );
        })}
        <DropSlot active={dropIndex === favorites.length} />
        <CommandContextMenu groups={sidebarCommandGroups} onCommand={() => onRestoreDefaults()}>
          <div className="flex-1" />
        </CommandContextMenu>
      </nav>
    </aside>
  );
}
