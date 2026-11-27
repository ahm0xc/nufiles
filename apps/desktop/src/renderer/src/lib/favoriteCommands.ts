import { FolderOpen, FolderSearch, Link, RotateCcw, Terminal, Trash2 } from "lucide-react";
import type { CommandDefinition } from "../components/commandContextMenu";

export type FavoriteCommandId =
  | "open"
  | "reveal"
  | "open-terminal"
  | "copy-path"
  | "remove"
  | "restore-defaults";

export type FavoriteCommandDefinition = CommandDefinition<FavoriteCommandId>;

export const favoriteCommandGroups: FavoriteCommandDefinition[][] = [
  [
    { id: "open", label: "Open", icon: FolderOpen },
    { id: "reveal", label: "Reveal in Finder", icon: FolderSearch },
    { id: "open-terminal", label: "Open in Terminal", icon: Terminal },
  ],
  [{ id: "copy-path", label: "Copy Path", icon: Link }],
  [
    {
      id: "remove",
      label: "Remove from Sidebar",
      icon: Trash2,
      variant: "destructive",
    },
  ],
];

/** Right-click menu for the empty space under the favorites. */
export const sidebarCommandGroups: FavoriteCommandDefinition[][] = [
  [{ id: "restore-defaults", label: "Restore Default Items", icon: RotateCcw }],
];
