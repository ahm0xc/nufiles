import type { ReactElement } from "react";
import { CommandContextMenu } from "./components/commandContextMenu";
import type { FileCommandDefinition, FileCommandId } from "./lib/fileCommands";
import { isFileCommandDisabled } from "./lib/fileCommands";

interface FileContextMenuProps {
  groups: FileCommandDefinition[][];
  selectionCount: number;
  onCommand: (id: FileCommandId) => void;
  children: ReactElement;
}

export function FileContextMenu({
  groups,
  selectionCount,
  onCommand,
  children,
}: FileContextMenuProps): React.JSX.Element {
  return (
    <CommandContextMenu
      groups={groups}
      isDisabled={(id) => isFileCommandDisabled(id, selectionCount)}
      onCommand={onCommand}
    >
      {children}
    </CommandContextMenu>
  );
}
