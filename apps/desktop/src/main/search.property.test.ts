import { afterAll, describe, expect, test } from "bun:test";
import * as fc from "fast-check";
import { mkdir, mkdtemp, readdir, rm, writeFile } from "node:fs/promises";
import type { Dirent } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { isAppBundleName } from "../shared/files";
import { scoreName } from "../shared/search";
import type { SearchHit, SearchSummary } from "../shared/search";
import { searchTree } from "./search";

interface Node {
  name: string;
  children: Node[] | null;
}

const fileName = fc.constantFrom(
  "report.txt",
  "Report.pdf",
  "notes.md",
  ".report",
  "rep",
  "a.app",
  "x",
);
const folderName = fc.constantFrom("docs", "Reports", ".git", "Tools.app", "src", "d");

const { tree } = fc.letrec<{ tree: Node[]; node: Node }>((tie) => ({
  node: fc.oneof(
    { depthSize: "small", withCrossShrink: true },
    fileName.map((name) => ({ name, children: null })),
    fc.record({ name: folderName, children: tie("tree") }),
  ),
  tree: fc.uniqueArray(tie("node"), { selector: (item) => item.name.toLowerCase(), maxLength: 5 }),
}));

const roots: string[] = [];

async function build(directory: string, nodes: Node[]): Promise<void> {
  for (const node of nodes) {
    const path = join(directory, node.name);

    if (node.children === null) {
      await writeFile(path, "");
    } else {
      await mkdir(path);
      await build(path, node.children);
    }
  }
}

/** What the walk has to find, worked out from the tree itself rather than the disk. */
function expected(nodes: Node[], query: string, broken: Set<string>, prefix = ""): string[] {
  const found: string[] = [];

  for (const node of nodes) {
    if (node.name.startsWith(".")) {
      continue;
    }

    const relativePath = `${prefix}${node.name}`;

    if (scoreName(node.name, query) !== null) {
      found.push(relativePath);
    }

    if (node.children !== null && !isAppBundleName(node.name) && !broken.has(relativePath)) {
      found.push(...expected(node.children, query, broken, `${relativePath}/`));
    }
  }

  return found;
}

function folders(nodes: Node[], prefix = ""): string[] {
  return nodes.flatMap((node) =>
    node.children === null
      ? []
      : [`${prefix}${node.name}`, ...folders(node.children, `${prefix}${node.name}/`)],
  );
}

async function walk(
  root: string,
  query: string,
  limit: number,
  broken: Set<string>,
): Promise<{ hits: SearchHit[]; summary: SearchSummary }> {
  const read = (path: string): Promise<Dirent[]> =>
    broken.has(path.slice(root.length + 1))
      ? Promise.reject(new Error("unreadable"))
      : readdir(path, { withFileTypes: true });
  const iterator = searchTree(
    { root, query, limit, budgetMs: 60_000 },
    new AbortController().signal,
    read,
  );
  const hits: SearchHit[] = [];

  for (;;) {
    const next = await iterator.next();

    if (next.done) {
      return { hits, summary: next.value };
    }

    hits.push(...next.value);
  }
}

afterAll(async () => {
  await Promise.all(roots.map((root) => rm(root, { recursive: true, force: true })));
});

describe("search walk properties", () => {
  // 4479a9a, 47647d6: the walk finds every visible match, and a folder that
  // fails to read costs only what was inside it.
  test("the walk finds exactly the matches outside hidden, bundled and unreadable folders", async () => {
    await fc.assert(
      fc.asyncProperty(
        tree,
        fc.constantFrom("rep", "REPORT", "o", "x", "app", "docs", "zzz"),
        fc.nat(),
        async (nodes, query, seed) => {
          const root = await mkdtemp(join(tmpdir(), "nufiles-walk-"));

          roots.push(root);
          await build(root, nodes);

          const all = folders(nodes);
          const broken = new Set(all.filter((_, index) => (seed >> (index % 16)) % 3 === 0));
          const { hits, summary } = await walk(root, query, 10_000, broken);
          const paths = hits.map((hit) => hit.relativePath);

          expect(paths.toSorted()).toEqual(expected(nodes, query, broken).toSorted());
          expect(new Set(paths).size).toBe(paths.length);
          expect(summary.truncated).toBe(false);
          expect(summary.stats).toBe(hits.length);

          for (const hit of hits) {
            expect(hit.path).toBe(join(root, hit.relativePath));
            expect(hit.score).toBe(scoreName(hit.name, query) as 0 | 1 | 2);
          }
        },
      ),
      { numRuns: 60 },
    );
  });

  test("a limit is never exceeded, and a walk cut short says so", async () => {
    await fc.assert(
      fc.asyncProperty(tree, fc.integer({ min: 1, max: 6 }), async (nodes, limit) => {
        const root = await mkdtemp(join(tmpdir(), "nufiles-walk-"));

        roots.push(root);
        await build(root, nodes);

        const total = expected(nodes, "o", new Set()).length;
        const { hits, summary } = await walk(root, "o", limit, new Set());

        expect(hits).toHaveLength(Math.min(total, limit));

        if (total > limit) {
          expect(summary.truncated).toBe(true);
        }

        if (total < limit) {
          expect(summary.truncated).toBe(false);
        }
      }),
      { numRuns: 40 },
    );
  });
});
