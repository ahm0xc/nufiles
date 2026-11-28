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

/** Where the menu opens, in window coordinates. */
export interface MenuAnchor {
  x: number;
  y: number;
}

/**
 * Opens the command groups as a native menu at `anchor`, then hands the
 * chosen id to `onCommand`. Dismissing the menu runs nothing.
 */
export async function openCommandMenu<Id extends string>(
  anchor: MenuAnchor,
  groups: CommandDefinition<Id>[][],
  onCommand: (id: Id) => void,
  isDisabled?: (id: Id) => boolean,
): Promise<void> {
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
      x: anchor.x,
      y: anchor.y,
    });

    if (id !== null) {
      onCommand(id as Id);
    }
  } catch {
    // The menu could not be opened, so there is no command to run.
  }
}

/** The pointer position a mouse event asks the menu to open at. */
export function menuAnchorOf(event: { clientX: number; clientY: number }): MenuAnchor {
  return { x: event.clientX, y: event.clientY };
}
