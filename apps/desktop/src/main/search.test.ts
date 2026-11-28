import { afterEach, describe, expect, test } from "bun:test";
import { mkdir, mkdtemp, opendir, rm, symlink, writeFile } from "node:fs/promises";
import type { Dir, Dirent } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { SearchHit, SearchRequest, SearchSummary } from "../shared/search";
import { searchTree } from "./search";

const created: string[] = [];

async function folder(): Promise<string> {
  const root = await mkdtemp(join(tmpdir(), "nufiles-search-"));

  created.push(root);

  return root;
}

/** One tree holding every shape the walk has to get right. */
async function fixture(): Promise<string> {
  const root = await folder();

  await mkdir(join(root, "archive"), { recursive: true });
  await mkdir(join(root, "Tools.app", "Contents"), { recursive: true });
  await mkdir(join(root, "target"), { recursive: true });
  await writeFile(join(root, "Report.pdf"), "pdf");
  await writeFile(join(root, "report-notes.md"), "notes");
  await writeFile(join(root, "archive", "report.zip"), "zip");
  await writeFile(join(root, "archive", ".secret-report.txt"), "hidden");
  await writeFile(join(root, "Tools.app", "Contents", "report-inside.txt"), "inside");
  await writeFile(join(root, "target", "report.png"), "png");
  await symlink(join(root, "archive"), join(root, "linked-archive"), "dir");
  await symlink(join(root, "target", "report.png"), join(root, "link.png"));
  await symlink(root, join(root, "loop"), "dir");

  return root;
}

function request(
  root: string,
  query: string,
  overrides: Partial<SearchRequest> = {},
): SearchRequest {
  return { root, query, limit: 50, budgetMs: 5_000, ...overrides };
}

async function collect(
  search: SearchRequest,
  abortAfterFirstBatch = false,
): Promise<{ hits: SearchHit[]; summary: SearchSummary }> {
  const controller = new AbortController();
  const iterator = searchTree(search, controller.signal);
  const hits: SearchHit[] = [];

  for (;;) {
    const next = await iterator.next();

    if (next.done) {
      return { hits, summary: next.value };
    }

    hits.push(...next.value);

    if (abortAfterFirstBatch) {
      controller.abort();
    }
  }
}

function relativePaths(hits: SearchHit[]): string[] {
  return hits.map((hit) => hit.relativePath).sort();
}

afterEach(async () => {
  await Promise.all(created.splice(0).map((path) => rm(path, { recursive: true, force: true })));
});

describe("searchTree", () => {
  test("finds names by substring, ignoring case", async () => {
    const root = await fixture();
    const { hits, summary } = await collect(request(root, "REPORT"));

    expect(relativePaths(hits)).toEqual([
      "Report.pdf",
      "archive/report.zip",
      "report-notes.md",
      "target/report.png",
    ]);
    expect(summary.truncated).toBe(false);
  });

  test("skips hidden entries and never walks into an app bundle", async () => {
    const root = await fixture();
    const { hits } = await collect(request(root, "report"));

    expect(relativePaths(hits)).not.toContain("archive/.secret-report.txt");
    expect(relativePaths(hits)).not.toContain("Tools.app/Contents/report-inside.txt");
  });

  test("reports an app bundle as an entry without descending", async () => {
    const root = await fixture();
    const { hits } = await collect(request(root, "tools"));

    expect(relativePaths(hits)).toEqual(["Tools.app"]);
    expect(hits[0].kind).toBe("directory");
  });

  test("reports a symlink but never follows it into another tree", async () => {
    const root = await fixture();
    const { hits } = await collect(request(root, "link"));

    expect(relativePaths(hits)).toEqual(["link.png", "linked-archive"]);
    expect(hits.some((hit) => hit.relativePath.startsWith("linked-archive/"))).toBe(false);
  });

  test("keeps the path from the searched root", async () => {
    const root = await fixture();
    const { hits } = await collect(request(root, "report.zip"));

    expect(hits).toHaveLength(1);
    expect(hits[0].relativePath).toBe("archive/report.zip");
    expect(hits[0].path).toBe(join(root, "archive", "report.zip"));
  });

  test("stats only the entries it returns", async () => {
    const root = await fixture();
    const { hits, summary } = await collect(request(root, "report"));

    expect(summary.stats).toBe(hits.length);
    expect(summary.seen).toBeGreaterThan(hits.length);
  });

  test("scores an exact name above a prefix, and a prefix above a substring", async () => {
    const root = await fixture();

    await writeFile(join(root, "report"), "");

    const { hits } = await collect(request(root, "report"));
    const scoreOf = (name: string): number | undefined =>
      hits.find((hit) => hit.name === name)?.score;

    expect(scoreOf("report")).toBe(0);
    expect(scoreOf("Report.pdf")).toBe(1);
    expect(scoreOf("report-notes.md")).toBe(1);
  });

  test("stops at the limit and says so", async () => {
    const root = await fixture();
    const { hits, summary } = await collect(request(root, "report", { limit: 2 }));

    expect(hits).toHaveLength(2);
    expect(summary.truncated).toBe(true);
  });

  test("stops when the budget runs out and says so", async () => {
    const root = await fixture();
    const { hits, summary } = await collect(request(root, "report", { budgetMs: 0 }));

    expect(hits).toHaveLength(0);
    expect(summary.truncated).toBe(true);
  });

  test("matches nothing for an empty query and does not walk", async () => {
    const root = await fixture();
    const { hits, summary } = await collect(request(root, "   "));

    expect(hits).toHaveLength(0);
    expect(summary.seen).toBe(0);
  });

  test("stops on an aborted signal without yielding anything", async () => {
    const root = await fixture();
    const controller = new AbortController();
    controller.abort();

    const iterator = searchTree(request(root, "report"), controller.signal);
    const next = await iterator.next();

    expect(next.done).toBe(true);
    expect(next.done && next.value.seen).toBe(0);
  });

  test("stops after the batch in flight when the caller aborts", async () => {
    const root = await folder();

    await Promise.all(
      Array.from({ length: 60 }, (_, index) => writeFile(join(root, `filler-${index}.txt`), "")),
    );

    const { hits } = await collect(request(root, "filler"), true);

    // The first batch can be smaller than 25 when the 60 ms interval flushes
    // before the size does, so what matters is that the walk stopped early.
    expect(hits.length).toBeGreaterThan(0);
    expect(hits.length).toBeLessThan(60);
  });

  test("skips a folder that fails mid-read and finishes the walk", async () => {
    const root = await fixture();

    await mkdir(join(root, "fragile"));

    let closes = 0;
    const fragile = {
      async *[Symbol.asyncIterator](): AsyncGenerator<Dirent> {
        yield { name: "report-fragile.txt" } as Dirent;
        throw new Error("the read failed");
      },
      close: async (): Promise<void> => {
        closes += 1;
      },
    } as unknown as Dir;

    const open = (path: string): Promise<Dir> =>
      path === join(root, "fragile") ? Promise.resolve(fragile) : opendir(path);

    const iterator = searchTree(request(root, "report"), new AbortController().signal, open);
    const hits: SearchHit[] = [];
    let summary = { truncated: false, seen: 0, stats: 0 };

    for (;;) {
      const next = await iterator.next();

      if (next.done) {
        summary = next.value;
        break;
      }

      hits.push(...next.value);
    }

    expect(relativePaths(hits)).toContain("archive/report.zip");
    expect(summary.truncated).toBe(false);
    expect(closes).toBe(1);
  });
});
