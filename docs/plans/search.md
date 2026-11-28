# Search

Plan, not started. Each box gets its evidence in the PR body. Every PR ends green on
`bun run check-types && bun run lint && bun run fmt:check && bun test`.

## What changes

⌘F opens a search palette over the open folder. Typing walks the folder tree and matching
names stream in as they are found. ↑/↓ move, Enter takes you to the hit, ⌘Enter opens a file
with its default app, Esc closes and leaves the file list exactly where it was.

One product assumption, reversible: results live in a palette, not as a filtered list in
place. NuFiles already has a palette (⌘⇧G), and the search model below does not care who
renders it. If the palette feels wrong, only PR 3 is thrown away.

## Premises

- **Names only.** Case-insensitive substring match on the file name. Text contents, tags,
  dates and metadata are not searched.
- **Recursive from the open folder.** No scope bar in v1. Search from Home means the whole
  home tree.
- **What the list shows is what search finds.** Dot entries are skipped, `.app` bundles are
  reported but not descended, symlinked folders are not followed, unreadable folders are
  skipped without an error.
- **Bounded.** 200 hits and 5 s, whichever comes first. A batch is emitted every 25 hits or
  60 ms. Everything is cancellable.
- **Local filesystem only.** A remote or SSH tree would need its own source behind the same
  interface.
- **No Spotlight.** See the numbers.

## Why a hand-rolled walk and not `mdfind`

Measured 2026-11-28 on `/Users/ahmed/tests` (56,586 non-hidden entries, 5.3 GB, on the
indexed boot volume, one run each, `bun` for the walk, `/usr/bin/time` for `mdfind`).

| probe                                         | result                                   |
| --------------------------------------------- | ---------------------------------------- |
| Walk, query `ts`, stop at 200 hits            | 33 ms, first hit 20 ms, 758 entries seen |
| Walk, query `xyzzy`, whole tree               | 810 ms, 0 hits, 56,586 entries seen      |
| `mdfind -onlyin … "kMDItemFSName == '*ts*'c"` | 922 ms, 7,452 paths                      |
| `mdfind` miss                                 | 196 ms                                   |

The walk stats only the entries it returns, so its cost is `readdir` plus one `stat` per hit.
`mdfind`'s 922 ms includes printing 7,452 paths, so it overstates the query itself; the honest
read is that the walk reached 200 results in 33 ms without an index. What the walk loses is
the miss, 810 ms against 196 ms, and that gap grows with the tree. What it wins is every tree
Spotlight does not index: external drives, network mounts, `~/Library`, where `mdfind` returns
nothing at all. That is the case NuFiles is for. The cost of that choice is no index, so the
worst case grows with the tree; the 5 s budget is the guard and PR 1 carries its accept/fail
line. Spread is unmeasured, one run each.

## PRs

```
PR 1 ── PR 2 ── PR 3 ── PR 4
```

All four branch from `main` and stack in that order. Nothing is independent. PR 3 and PR 4
change what the user sees, so they wait for operator review before merge.

| PR  | Files it may touch                                                                                                                                          |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | `src/shared/search.ts` (new), `src/main/search.ts` (new), `src/main/search.test.ts` (new), `scripts/searchProbe.ts` (new), `tsconfig.node.json`             |
| 2   | `src/shared/files.ts`, `src/preload/index.ts`, `src/main/index.ts`, `src/main/search.ts`, `src/main/searchSession.test.ts` (new)                            |
| 3   | `src/renderer/src/searchPalette.tsx` (new), `src/renderer/src/lib/search.ts` (new), `src/renderer/src/lib/search.test.ts` (new), `src/renderer/src/app.tsx` |
| 4   | `src/shared/search.ts`, `src/main/search.ts`, `src/renderer/src/searchPalette.tsx`, `src/renderer/src/lib/search.ts`, `src/renderer/src/lib/search.test.ts` |

Paths are relative to `apps/desktop/`.

### PR 1 — Search the tree, in the main process

- [ ] **Depends on** nothing.
- [ ] **Files** `src/shared/search.ts`, `src/main/search.ts`, `src/main/search.test.ts`,
      `scripts/searchProbe.ts`, `tsconfig.node.json` (add `scripts/**/*` to `include`, so the
      probe is type-checked like the rest).
- [ ] **One change** a walker that turns a root and a query into batches of hits, and a probe
      that runs it on a real tree.
- [ ] **Shape**

  ```ts
  // shared/search.ts
  export interface SearchHit extends FileEntry {
    relativePath: string;
  }
  export interface SearchRequest {
    root: string;
    query: string;
    limit: number;
    budgetMs: number;
  }
  export interface SearchSummary {
    truncated: boolean;
    seen: number;
    stats: number;
  }
  export function matchesName(name: string, query: string): boolean;

  // main/search.ts
  export function searchTree(
    request: SearchRequest,
    signal: AbortSignal,
  ): AsyncGenerator<SearchHit[], SearchSummary>;
  ```

  The walker yields on a 25-hit or 60 ms boundary, returns `{ truncated, seen, stats }`
  (`seen` entries visited, `stats` entries stat-ed), and stops on `limit`, `budgetMs` or an
  aborted signal. `matchesName` is the single definition of a match; nothing else lowercases
  or compares names.

- [ ] **What you see** running
      `bun apps/desktop/scripts/searchProbe.ts /Users/ahmed/tests ts` prints JSON with
      `hits`, `firstBatchMs`, `totalMs`, `stats` (number of `fs.stat` calls), `truncated` and
      the hit paths.
- [ ] **Unit** fixture tree in `mkdtemp` in the style of `pathCompletion.test.ts`: nested
      folders, a dot folder, a `.app` folder with files inside, a symlink loop, names that
      match exactly, by prefix, by substring and with different case. Asserts: dot and
      symlinked contents never appear, `.app` contents never appear but the bundle does, a
      case-different query matches, `limit` truncates and returns `truncated`, an aborted
      signal yields no further batch. Also asserts `stats` equals the number of hits.
- [ ] **Live** the probe above over `/Users/ahmed/tests` with `ts` (200 hits, dense near the
      root) and with `xyzzy` (no hits, whole tree). Pass: 200 hits, `truncated: true`, and for
      `xyzzy` `hits: 0, totalMs > 0, truncated: false`.
- [ ] **Perf** baseline measured on `main` today with the throwaway walker: 20 ms to first
      hit, 33 ms to 200 hits, 810 ms for a no-hit full walk over 56,586 entries. Fail if the
      probe's no-hit walk exceeds 1,500 ms, if its first batch exceeds 100 ms on the `ts`
      query, or if `stats` differs from `hits`.

### PR 2 — Stream the walk to one window

- [ ] **Depends on** PR 1.
- [ ] **Files** `src/shared/files.ts`, `src/preload/index.ts`, `src/main/index.ts`,
      `src/main/search.ts`, `src/main/searchSession.test.ts`.
- [ ] **One change** a search session per window, over IPC.
- [ ] **Shape** three channels in `filesChannel`: `search`, `cancelSearch`, `searchResults`.
      `FilesApi` gains `search(request)`, `cancelSearch()`, `onSearchResults(listener)`. One
      search per window: starting a second aborts the first. Every batch carries
      `{ root, query, hits, done, truncated }`, so a late batch from a superseded walk is
      identifiable and can be dropped. Window close calls `stopSearch`.
- [ ] **What you see** in the dev app's DevTools console,
      `window.api.files.onSearchResults(console.log)` then
      `window.api.files.search({ root: "…", query: "ts", limit: 200, budgetMs: 5000 })`, logs
      batches and a final `done: true`.
- [ ] **Unit** `SearchSession` with an injected emit and a fake walk. Asserts: a second start
      aborts the first and no batch from it arrives after the new one, `done` is emitted
      exactly once, cancel stops the walk, `truncated` reaches the last batch.
- [ ] **Live** start `zzz` and immediately `ts` in the console. Pass: no `zzz` batch is logged
      after the `ts` start, and `ts` ends with `done: true, truncated: true`.
- [ ] **Perf** the first `searchResults` event arrives within 20 ms of the probe's first
      batch (probe 33 ms, so ≤ 53 ms), measured with `performance.now()` around
      `search()` in the console.

### PR 3 — The palette

- [ ] **Depends on** PR 2.
- [ ] **Files** `src/renderer/src/searchPalette.tsx`, `src/renderer/src/lib/search.ts`,
      `src/renderer/src/lib/search.test.ts`, `src/renderer/src/app.tsx`.
- [ ] **One change** ⌘F opens a palette that watches the stream and shows the hits.
- [ ] **Shape** `lib/search.ts` is a pure reducer, tested without React:
      `SearchView = { phase: "idle" | "searching" | "results"; query; hits; done; truncated; activePath }`,
      actions `query`, `batch`, `move`, `close`. A `batch` whose `query` is not the current
      query is dropped, hits are merged by path and capped, the list sorts by name (PR 4 adds
      score ahead of it), and the active row is clamped when the list shrinks.
      `searchPalette.tsx` reuses the dialog shell and `Command` list from
      `goToPathDialog.tsx`, debounces at the existing `completionDelayMs` of 80 ms, renders
      icon, name and the relative path, and shows the key hints in its footer.
- [ ] **What you see** ⌘F over a folder, type three letters, rows appear while the walk is
      still running, ↑/↓ move, Enter goes to the hit (folder opens, file is loaded in its
      folder and selected), ⌘Enter opens a file, Esc closes and the list keeps its selection.
- [ ] **Wiring in `app.tsx`** a `searchOpen` state; ⌘F in the existing shortcut listener,
      skipped while renaming; `searchOpen` short-circuits the main keydown listener the same
      way `goToPathOpen` does; `fileShortcutsActive` also requires `!searchOpen` so ⌘C copies
      text inside the palette instead of files; a `Search` hint in the footer. No new state
      machine in `fileBrowser.ts`; the palette is an overlay over the list.
- [ ] **Unit** reducer tests for merge, dedupe, cap, stale-batch drop, sort and clamp; a
      `matchesName` table pinning case folding, shared by the walker and the highlighter.
- [ ] **Live** open `~/tests/nufiles` (43,704 non-hidden entries), press ⌘F, type
      `searchPalette`. Pass: the only hit is `renderer/src/searchPalette.tsx`, first row paints
      without a visible stall, Enter lands in `renderer/src` with that file selected, Esc
      returns to the previous selection, and ⌘C with focus in the input copies the query
      instead of a file.
- [ ] **Perf** expected ~113 ms from last keystroke to first row (80 ms debounce + 33 ms first
      batch). Fail if the first row paints later than 150 ms, or if merging one 200-hit batch
      takes more than 3 ms, measured around the reducer with `performance.now()`.

### PR 4 — Rank, highlight and the honest empty state

- [ ] **Depends on** PR 3.
- [ ] **Files** `src/shared/search.ts`, `src/main/search.ts`,
      `src/renderer/src/searchPalette.tsx`, `src/renderer/src/lib/search.ts`,
      `src/renderer/src/lib/search.test.ts`.
- [ ] **One change** a result order a typist can predict, and a palette that says what it is
      doing.
- [ ] **Shape** `scoreName` in `shared/search.ts` returns 0 for an exact name, 1 for a
      prefix, 2 for a substring, and `SearchHit` carries `score`. The palette sorts by
      `(score, name.length, name)` and highlights the matched range in the name. The footer
      shows `Searching…`, `No matches`, or `200 results, keep typing` when truncated.
- [ ] **What you see** typing `typeAhead` in `renderer/src/lib` lists `typeAhead.ts` then
      `typeAhead.test.ts`, the matched letters are marked, and a query with no hits says so
      instead of looking stuck.
- [ ] **Unit** score table for exact, prefix, substring, case and none; a sort assertion
      putting the shorter exact match first; a highlight-range assertion for a match at the
      start, middle and end of a name.
- [ ] **Live** ⌘F in `~/tests/nufiles/apps/desktop/src/renderer/src/lib`, type `typeAhead`,
      then `zzzz`. Pass: the two rows in the order above with the match marked, then
      `No matches` within 100 ms of the walk finishing.
- [ ] **Perf** baseline at PR start is PR 3's unscored merge. Fail if scoring plus sorting 200
      hits takes more than 1 ms per batch, or if typing a 12-character query at 10 keys/s
      produces a main-thread task longer than 50 ms in the DevTools performance panel.

## Not in this plan

Content search, a scope bar, search history, Quick Look and the file context menu on a
palette row, search that stays open while the list updates, and remote trees. Each is a
separate PR with its own evidence. Nothing here blocks them.

## What stays unproven

- **Home-scale trees.** The measured tree is 56k entries. A home folder with a million
  entries is 18× that and the 5 s budget is a guess. Measure before shipping.
- **Files that move mid-search.** A hit can be gone by the time Enter is pressed. The list
  load turns a missing folder into the error view and a missing file into no selection.
  Accepted, not handled specially.
- **Unicode.** APFS stores names decomposed; a query typed composed will miss them. Accepted
  for v1.
- **Case.** Both sides are lowercased, so a case-sensitive volume over-matches. Accepted.
