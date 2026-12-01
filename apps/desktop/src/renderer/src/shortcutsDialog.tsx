/* oxlint-disable jsx-a11y/prefer-tag-over-role, jsx-a11y/no-static-element-interactions, jsx-a11y/no-noninteractive-element-interactions -- the card is a modal overlay; Escape and the backdrop own dismissal */
import { useEffect } from "react";
import { Keycap } from "./keycap";

interface Shortcut {
  keys: string[];
  label: string;
}

interface ShortcutGroup {
  title: string;
  shortcuts: Shortcut[];
}

const groups: ShortcutGroup[] = [
  {
    title: "Navigate",
    shortcuts: [
      { keys: ["↑", "↓"], label: "Move" },
      { keys: ["⇧↑", "⇧↓"], label: "Extend selection" },
      { keys: ["→"], label: "Open folder" },
      { keys: ["←"], label: "Up a folder" },
      { keys: ["⌘[", "⌘]"], label: "Back and forward" },
      { keys: ["⌘⇧G"], label: "Go to folder" },
      { keys: ["⌘F"], label: "Search" },
      { keys: ["Type"], label: "Jump to an item" },
    ],
  },
  {
    title: "Files",
    shortcuts: [
      { keys: ["Space"], label: "Quick Look" },
      { keys: ["Return"], label: "Rename" },
      { keys: ["⌘↵"], label: "Actions menu" },
      { keys: ["⌘C"], label: "Copy" },
      { keys: ["⌘X"], label: "Cut" },
      { keys: ["⌘V"], label: "Paste" },
      { keys: ["⌘⌥V"], label: "Move here" },
      { keys: ["⌘⌫"], label: "Move to Trash" },
      { keys: ["⌘Z"], label: "Undo" },
    ],
  },
  {
    title: "View",
    shortcuts: [
      { keys: ["⌘S"], label: "Toggle sidebar" },
      { keys: ["⌘⇧."], label: "Show hidden files" },
      { keys: ["⌘J"], label: "Toggle terminal" },
      { keys: ["⌘/"], label: "Keyboard shortcuts" },
      { keys: ["esc"], label: "Close a dialog" },
    ],
  },
];

/** The shortcut cheatsheet, opened with ⌘/ and closed with Escape. */
export function ShortcutsDialog({ onClose }: { onClose: () => void }): React.JSX.Element {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key !== "Escape") {
        return;
      }

      event.preventDefault();
      onClose();
    };

    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/25 px-6 pt-[12vh] dark:bg-black/55"
      onMouseDown={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="shortcuts-dialog-title"
        className="w-full max-w-[640px] overflow-hidden rounded-xl border border-border bg-card shadow-[0_24px_70px_-24px_rgba(15,23,42,0.5)] dark:shadow-[0_24px_70px_-24px_rgba(0,0,0,0.85)]"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <div className="flex items-baseline justify-between border-b border-border px-5 py-3">
          <h2 id="shortcuts-dialog-title" className="text-[14px] font-medium text-card-foreground">
            Keyboard shortcuts
          </h2>
          <span className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
            <Keycap>esc</Keycap>
            <span>close</span>
          </span>
        </div>

        <div className="grid grid-cols-1 gap-x-8 gap-y-6 p-5 sm:grid-cols-2">
          {groups.map((group) => (
            <section key={group.title}>
              <h3 className="text-[11px] font-medium text-muted-foreground">{group.title}</h3>
              <dl className="mt-2 flex flex-col">
                {group.shortcuts.map((shortcut) => (
                  <div
                    key={shortcut.label}
                    className="flex items-center justify-between gap-4 py-[3px]"
                  >
                    <dt className="text-[13px] text-foreground">{shortcut.label}</dt>
                    <dd className="flex shrink-0 items-center gap-1">
                      {shortcut.keys.map((key) => (
                        <Keycap key={key}>{key}</Keycap>
                      ))}
                    </dd>
                  </div>
                ))}
              </dl>
            </section>
          ))}
        </div>
      </div>
    </div>
  );
}
