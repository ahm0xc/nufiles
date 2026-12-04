import { describe, expect, test } from "bun:test";
import { backgroundCommandGroups, entryCommandGroups } from "./fileCommands";

describe("command menu properties", () => {
  // 6610b0c: "Keep Enter from firing Rename inside the command menu".
  test("no command in a menu is bound to Enter, and no menu lists a command twice", () => {
    for (const groups of [entryCommandGroups, backgroundCommandGroups]) {
      const commands = groups.flat();

      expect(new Set(commands.map((command) => command.id)).size).toBe(commands.length);

      for (const command of commands) {
        expect(command.accelerator ?? "").not.toMatch(/(^|\+)(enter|return)$/i);
      }
    }
  });
});
