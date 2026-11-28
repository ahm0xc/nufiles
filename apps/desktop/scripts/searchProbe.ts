import { searchTree } from "../src/main/search";
import { searchDefaults } from "../src/shared/search";
import type { SearchHit, SearchSummary } from "../src/shared/search";

const [root, query, limitArg] = process.argv.slice(2);

if (root === undefined || query === undefined) {
  console.error("usage: bun apps/desktop/scripts/search-probe.ts <root> <query> [limit]");
  process.exit(1);
}

const request = {
  root,
  query,
  limit: limitArg === undefined ? searchDefaults.limit : Number(limitArg),
  budgetMs: searchDefaults.budgetMs,
};
const iterator = searchTree(request, new AbortController().signal);
const startedAtMs = performance.now();
const hits: SearchHit[] = [];
let firstBatchMs: number | null = null;
let summary: SearchSummary = { truncated: false, seen: 0, stats: 0 };

for (;;) {
  const next = await iterator.next();

  if (next.done) {
    summary = next.value;
    break;
  }

  firstBatchMs ??= performance.now() - startedAtMs;
  hits.push(...next.value);
}

console.log(
  JSON.stringify(
    {
      root,
      query,
      limit: request.limit,
      hits: hits.length,
      firstBatchMs: firstBatchMs === null ? null : Math.round(firstBatchMs),
      totalMs: Math.round(performance.now() - startedAtMs),
      ...summary,
      paths: hits.map((hit) => hit.relativePath),
    },
    null,
    2,
  ),
);
