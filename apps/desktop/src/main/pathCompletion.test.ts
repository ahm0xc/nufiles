import { afterEach, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import {
  completePath,
  expandPath,
  resolvePathTarget,
  splitCompletionInput,
} from "./pathCompletion";

const created: string[] = [];

async function folder(): Promise<string> {
  const root = await mkdtemp(join(tmpdir(), "nufiles-completion-"));

  created.push(root);

  return root;
}

/** The folder shape the completion tests read, plus the home used for `~`. */
async function fixture(): Promise<{ root: string; home: string }> {
  const root = await folder();
  const home = await folder();

  await mkdir(join(root, "Alpha", "Inner"), { recursive: true });
  await mkdir(join(root, "alpine"));
  await mkdir(join(root, "beta"));
  await mkdir(join(root, ".hidden"));
  await writeFile(join(root, "notes.txt"), "not a folder");
  await symlink(join(root, "Alpha"), join(root, "link"), "dir");

  return { root, home };
}

afterEach(async () => {
  await Promise.all(created.splice(0).map((path) => rm(path, { recursive: true, force: true })));
});

describe("expandPath", () => {
  test("resolves relative paths against the open folder", () => {
    expect(expandPath("", "/base", "/home/me")).toBe("/base");
    expect(expandPath("Documents", "/base", "/home/me")).toBe("/base/Documents");
    expect(expandPath("../up", "/base/inner", "/home/me")).toBe("/base/up");
  });

  test("expands a leading tilde to the home folder", () => {
    expect(expandPath("~", "/base", "/home/me")).toBe("/home/me");
    expect(expandPath("~/Documents", "/base", "/home/me")).toBe("/home/me/Documents");
    expect(expandPath("~/", "/base", "/home/me")).toBe("/home/me");
  });

  test("keeps absolute paths", () => {
    expect(expandPath("/etc", "/base", "/home/me")).toBe("/etc");
  });
});

describe("splitCompletionInput", () => {
  const base = "/base";
  const home = "/home/me";

  test("completes the last segment inside its folder", () => {
    expect(splitCompletionInput("", base, home)).toEqual({ directory: "/base", prefix: "" });
    expect(splitCompletionInput("Doc", base, home)).toEqual({
      directory: "/base",
      prefix: "Doc",
    });
    expect(splitCompletionInput("/Us", base, home)).toEqual({ directory: "/", prefix: "Us" });
    expect(splitCompletionInput("~/Doc", base, home)).toEqual({
      directory: "/home/me",
      prefix: "Doc",
    });
  });

  test("a trailing slash lists the folder itself", () => {
    expect(splitCompletionInput("/Users/", base, home)).toEqual({
      directory: "/Users",
      prefix: "",
    });
    expect(splitCompletionInput("ap/", base, home)).toEqual({ directory: "/base/ap", prefix: "" });
    expect(splitCompletionInput("~/", base, home)).toEqual({ directory: "/home/me", prefix: "" });
  });

  test("lists the home folder when only the tilde is typed", () => {
    expect(splitCompletionInput("~", base, home)).toEqual({ directory: "/home/me", prefix: "" });
  });

  test("dot segments list the folder they land on", () => {
    expect(splitCompletionInput("..", base, home)).toEqual({ directory: "/", prefix: "" });
    expect(splitCompletionInput("/base/inner/..", base, home)).toEqual({
      directory: "/base",
      prefix: "",
    });
  });
});

describe("completePath", () => {
  test("lists matching folders, sorted, without files or hidden folders", async () => {
    const { root, home } = await fixture();
    const result = await completePath("", root, home);

    expect(result.directory).toBe(root);
    expect(result.entries.map((entry) => entry.name)).toEqual(["Alpha", "alpine", "beta", "link"]);
  });

  test("filters by a case-insensitive prefix", async () => {
    const { root, home } = await fixture();

    expect((await completePath("al", root, home)).entries.map((entry) => entry.name)).toEqual([
      "Alpha",
      "alpine",
    ]);
    expect((await completePath("ALP", root, home)).entries.map((entry) => entry.name)).toEqual([
      "Alpha",
      "alpine",
    ]);
    expect((await completePath("be", root, home)).entries.map((entry) => entry.name)).toEqual([
      "beta",
    ]);
  });

  test("lists the children of a folder written with a trailing slash", async () => {
    const { root, home } = await fixture();
    const result = await completePath(`${join(root, "Alpha")}/`, root, home);

    expect(result.directory).toBe(join(root, "Alpha"));
    expect(result.entries.map((entry) => entry.name)).toEqual(["Inner"]);
  });

  test("shows hidden folders only when the prefix asks for them", async () => {
    const { root, home } = await fixture();

    expect((await completePath(".h", root, home)).entries.map((entry) => entry.name)).toEqual([
      ".hidden",
    ]);
  });

  test("resolves a tilde path against the home folder", async () => {
    const { root, home } = await fixture();
    await mkdir(join(home, "Documents"));

    const result = await completePath("~/Doc", root, home);

    expect(result.entries.map((entry) => entry.path)).toEqual([join(home, "Documents")]);
  });

  test("reports an unreadable folder instead of failing", async () => {
    const { root, home } = await fixture();
    const result = await completePath(`${join(root, "missing")}/`, root, home);

    expect(result).toEqual({ directory: null, entries: [] });
  });
});

describe("resolvePathTarget", () => {
  test("resolves a folder and a file", async () => {
    const { root, home } = await fixture();

    expect(await resolvePathTarget(join(root, "Alpha"), root, home)).toEqual({
      ok: true,
      target: { path: join(root, "Alpha"), kind: "directory" },
    });
    expect(await resolvePathTarget(join(root, "notes.txt"), root, home)).toEqual({
      ok: true,
      target: { path: join(root, "notes.txt"), kind: "file" },
    });
  });

  test("resolves relative and tilde paths", async () => {
    const { root, home } = await fixture();
    await mkdir(join(home, "Documents"));

    expect(await resolvePathTarget("Alpha", root, home)).toEqual({
      ok: true,
      target: { path: resolve(root, "Alpha"), kind: "directory" },
    });
    expect(await resolvePathTarget("~/Documents", root, home)).toEqual({
      ok: true,
      target: { path: join(home, "Documents"), kind: "directory" },
    });
  });

  test("explains why a path cannot be opened", async () => {
    const { root, home } = await fixture();

    expect(await resolvePathTarget("", root, home)).toEqual({
      ok: false,
      message: "Type a path to open.",
    });
    expect(await resolvePathTarget(join(root, "missing"), root, home)).toEqual({
      ok: false,
      message: "That path doesn't exist.",
    });
    expect(await resolvePathTarget(join(root, "notes.txt", "inside"), root, home)).toEqual({
      ok: false,
      message: "That path is not a folder.",
    });
  });
});
