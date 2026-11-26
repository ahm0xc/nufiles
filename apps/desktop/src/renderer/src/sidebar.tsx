import { AppWindow, Download, Film, Folder, House, Monitor } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { Favorite, FavoriteId } from "../../shared/favorites";

const icons: Record<FavoriteId, LucideIcon> = {
  home: House,
  documents: Folder,
  downloads: Download,
  applications: AppWindow,
  desktop: Monitor,
  movies: Film,
};

interface SidebarProps {
  favorites: Favorite[];
  activePath: string | null;
  disabled: boolean;
  onOpen: (favorite: Favorite) => void;
}

export function Sidebar({
  favorites,
  activePath,
  disabled,
  onOpen,
}: SidebarProps): React.JSX.Element {
  return (
    <aside className="flex w-56 shrink-0 flex-col border-r border-sidebar-border bg-sidebar">
      <div className="h-10 shrink-0 [app-region:drag]" />
      <nav
        className={`flex flex-col gap-0.5 px-2 pb-2 ${disabled ? "pointer-events-none opacity-60" : ""}`}
      >
        {favorites.map((favorite) => {
          const Icon = icons[favorite.id];
          const active = favorite.path === activePath;

          return (
            <button
              key={favorite.id}
              type="button"
              tabIndex={-1}
              aria-current={active ? "page" : undefined}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onOpen(favorite)}
              className={`flex h-8 items-center gap-2.5 rounded-md px-2.5 text-[13px] outline-none ${
                active
                  ? "bg-sidebar-accent text-sidebar-foreground"
                  : "text-sidebar-foreground/75 hover:bg-sidebar-accent/60 hover:text-sidebar-foreground"
              }`}
            >
              <Icon className="size-4 shrink-0" strokeWidth={1.75} />
              <span className="truncate">{favorite.label}</span>
            </button>
          );
        })}
      </nav>
    </aside>
  );
}
