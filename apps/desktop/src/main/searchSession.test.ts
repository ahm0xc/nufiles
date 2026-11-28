import { describe, expect, test } from "bun:test";
import type { SearchBatch, SearchHit, SearchRequest } from "../shared/search";
import { createSearchSession } from "./search";
import type { Walker } from "./search";

const hit = (name: string): SearchHit => ({
  name,
  path: `/root/${name}`,
  kind: "file",
  sizeBytes: 0,
  modifiedAtMs: 0,
  createdAtMs: 0,
  relativePath: name,
  score: 1,
});

const request = (query: string): SearchRequest => ({
  root: "/root",
  query,
  limit: 10,
  budgetMs: 1_000,
});

const wait = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function until(predicate: () => boolean): Promise<void> {
  for (let attempt = 0; attempt < 200; attempt += 1) {
    if (predicate()) {
      return;
    }

    await wait(5);
  }

  throw new Error("timed out waiting for the search");
}

function steadyWalk(batches: SearchHit[][], truncated = false): Walker {
  return async function* () {
    for (const batch of batches) {
      yield batch;
    }

    return { truncated, seen: 0, stats: 0 };
  };
}

/** A walk that pauses between two batches, so another start can interrupt it. */
function pausingWalk(batches: Record<string, SearchHit[]>): Walker {
  return async function* (search, signal) {
    const batch = batches[search.query];

    yield batch.slice(0, 1);
    await wait(30);

    if (signal.aborted) {
      return { truncated: false, seen: 0, stats: 0 };
    }

    yield batch.slice(1);

    return { truncated: false, seen: 0, stats: 0 };
  };
}

describe("createSearchSession", () => {
  test("sends every batch, then one done carrying the truncation", async () => {
    const batches: SearchBatch[] = [];
    const session = createSearchSession(
      (batch) => batches.push(batch),
      steadyWalk([[hit("one")], [hit("two")]], true),
    );

    session.start(request("o"));
    await until(() => batches.some((batch) => batch.done));

    expect(batches.filter((batch) => !batch.done)).toHaveLength(2);
    expect(batches.filter((batch) => batch.done)).toHaveLength(1);
    expect(batches.at(-1)?.truncated).toBe(true);
    expect(batches.every((batch) => batch.query === "o")).toBe(true);
  });

  test("a second start stops the first walk before it can report again", async () => {
    const batches: SearchBatch[] = [];
    const session = createSearchSession(
      (batch) => batches.push(batch),
      pausingWalk({ a: [hit("a1"), hit("a2")], b: [hit("b1"), hit("b2")] }),
    );

    session.start(request("a"));
    await until(() => batches.length === 1);

    session.start(request("b"));
    await until(() => batches.some((batch) => batch.query === "b" && batch.done));

    // The only "a" batch is the one handed over before "b" started.
    expect(batches.filter((batch) => batch.query === "a")).toHaveLength(1);
    expect(batches.some((batch) => batch.query === "b" && batch.truncated)).toBe(false);
  });

  test("cancel stops the walk with no done and no further batches", async () => {
    const batches: SearchBatch[] = [];
    const session = createSearchSession(
      (batch) => batches.push(batch),
      pausingWalk({ a: [hit("a1"), hit("a2")] }),
    );

    session.start(request("a"));
    await until(() => batches.length === 1);
    session.cancel();
    await wait(60);

    expect(batches).toHaveLength(1);
  });

  test("a walk that throws still ends the search", async () => {
    const batches: SearchBatch[] = [];
    const failing: Walker = async function* () {
      yield [hit("half")];
      throw new Error("the disk went away");
    };
    const session = createSearchSession((batch) => batches.push(batch), failing);

    session.start(request("a"));
    await until(() => batches.length === 2);

    expect(batches[0].hits.map((entry) => entry.name)).toEqual(["half"]);
    expect(batches[0].done).toBe(false);
    expect(batches[1]).toEqual({
      root: "/root",
      query: "a",
      hits: [],
      done: true,
      truncated: false,
    });
  });
});
