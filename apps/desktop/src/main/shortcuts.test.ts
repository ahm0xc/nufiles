import { describe, expect, test } from "bun:test";
import type { WebContents } from "electron";
import { filesChannel } from "../shared/files";
import { fileShortcutFor, interceptFileShortcut, setFileShortcutScope } from "./shortcuts";

function input(overrides: Partial<Parameters<typeof fileShortcutFor>[0]> = {}) {
  return {
    type: "keyDown",
    key: "c",
    meta: true,
    control: false,
    alt: false,
    shift: false,
    isAutoRepeat: false,
    ...overrides,
  };
}

function fakeWebContents(): {
  webContents: WebContents;
  sent: Array<{ channel: string; payload: unknown }>;
} {
  const sent: Array<{ channel: string; payload: unknown }> = [];
  const webContents = {
    id: 1,
    send: (channel: string, payload: unknown) => {
      sent.push({ channel, payload });
    },
  } as unknown as WebContents;

  return { webContents, sent };
}

describe("fileShortcutFor", () => {
  test("maps ⌘C/⌘X/⌘V/⌘Z on macOS", () => {
    expect(fileShortcutFor(input(), "darwin")).toBe("copy");
    expect(fileShortcutFor(input({ key: "x" }), "darwin")).toBe("cut");
    expect(fileShortcutFor(input({ key: "v" }), "darwin")).toBe("paste");
    expect(fileShortcutFor(input({ key: "z" }), "darwin")).toBe("undo");
  });

  test("maps ⌘⌥V to a move-paste, but no other key with option", () => {
    expect(fileShortcutFor(input({ key: "v", alt: true }), "darwin")).toBe("paste-move");
    // macOS reports ⌥V as "√"; the physical key still has to identify it.
    expect(fileShortcutFor(input({ key: "√", code: "KeyV", alt: true }), "darwin")).toBe(
      "paste-move",
    );
    expect(fileShortcutFor(input({ key: "c", alt: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ key: "x", alt: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ key: "z", alt: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ key: "ç", code: "KeyC", alt: true }), "darwin")).toBeNull();
  });

  test("ignores the shortcut with extra modifiers", () => {
    expect(fileShortcutFor(input({ shift: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ alt: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ control: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ key: "z", shift: true }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ key: "v", alt: true, shift: true }), "darwin")).toBeNull();
  });

  test("ignores keys without the command modifier, key up and auto repeat", () => {
    expect(fileShortcutFor(input({ meta: false }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ type: "keyUp" }), "darwin")).toBeNull();
    expect(fileShortcutFor(input({ isAutoRepeat: true }), "darwin")).toBeNull();
  });

  test("ignores other keys and other platforms", () => {
    expect(fileShortcutFor(input({ key: "a" }), "darwin")).toBeNull();
    expect(fileShortcutFor(input(), "linux")).toBeNull();
  });
});

describe("interceptFileShortcut", () => {
  test("does nothing until the renderer claims the keys", () => {
    const { webContents, sent } = fakeWebContents();
    let prevented = false;

    expect(interceptFileShortcut(webContents, input(), () => (prevented = true))).toBeUndefined();
    expect(prevented).toBe(false);
    expect(sent).toEqual([]);
  });

  test("prevents the keystroke and forwards the shortcut once claimed", () => {
    const { webContents, sent } = fakeWebContents();
    let prevented = false;

    setFileShortcutScope(webContents, true);

    interceptFileShortcut(webContents, input({ key: "v" }), () => (prevented = true));
    expect(prevented).toBe(true);
    expect(sent).toEqual([{ channel: filesChannel.fileShortcut, payload: "paste" }]);
  });

  test("releases the keys when the scope is dropped", () => {
    const { webContents, sent } = fakeWebContents();

    setFileShortcutScope(webContents, true);
    setFileShortcutScope(webContents, false);

    interceptFileShortcut(webContents, input(), () => undefined);
    expect(sent).toEqual([]);
  });
});
