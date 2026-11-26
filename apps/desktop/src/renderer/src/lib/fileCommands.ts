import {
  ClipboardPaste,
  Copy,
  CopyPlus,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Link,
  Pencil,
  Scissors,
  Terminal,
  Trash2,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { FileEntry } from "../../../shared/files";

export type FileCommandId =
  | "open"
  | "open-terminal"
  | "reveal"
  | "cut"
  | "copy"
  | "duplicate"
  | "rename"
  | "copy-path"
  | "trash"
  | "new-folder"
  | "paste";

export interface FileCommandDefinition {
  id: FileCommandId;
  label: string;
  icon: LucideIcon;
  shortcut?: string;
  variant?: "destructive";
}

export type MenuTarget =
  | { kind: "selection"; entries: FileEntry[] }
  | { kind: "background"; directory: string };

export const entryCommandGroups: FileCommandDefinition[][] = [
  [
    { id: "open", label: "Open", icon: FolderOpen },
    { id: "open-terminal", label: "Open in Terminal", icon: Terminal },
    { id: "reveal", label: "Reveal in Finder", icon: FolderSearch },
  ],
  [
    { id: "cut", label: "Cut", icon: Scissors, shortcut: "⌘X" },
    { id: "copy", label: "Copy", icon: Copy, shortcut: "⌘C" },
    { id: "duplicate", label: "Duplicate", icon: CopyPlus },
    { id: "rename", label: "Rename", icon: Pencil, shortcut: "↩" },
  ],
  [{ id: "copy-path", label: "Copy Path", icon: Link }],
  [
    {
      id: "trash",
      label: "Move to Trash",
      icon: Trash2,
      shortcut: "⌘⌫",
      variant: "destructive",
    },
  ],
];

export const backgroundCommandGroups: FileCommandDefinition[][] = [
  [
    { id: "new-folder", label: "New Folder", icon: FolderPlus },
    { id: "paste", label: "Paste", icon: ClipboardPaste, shortcut: "⌘V" },
  ],
  [
    { id: "reveal", label: "Reveal in Finder", icon: FolderSearch },
    { id: "open-terminal", label: "Open in Terminal", icon: Terminal },
  ],
];

export function isFileCommandDisabled(id: FileCommandId, selectionCount: number): boolean {
  return id === "rename" && selectionCount !== 1;
}
