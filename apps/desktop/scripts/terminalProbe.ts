import { setTimeout as sleep } from "node:timers/promises";
import { homedir } from "node:os";
import { execFile, spawnSync } from "node:child_process";
import { promisify } from "node:util";

/**
 * Drives the running app over the DevTools protocol and checks the terminal
 * panel end to end: the real ⌘J keystroke, the pty's answers, and what the
 * window actually painted.
 *
 *   bun apps/desktop/scripts/terminalProbe.ts <port> <folder>
 *
 * Start the app with the same folder as NUFILES_START_PATH and its window in
 * front, or Chromium pauses layout for the hidden window.
 */

const port = Number(process.argv[2] ?? 9455);
const folder = process.argv[3] ?? "/tmp/nufiles-terminal-fixture";
const execFileAsync = promisify(execFile);

interface Target {
  id: string;
  type: string;
  url: string;
  webSocketDebuggerUrl: string;
}

async function pageTarget(): Promise<Target> {
  for (let attempt = 0; attempt < 60; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);

      for (const target of (await response.json()) as Target[]) {
        if (target.type === "page" && target.url.includes("index.html")) {
          return target;
        }
      }
    } catch {
      // The app is still starting.
    }

    await sleep(250);
  }

  throw new Error(`no page target on port ${port}`);
}

const target = await pageTarget();
const socket = new WebSocket(target.webSocketDebuggerUrl);

await new Promise<void>((resolve, reject) => {
  socket.addEventListener("open", () => resolve(), { once: true });
  socket.addEventListener("error", () => reject(new Error("devtools socket failed")), {
    once: true,
  });
});

let nextId = 1;
const waiting = new Map<number, (value: unknown) => void>();
const problems: string[] = [];

socket.addEventListener("message", (event) => {
  const message = JSON.parse(String(event.data)) as {
    id?: number;
    method?: string;
    params?: {
      exceptionDetails?: { text: string; exception?: { description?: string } };
      entry?: { level: string; text: string };
    };
    result?: unknown;
  };

  if (message.id !== undefined) {
    waiting.get(message.id)?.(message.result);
    waiting.delete(message.id);
    return;
  }

  if (message.method === "Runtime.exceptionThrown") {
    const details = message.params?.exceptionDetails;
    problems.push(details?.exception?.description ?? details?.text ?? "exception");
  }

  if (message.method === "Log.entryAdded" && message.params?.entry?.level === "error") {
    problems.push(message.params.entry.text);
  }
});

function call(method: string, params: Record<string, unknown> = {}): Promise<unknown> {
  const id = nextId;

  nextId += 1;
  socket.send(JSON.stringify({ id, method, params }));

  return new Promise((resolve) => waiting.set(id, resolve));
}

async function evaluate<T>(expression: string): Promise<T> {
  const result = (await call("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  })) as { result: { value: T }; exceptionDetails?: { text: string } };

  if (result.exceptionDetails !== undefined) {
    throw new Error(result.exceptionDetails.text);
  }

  return result.result.value;
}

/** A real ⌘J: meta held, the way the OS delivers it. */
async function commandJ(modifiers: number): Promise<void> {
  const common = { key: "j", code: "KeyJ", windowsVirtualKeyCode: 74, nativeVirtualKeyCode: 38 };

  await call("Input.dispatchKeyEvent", { ...common, type: "rawKeyDown", modifiers });
  await call("Input.dispatchKeyEvent", { ...common, type: "keyUp", modifiers });
}

const panel = `(() => {
  const button = document.querySelector('button[aria-label="Close terminal"]');
  return { button, root: button.parentElement.parentElement.parentElement };
})()`;

const panelHeight = (): Promise<number> =>
  evaluate<number>(`(() => {
    const found = ${panel};
    return Math.round(found.root.getBoundingClientRect().height);
  })()`);

const rowCount = (): Promise<number> =>
  evaluate<number>(`document.querySelectorAll(".xterm-rows > div").length`);

const screenText = (): Promise<string> =>
  evaluate<string>(`[...document.querySelectorAll(".xterm-rows > div")]
    .map((row) => row.textContent ?? "")
    .join("\\n")`);

const headerFolder = (): Promise<string | null> =>
  evaluate<string | null>(`(() => {
    const found = ${panel};
    return found.root.querySelector("[title]")?.getAttribute("title") ?? null;
  })()`);
async function waitFor(predicate: () => Promise<boolean>, label: string): Promise<void> {
  for (let attempt = 0; attempt < 60; attempt += 1) {
    if (await predicate()) {
      return;
    }

    await sleep(100);
  }

  throw new Error(`timed out waiting for ${label}`);
}

async function run(command: string, expected: string): Promise<string> {
  await call("Input.insertText", { text: command });
  await sleep(120);
  await call("Input.dispatchKeyEvent", {
    type: "rawKeyDown",
    key: "Enter",
    code: "Enter",
    windowsVirtualKeyCode: 13,
    nativeVirtualKeyCode: 13,
  });
  await call("Input.dispatchKeyEvent", {
    type: "keyUp",
    key: "Enter",
    code: "Enter",
    windowsVirtualKeyCode: 13,
    nativeVirtualKeyCode: 13,
  });
  await waitFor(async () => (await screenText()).includes(expected), expected);

  return screenText();
}

const checks: Array<{ name: string; pass: boolean; detail: string }> = [];

function check(name: string, pass: boolean, detail = ""): void {
  checks.push({ name, pass, detail });
}

await call("Runtime.enable");
await call("Log.enable");
await waitFor(
  async () => (await evaluate<string>(`document.visibilityState`)) === "visible",
  "visible window",
);
await waitFor(
  async () => (await evaluate<string>(`document.body.textContent ?? ""`)).length > 0,
  "app",
);

check("panel starts closed", (await panelHeight()) === 0);

await commandJ(4);
await waitFor(async () => (await panelHeight()) > 100, "panel to open");
await sleep(300);

check("⌘J opens the panel", (await panelHeight()) === 280, `height ${await panelHeight()}`);
check("the terminal fills the panel", (await rowCount()) > 10, `${await rowCount()} rows`);
check(
  "header names the browsed folder",
  (await headerFolder()) === folder,
  String(await headerFolder()),
);

await waitFor(async () => (await screenText()).length > 0, "the shell's prompt");

const marker = `probe-${Date.now()}`;
const pwd = await run(`echo "CWD=$PWD"`, `CWD=${folder}`);
check("the shell starts in the browsed folder", pwd.includes(`CWD=${folder}`), "see painted rows");

const env = await run(`echo "T=$TERM P=$TERM_PROGRAM"`, "T=xterm-256color P=NuFiles");
check(
  "the pty sees the xterm environment",
  env.includes("T=xterm-256color P=NuFiles"),
  "see painted rows",
);

const wrote = await run(
  `rm -f probe.txt && echo ${marker} > probe.txt && printf 'FILE=%s\\n' "$(cat probe.txt)"`,
  `FILE=${marker}`,
);
check("the shell can write in the folder", wrote.includes(`FILE=${marker}`), "see painted rows");

await call("Input.insertText", { text: "j" });
await sleep(120);
await call("Input.dispatchKeyEvent", {
  type: "rawKeyDown",
  key: "Backspace",
  code: "Backspace",
  windowsVirtualKeyCode: 8,
  nativeVirtualKeyCode: 51,
});
await call("Input.dispatchKeyEvent", {
  type: "keyUp",
  key: "Backspace",
  code: "Backspace",
  windowsVirtualKeyCode: 8,
  nativeVirtualKeyCode: 51,
});
await sleep(200);
check(
  "a plain j does not toggle the panel",
  (await panelHeight()) > 100,
  `height ${await panelHeight()}`,
);

await commandJ(4);
await waitFor(async () => (await panelHeight()) === 0, "panel to close");
check("⌘J closes the panel", true);

await commandJ(4);
await waitFor(async () => (await panelHeight()) > 100, "panel to reopen");
const kept = await screenText();
check(
  "reopening keeps the shell's scrollback",
  kept.includes(`FILE=${marker}`),
  "see painted rows",
);

// ⌘V must reach the shell, not the file selection's paste.
await call("Input.insertText", { text: "" });
spawnSync("pbcopy", { input: `echo PASTED_${marker}` });
await execFileAsync("osascript", [
  "-e",
  'tell application "System Events" to keystroke "v" using command down',
]);
await sleep(400);
await call("Input.dispatchKeyEvent", {
  type: "rawKeyDown",
  key: "Enter",
  code: "Enter",
  windowsVirtualKeyCode: 13,
  nativeVirtualKeyCode: 13,
});
await call("Input.dispatchKeyEvent", {
  type: "keyUp",
  key: "Enter",
  code: "Enter",
  windowsVirtualKeyCode: 13,
  nativeVirtualKeyCode: 13,
});
await waitFor(
  async () => (await screenText()).includes(`PASTED_${marker}`),
  "pasted command to run",
);
check("⌘V pastes into the shell", true);

// A shell started elsewhere is not dragged along when the folder changes.
// The sidebar's Home is the OS home, not the dev start folder.
const home = homedir();
await evaluate(`(() => {
  const button = [...document.querySelectorAll("button")].find((b) => b.textContent?.startsWith("Home"));
  button?.click();
  return true;
})()`);
await sleep(900);
await commandJ(4);
await waitFor(async () => (await panelHeight()) === 0, "panel to close before navigating");
await commandJ(4);
await waitFor(async () => (await headerFolder()) === home, "a shell in the new folder");
await waitFor(async () => (await screenText()).length > 0, "the new shell's prompt");
check("reopening in another folder starts a shell there", (await headerFolder()) === home, home);

const moved = await run(`echo "CWD=$PWD"`, `CWD=${home}`);
check("the new shell is in the new folder", moved.includes(`CWD=${home}`), "see painted rows");

const rows = await screenText();
check("no console errors", problems.length === 0, problems.join(" | "));

const failed = checks.filter((entry) => !entry.pass);

console.log(
  JSON.stringify(
    {
      folder,
      rows: await rowCount(),
      checks,
      problems,
      paintedRows: rows.split("\n").map((row) => row.trimEnd()),
    },
    null,
    2,
  ),
);

socket.close();
process.exit(failed.length === 0 ? 0 : 1);
