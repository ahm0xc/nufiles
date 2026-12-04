// The Electron build's hot paths, run on Electron's own Node runtime
// (ELECTRON_RUN_AS_NODE=1). Imports the real TypeScript from apps/desktop so
// the numbers are for the code that shipped, not a re-implementation.
//
// Usage: electron core-bench.mjs <listing-dir> <search-root> <search-query> <runs>

import { promises as fs } from "node:fs";
import type { Dirent } from "node:fs";
import { performance } from "node:perf_hooks";
import { isHiddenName } from "../../apps/desktop/src/shared/files";
import type { FileEntry } from "../../apps/desktop/src/shared/files";
import { defaultSortOrder, sortEntries } from "../../apps/desktop/src/shared/sorting";
import { entryFromDirent } from "../../apps/desktop/src/main/entries";
import { searchTree } from "../../apps/desktop/src/main/search";

// main/files.ts readDirectory, minus the electron-backed sort-order store
// (it always returned the default order for an unsorted folder).
const statConcurrency = 16;

async function describeEntries(parent: string, dirents: Dirent[]): Promise<Array<FileEntry | null>> {
  const described: Array<FileEntry | null> = [];
  let cursor = 0;

  async function worker(): Promise<void> {
    while (cursor < dirents.length) {
      const index = cursor;
      cursor += 1;
      described[index] = await entryFromDirent(parent, dirents[index] as Dirent);
    }
  }

  await Promise.all(Array.from({ length: Math.min(statConcurrency, dirents.length) }, () => worker()));
  return described;
}

async function readDirectory(path: string): Promise<FileEntry[]> {
  const dirents = await fs.readdir(path, { withFileTypes: true });
  const visible = dirents.filter((dirent) => !isHiddenName(dirent.name));
  const described = await describeEntries(path, visible);
  const entries = described.filter((entry): entry is FileEntry => entry !== null);
  return sortEntries(entries, defaultSortOrder);
}

function median(values: number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)] as number;
}

async function main(): Promise<void> {
  const [listingDir, searchRoot, query, runsText] = process.argv.slice(2);
  const runs = Number(runsText ?? "7");

  if (!listingDir || !searchRoot || !query) {
    throw new Error("usage: core-bench <listing-dir> <search-root> <query> <runs>");
  }

  const listing: number[] = [];
  let count = 0;
  for (let run = 0; run < runs + 1; run += 1) {
    const started = performance.now();
    const entries = await readDirectory(listingDir);
    const elapsed = performance.now() - started;
    count = entries.length;
    if (run > 0) listing.push(elapsed);
  }

  const sortKind: number[] = [];
  const entries = await readDirectory(listingDir);
  for (let run = 0; run < runs; run += 1) {
    const started = performance.now();
    sortEntries(entries, { key: "kind", direction: "ascending" });
    sortKind.push(performance.now() - started);
  }

  const searchMiss: number[] = [];
  let seen = 0;
  for (let run = 0; run < runs + 1; run += 1) {
    const controller = new AbortController();
    const started = performance.now();
    const walk = searchTree({ root: searchRoot, query, limit: 200, budgetMs: 60_000 }, controller.signal);
    let next = await walk.next();
    while (!next.done) next = await walk.next();
    const elapsed = performance.now() - started;
    seen = next.value.seen;
    if (run > 0) searchMiss.push(elapsed);
  }

  console.log(
    JSON.stringify({
      runtime: `node ${process.versions.node} (electron ${process.versions.electron ?? "-"})`,
      listing_entries: count,
      listing_ms: median(listing),
      sort_by_kind_ms: median(sortKind),
      search_seen: seen,
      search_full_walk_ms: median(searchMiss),
    }),
  );
}

void main();
