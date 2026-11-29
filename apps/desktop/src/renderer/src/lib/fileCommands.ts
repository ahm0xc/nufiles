import type { CommandDefinition } from "./commandMenu";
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
  | "paste"
  | "paste-move";

export type FileCommandDefinition = CommandDefinition<FileCommandId>;

export type MenuTarget =
  | { kind: "selection"; entries: FileEntry[] }
  | { kind: "background"; directory: string };

export const entryCommandGroups: FileCommandDefinition[][] = [
  [
    { id: "open", label: "Open" },
    { id: "open-terminal", label: "Open in Terminal" },
    { id: "reveal", label: "Reveal in Finder" },
  ],
  [
    { id: "cut", label: "Cut", accelerator: "Cmd+X" },
    { id: "copy", label: "Copy", accelerator: "Cmd+C" },
    { id: "duplicate", label: "Duplicate" },
    // No accelerator: a native menu treats every accelerator as a key
    // equivalent while it is open, so "Enter" here would fire Rename instead
    // of choosing the highlighted item. Enter already renames in the list.
    { id: "rename", label: "Rename" },
  ],
  [{ id: "copy-path", label: "Copy Path" }],
  [{ id: "trash", label: "Move to Trash", accelerator: "Cmd+Backspace" }],
];

export const backgroundCommandGroups: FileCommandDefinition[][] = [
  [
    { id: "new-folder", label: "New Folder" },
    { id: "paste", label: "Paste", accelerator: "Cmd+V" },
    { id: "paste-move", label: "Move Item Here", accelerator: "Cmd+Alt+V" },
  ],
  [
    { id: "reveal", label: "Reveal in Finder" },
    { id: "open-terminal", label: "Open in Terminal" },
  ],
];

export function isFileCommandDisabled(id: FileCommandId, selectionCount: number): boolean {
  return id === "rename" && selectionCount !== 1;
}
