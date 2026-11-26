import { Fragment } from "react";
import type { ReactElement } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuGroup,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuTrigger,
} from "./components/ui/contextMenu";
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
    <ContextMenu>
      <ContextMenuTrigger render={children} />
      <ContextMenuContent>
        {groups.map((group, index) => (
          <Fragment key={group[0].id}>
            {index > 0 ? <ContextMenuSeparator /> : null}
            <ContextMenuGroup>
              {group.map((command) => {
                const Icon = command.icon;

                return (
                  <ContextMenuItem
                    key={command.id}
                    disabled={isFileCommandDisabled(command.id, selectionCount)}
                    variant={command.variant}
                    onClick={() => onCommand(command.id)}
                  >
                    <Icon />
                    <span>{command.label}</span>
                    {command.shortcut ? (
                      <ContextMenuShortcut>{command.shortcut}</ContextMenuShortcut>
                    ) : null}
                  </ContextMenuItem>
                );
              })}
            </ContextMenuGroup>
          </Fragment>
        ))}
      </ContextMenuContent>
    </ContextMenu>
  );
}
