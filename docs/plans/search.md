# Search

Implemented 2026-11-28 as four commits on `main`, in plan order. Each unit ended green on
`bun run check-types && bun run lint && bun run fmt:check && bun test` (156 tests at the end).
The live checks ran against the production build with the window focused, driven over the
DevTools protocol, and the numbers under each PR are what those runs printed.

| PR  | Commit    | Change                                                     |
| --- | --------- | ---------------------------------------------------------- |
| 1   | `4479a9a` | Walk a folder tree for names that match a search           |
| 2   | `28378c1` | Stream a folder search to the window that asked for it     |
| 3   | `7a07077` | Search a folder from a palette on Cmd-F                    |
| 4   | `9dc77b0` | Rank search results and mark the matching part of the name |

## What changes

⌘F opens a search palette over the open folder. Typing walks the folder tree and matching
names stream in as they are found. ↑/↓ move, Enter takes you to the hit, ⌘Enter opens a file
with its default app, Esc closes and leaves the file list exactly where it was.

One product assumption, reversible: results live in a palette, not as a filtered list in
place. NuFiles already has a palette (⌘⇧G), and the search model does not care who renders
it. If the palette feels wrong, only PR 3 is thrown away.

## Premises

- **Names only.** Case-insensitive match on the file name. Text contents, tags, dates and
  metadata are not searched.
- **Recursive from the open folder.** No scope bar in v1. Search from Home means the whole
  home tree.
- **What the list shows is what search finds.** Dot entries are skipped, `.app` bundles are
  reported but not descended, symlinked folders are not followed, unreadable folders are
  skipped without an error.
- **Bounded.** 200 hits and 5 s, whichever comes first. A batch is emitted every 25 hits or
  60 ms. Everything is cancellable.
- **Local filesystem only.** A remote or SSH tree would need its own source behind the same
  interface.
- **No Spotlight.** See below.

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

All four stack in that order. PR 3 and PR 4 change what the user sees.

| PR  | Files it touched                                                                                                                                                                                                    |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | `src/shared/search.ts`, `src/shared/search.test.ts`, `src/main/search.ts`, `src/main/search.test.ts`, `src/main/entries.ts`, `src/main/files.ts`, `scripts/searchProbe.ts`, `tsconfig.node.json`                    |
| 2   | `src/shared/files.ts`, `src/shared/search.ts`, `src/preload/index.ts`, `src/main/index.ts`, `src/main/search.ts`, `src/main/searchSession.test.ts`                                                                  |
| 3   | `src/renderer/src/searchPalette.tsx`, `src/renderer/src/lib/search.ts`, `src/renderer/src/lib/search.test.ts`, `src/renderer/src/app.tsx`                                                                           |
| 4   | `src/shared/search.ts`, `src/shared/search.test.ts`, `src/main/search.ts`, `src/main/search.test.ts`, `src/renderer/src/searchPalette.tsx`, `src/renderer/src/lib/search.ts`, `src/renderer/src/lib/search.test.ts` |

Paths are relative to `apps/desktop/`.

### PR 1 — Search the tree, in the main process

- [x] **Depends on** nothing.
- [x] **Files** `src/shared/search.ts`, `src/main/search.ts`, `src/main/search.test.ts`,
      `src/main/entries.ts`, `src/main/files.ts`, `scripts/searchProbe.ts`,
      `tsconfig.node.json`.
- [x] **One change** a walker that turns a root and a query into batches of hits, and a probe
      that runs it on a real tree.
- [x] **Shape**

  ```ts
  // shared/search.ts
  export interface SearchHit extends FileEntry { relativePath: string; score: MatchScore }
  export interface SearchRequest { root: string; query: string; limit: number; budgetMs: number }
  export interface SearchSummary { truncated: boolean; seen: number; stats: number }
  export function scoreName(name: string, query: string): MatchScore | null
  export function matchesName(name: string, query: string): boolean

  // main/search.ts
  export async function* searchTree(
    request: SearchRequest,
    signal: AbortSignal,
  ): AsyncGenerator<SearchHit[], SearchSummary>
  ```

  The walker yields on a 25-hit or 60 ms boundary, returns `{ truncated, seen, stats }`
  (`seen` entries visited, `stats` entries stat-ed), and stops on `limit`, `budgetMs` or an
  aborted signal. `scoreName` is the single definition of a match; nothing else lowercases or
  compares names.

- [x] **What you see** `bun apps/desktop/scripts/searchProbe.ts /Users/ahmed/tests ts` prints
      JSON with `hits`, `firstBatchMs`, `totalMs`, `stats`, `truncated` and the hit paths.
- [x] **Unit** fixture tree in `mkdtemp`: nested folders, a dot folder, a `.app` folder with
      files inside, a symlink loop and a symlink to a file, names that match exactly, by
      prefix, by substring and with different case. 11 tests cover the skips, the limit, the
      budget, the empty query, abort, `stats === hits` and the scores.
- [x] **Live** probe over `/Users/ahmed/tests`: `ts` gives 200 hits, `firstBatchMs: 9`,
      `stats: 200`, `truncated: true`; `xyzzy` gives 0 hits, `totalMs: 907`, `stats: 0`,
      `truncated: false`.
- [x] **Perf** baseline measured on `main` before the walker existed: 20 ms to first hit, 33 ms
      to 200 hits, 810 ms for a no-hit full walk over 56,586 entries. Pass line was 1,500 ms
      for the no-hit walk, 100 ms for the first batch, and `stats === hits`. Observed 907 ms,
      9 ms, 200.

### PR 2 — Stream the walk to one window

- [x] **Depends on** PR 1.
- [x] **Files** `src/shared/files.ts`, `src/shared/search.ts`, `src/preload/index.ts`,
      `src/main/index.ts`, `src/main/search.ts`, `src/main/searchSession.test.ts`.
- [x] **One change** a search session per window, over IPC.
- [x] **Shape** three channels in `filesChannel`: `search`, `cancelSearch`, `searchResults`.
      `FilesApi` gains `search(root, query)`, `cancelSearch()`, `onSearchResults(listener)`. One
      search per window: starting a second aborts the first. Every batch carries
      `{ root, query, hits, done, truncated }`, so a late batch from a superseded walk is dropped.
      A closed window cancels its walk.
- [x] **What you see** in the dev app, `window.api.files.onSearchResults(console.log)` then
      `window.api.files.search(root, "ts")` logs batches and a final `done: true`.
- [x] **Unit** `createSearchSession` with an injected emit and a fake walk. 4 tests: a second
      start aborts the first and its batches never arrive after, `done` is emitted once with
      the truncation, cancel stops the walk, a walk that throws still ends the search.
- [x] **Live** `search(root, "zzz")` immediately followed by `search(root, "ts")`: 9 batches,
      zero `zzz` batches, `ts` done at 45 ms.
- [x] **Perf** pass line was the probe's first batch plus 20 ms. Observed 19 ms for the first
      `searchResults` event.

### PR 3 — The palette

- [x] **Depends on** PR 2.
- [x] **Files** `src/renderer/src/searchPalette.tsx`, `src/renderer/src/lib/search.ts`,
      `src/renderer/src/lib/search.test.ts`, `src/renderer/src/app.tsx`.
- [x] **One change** ⌘F opens a palette that watches the stream and shows the hits.
- [x] **Shape** `lib/search.ts` is a pure reducer, tested without React:
      `SearchView = { phase: "idle" | "searching" | "results"; query; hits; truncated }`, with
      `query` and `batch` actions. A batch whose query is not the current one is dropped, hits
      are merged by path and capped, the list is sorted (PR 4 adds the score), and cmdk owns
      the highlighted row. `searchPalette.tsx` reuses the dialog shell and `Command` list from
      `goToPathDialog.tsx`, debounces 80 ms, renders icon, name and parent folder, and shows
      the key hints in its footer.
- [x] **What you see** ⌘F over a folder, type, rows appear while the walk runs, ↑/↓ move, Enter
      goes to the hit (folder opens, file is loaded in its folder and selected), ⌘Enter opens
      a file, Esc closes and the list keeps its selection.
- [x] **Wiring in `app.tsx`** a `searchOpen` state; ⌘F in the existing shortcut listener, only
      while browsing; `searchOpen` short-circuits the main keydown listener the same way
      `goToPathOpen` does; `fileShortcutsActive` also requires `!searchOpen`, so ⌘C copies text
      inside the palette; a `⌘F Search` hint in the footer. No new phase in `fileBrowser.ts`.
- [x] **Unit** 8 reducer tests: query reset, idle on empty, whitespace keeping results, merge
      and dedupe, stale batch dropped, done, empty done, cap.
- [x] **Live** from the repo root, ⌘F then `searchPalette` gives one row, `searchPalette.tsx`
      at `~/apps/desktop/src/renderer/src`. Enter loads `renderer/src` with the file selected
      (footer: `1 of 18 selected`). Esc closes with the selection unchanged. The footer shows
      `⌘F Search`. ⌘C inside the input was not exercised.
- [x] **Perf** first row painted 101 ms after the last keystroke (80 ms debounce plus a 9 ms
      first batch); pass line 150 ms. Merging one 200-hit batch takes 0.02 ms median.

### PR 4 — Rank, highlight and the honest empty state

- [x] **Depends on** PR 3.
- [x] **Files** `src/shared/search.ts`, `src/shared/search.test.ts`, `src/main/search.ts`,
      `src/main/search.test.ts`, `src/renderer/src/searchPalette.tsx`,
      `src/renderer/src/lib/search.ts`, `src/renderer/src/lib/search.test.ts`.
- [x] **One change** a result order a typist can predict, and a palette that says what it is
      doing.
- [x] **Shape** `scoreName` returns 0 for an exact name, 1 for a prefix, 2 for a substring, and
      `SearchHit` carries `score`. The palette sorts by `(score, name.length, name, path)` and
      marks the matched range. The footer shows `Searching…`, `No matches.`, or
      `200 results, keep typing` when truncated.
- [x] **What you see** typing `typeAhead` lists `typeAhead.ts` then `typeAhead.test.ts`, the
      matched letters are marked, and a query with no hits says so instead of looking stuck.
- [x] **Unit** score table for exact, prefix, substring, case, trim and empty; order by score
      then length; highlight range at the start, middle and end of a name.
- [x] **Live** `typeAhead` in `renderer/src/lib` gives `typeAhead.ts` then `typeAhead.test.ts`
      with the match marked, then `zzzz` shows `No matches.` in 94 ms (pass line 100 ms).
- [x] **Perf** scored merge of 200 hits: p95 0.07 ms, max 0.79 ms over 200 runs, twice (pass
      line 1 ms). Typing 12 characters at 10 keys/s produced no task over 50 ms.

## Deviations from the plan

- The probe is `scripts/searchProbe.ts` (the lint rule wants camelCase).
- `entryFromDirent` moved from `main/files.ts` to a new `main/entries.ts`, so the walker can be
  tested without importing Electron through `main/sorting.ts`.
- The IPC takes `search(root, query)` and the main process fills in the limit and budget, so a
  renderer cannot ask for an unbounded walk.
- cmdk owns the palette's highlighted row, so the reducer has no `move` action.
- `mergeHits` compares score before name, which arrived in PR 4 as planned; PR 3 sorted by
  name alone.

## Review fixes

Five findings from reading the four commits back, fixed together.

- A directory that fails partway through a read no longer ends the walk. The iteration is
  wrapped the way `opendir` already was, and the handle is closed on every exit path, including
  abort. `searchTree` takes the opener as an optional third argument so a test can hand it a
  folder that throws mid-read.
- A walk cut short by the budget now says `No matches yet, the search ran out of time.` instead
  of `No matches.` The empty and status text moved into `lib/search.ts`, where the reducer tests
  cover both.
- The abort test no longer expects exactly 25 hits. It asserts the walk stopped before the tree
  ended, which is the behavior under test and does not depend on the 60 ms flush.
- The match marker is skipped when folding a name changes its length, so it cannot land on the
  wrong letters.
- `seen` is documented as the visible entries walked past, which is what the probe prints.

163 tests at the end.

## Not in this plan

Content search, a scope bar, search history, Quick Look and the file context menu on a palette
row, search that stays open while the list updates, and remote trees. Each is a separate PR
with its own evidence. Nothing here blocks them.

## What stays unproven

- **Home-scale trees.** The measured tree is 56k entries. A home folder with a million entries
  is 18× that and the 5 s budget is a guess. Measure before shipping.
- **⌘Enter.** Not run live, because it launches the file's default app. It calls the same
  `openPath` the double-click path already uses.
- **A background window.** Chromium throttles the debounce timer when the window is occluded;
  the same keystroke that takes 101 ms focused took 784 ms behind another window. Numbers
  above are from a focused window.
- **Files that move mid-search.** A hit can be gone by the time Enter is pressed. The list load
  turns a missing folder into the error view and a missing file into no selection.
- **Unicode.** APFS stores names decomposed; a query typed composed will miss them.
- **Case.** Both sides are lowercased, so a case-sensitive volume over-matches.
