import type { MouseEvent } from "react";
import type { ContextMenuCommand, ContextMenuGroup } from "../../../shared/files";

export interface CommandDefinition<Id extends string> {
  id: Id;
  label: string;
  /** Electron accelerator string shown beside the label, such as "Cmd+X". */
  accelerator?: string;
  /** A checkbox shows a tick, and the chosen id is handed back still toggled. */
  type?: "checkbox";
  checked?: boolean;
}

/**
 * Opens the command groups as a native menu at the pointer, then hands the
 * chosen id to `onCommand`. Dismissing the menu runs nothing.
 */
export async function openCommandMenu<Id extends string>(
  event: MouseEvent,
  groups: CommandDefinition<Id>[][],
  onCommand: (id: Id) => void,
  isDisabled?: (id: Id) => boolean,
): Promise<void> {
  event.preventDefault();

  const menu: ContextMenuGroup[] = groups.map((group) =>
    group.map((command): ContextMenuCommand => ({
      id: command.id,
      label: command.label,
      enabled: !(isDisabled?.(command.id) ?? false),
      ...(command.accelerator === undefined ? {} : { accelerator: command.accelerator }),
      ...(command.type === undefined ? {} : { type: command.type }),
      ...(command.checked === undefined ? {} : { checked: command.checked }),
    })),
  );

  try {
    const id = await window.api.files.showContextMenu({
      groups: menu,
      x: event.clientX,
      y: event.clientY,
    });

    if (id !== null) {
      onCommand(id as Id);
    }
  } catch {
    // The menu could not be opened, so there is no command to run.
  }
}
