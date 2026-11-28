/* oxlint-disable jsx-a11y/no-noninteractive-element-interactions -- the Favorites group is a drop target for folders */
import { Fragment, useRef, useState } from "react";
import { AppWindow, Cloud, Download, Film, Folder, HardDrive, House, Monitor } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { Favorite, FavoriteKind } from "../../shared/favorites";
import type { LocationEntry, LocationKind } from "../../shared/locations";
import { menuAnchorOf, openCommandMenu } from "./lib/commandMenu";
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

const locationIcons: Record<LocationKind, LucideIcon> = {
  icloud: Cloud,
  volume: HardDrive,
};

/** Marks a drag that started on a sidebar row, so a drop can reorder it. */
const favoriteDragType = "application/x-nufiles-favorite";

const rowClass =
  "flex h-8 shrink-0 items-center gap-2.5 rounded-md px-2 text-left text-[13px] text-sidebar-foreground outline-none transition-colors duration-150 ease-out-quart";

function DropSlot({ active }: { active: boolean }): React.JSX.Element {
  return (
    <div
      aria-hidden="true"
      className={`h-0.5 shrink-0 rounded-full ${active ? "bg-primary" : "bg-transparent"}`}
    />
  );
}

function GroupHeader({ label }: { label: string }): React.JSX.Element {
  return (
    <div className="shrink-0 px-2 pt-5 pb-1.5 text-[11px] font-medium text-muted-foreground">
      {label}
    </div>
  );
}

/** The same row shape for a favorite and for a location. */
function SidebarRow({
  icon: Icon,
  label,
  active = false,
  onClick,
  ...button
}: Omit<
  React.ComponentProps<"button">,
  "children" | "className" | "onClick" | "tabIndex" | "type"
> & {
  icon: LucideIcon;
  label: string;
  active?: boolean;
  onClick: (event: React.MouseEvent<HTMLButtonElement>) => void;
}): React.JSX.Element {
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-current={active ? "page" : undefined}
      {...button}
      onClick={(event) => {
        onClick(event);
        // Keep the document focused so file shortcuts keep working.
        event.currentTarget.blur();
      }}
      className={`${rowClass} ${
        active
          ? "bg-sidebar-accent text-foreground"
          : "hover:bg-sidebar-accent/60 hover:text-foreground"
      }`}
    >
      <Icon className="size-4 shrink-0" strokeWidth={1.5} />
      <span className="truncate">{label}</span>
    </button>
  );
}

interface SidebarProps {
  favorites: Favorite[];
  locations: LocationEntry[];
  activePath: string | null;
  disabled: boolean;
  onOpen: (path: string) => void;
  onMove: (path: string, toIndex: number) => void;
  onAddFolders: (paths: string[], index: number) => void;
  onCommand: (id: FavoriteCommandId, favorite: Favorite) => void;
  onRestoreDefaults: () => void;
}

export function Sidebar({
  favorites,
  locations,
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
  const favoritesRef = useRef<HTMLDivElement>(null);

  /**
   * Insertion slot under the pointer. Measuring the rows instead of the hovered
   * element keeps the gaps, the padding and the trailing drop area from reading
   * as "append at the end".
   */
  const indexAt = (clientY: number): number => {
    const rows = favoritesRef.current?.querySelectorAll<HTMLElement>("[data-favorite-row]");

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
    <aside className="flex w-60 shrink-0 flex-col border-r border-sidebar-border bg-sidebar">
      <div className="h-11 shrink-0 [app-region:drag]" />
      <nav
        className={`flex flex-1 flex-col overflow-y-auto px-2.5 pt-1 pb-2 ${disabled ? "pointer-events-none opacity-60" : ""}`}
      >
        <GroupHeader label="Favorites" />
        <div
          ref={favoritesRef}
          onDragOver={over}
          onDragLeave={(event) => {
            if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
              setDropIndex(null);
            }
          }}
          onDrop={finish}
          className="flex flex-col"
        >
          {favorites.map((favorite, index) => (
            <Fragment key={favorite.path}>
              <DropSlot active={dropIndex === index} />
              <SidebarRow
                icon={icons[favorite.kind]}
                label={favorite.label}
                active={activePath === favorite.path}
                data-favorite-row=""
                draggable={!disabled}
                onContextMenu={(event) => {
                  event.preventDefault();
                  openCommandMenu(menuAnchorOf(event), favoriteCommandGroups, (id) =>
                    onCommand(id, favorite),
                  );
                }}
                onDragStart={(event) => {
                  event.dataTransfer.effectAllowed = "move";
                  event.dataTransfer.setData(favoriteDragType, favorite.path);
                  setDragging(favorite.path);
                }}
                onDragEnd={() => {
                  setDragging(null);
                  setDropIndex(null);
                }}
                onClick={() => onOpen(favorite.path)}
              />
            </Fragment>
          ))}
          <DropSlot active={dropIndex === favorites.length} />
          {/* Room under the rows so a drop that misses the folder still adds it. */}
          <div aria-hidden="true" className="h-2 shrink-0" />
        </div>

        <GroupHeader label="Locations" />
        <div className="flex flex-col gap-0.5">
          {locations.map((location) => (
            <SidebarRow
              key={location.path}
              icon={locationIcons[location.kind]}
              label={location.label}
              active={activePath === location.path}
              onClick={() => onOpen(location.path)}
            />
          ))}
        </div>

        <div
          className="flex-1"
          onContextMenu={(event) => {
            event.preventDefault();
            openCommandMenu(menuAnchorOf(event), sidebarCommandGroups, () => onRestoreDefaults());
          }}
        />
      </nav>
    </aside>
  );
}
