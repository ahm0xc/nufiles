import { Menu } from "electron";
import type { BrowserWindow, MenuItemConstructorOptions } from "electron";
import type { ContextMenuRequest } from "../shared/files";

/** Opens a native menu at the pointer and resolves with the id the user picked. */
export function showContextMenu(
  window: BrowserWindow | null,
  request: ContextMenuRequest,
): Promise<string | null> {
  return new Promise((resolve) => {
    let picked: string | null = null;
    const template: MenuItemConstructorOptions[] = [];

    request.groups.forEach((group, index) => {
      if (index > 0) {
        template.push({ type: "separator" });
      }

      for (const command of group) {
        template.push({
          label: command.label,
          enabled: command.enabled,
          ...(command.accelerator === undefined ? {} : { accelerator: command.accelerator }),
          ...(command.type === undefined ? {} : { type: command.type }),
          ...(command.checked === undefined ? {} : { checked: command.checked }),
          click: () => {
            picked = command.id;
          },
        });
      }
    });

    Menu.buildFromTemplate(template).popup({
      ...(window === null ? {} : { window }),
      x: Math.round(request.x),
      y: Math.round(request.y),
      callback: () => resolve(picked),
    });
  });
}
