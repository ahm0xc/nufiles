import { Fragment } from "react";
import type { ReactElement } from "react";
import type { LucideIcon } from "lucide-react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuGroup,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuTrigger,
} from "./ui/contextMenu";

export interface CommandDefinition<Id extends string> {
  id: Id;
  label: string;
  icon: LucideIcon;
  shortcut?: string;
  variant?: "destructive";
}

interface CommandContextMenuProps<Id extends string> {
  groups: CommandDefinition<Id>[][];
  isDisabled?: (id: Id) => boolean;
  onCommand: (id: Id) => void;
  children: ReactElement;
}

/** Renders grouped command items into a right-click menu for any row. */
export function CommandContextMenu<Id extends string>({
  groups,
  isDisabled,
  onCommand,
  children,
}: CommandContextMenuProps<Id>): React.JSX.Element {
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
                    disabled={isDisabled?.(command.id) ?? false}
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
