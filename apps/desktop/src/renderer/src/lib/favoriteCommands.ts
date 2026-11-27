import type { CommandDefinition } from "./commandMenu";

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
    { id: "open", label: "Open" },
    { id: "reveal", label: "Reveal in Finder" },
    { id: "open-terminal", label: "Open in Terminal" },
  ],
  [{ id: "copy-path", label: "Copy Path" }],
  [{ id: "remove", label: "Remove from Sidebar" }],
];

/** Right-click menu for the empty space under the favorites. */
export const sidebarCommandGroups: FavoriteCommandDefinition[][] = [
  [{ id: "restore-defaults", label: "Restore Default Items" }],
];
