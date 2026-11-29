# Terminal

Implemented 2026-11-29 as one commit on `main`, plus this record. The unit ended green on
`bun run check-types && bun run lint && bun run fmt:check && bun test` (181 tests).

| Commit    | Change                                                   |
| --------- | -------------------------------------------------------- |
| `ebeb1d1` | Run a shell in a panel at the bottom of the window on ⌘J |

## What changes

⌘J opens a shell in a panel at the bottom of the window, started in the folder the path bar is
showing. The panel sits between the file list and the status footer, can be dragged taller or
shorter from its top edge, and closes with ⌘J again or the close button.

The shell is a real login shell on a real pty, so vim, tmux, colours, progress bars and
interactive prompts work. ⌘C and ⌘V reach the terminal while it has focus instead of copying
file paths. ⌘J still closes the panel from inside the shell. Escape goes to the shell, because
vim needs it.

## Premises

- **The pty belongs to the main process.** It is the only process that can own one, and the
  renderer gets typed messages instead of a handle. Every message carries a session id so a
  replaced shell can never paint into the terminal that took its place.
- **One session per window.** Starting a new one disposes the old one. A window closing, or the
  app quitting, kills its shell.
- **The panel opens where the folder bar points.** The cwd is accepted only when it is an
  absolute path to an existing directory; anything else falls back to home, checked in main
  where the path crosses the boundary.
- **Closing hides the shell, it does not kill it.** Reopening in the same folder keeps the
  scrollback and whatever is running. Reopening in a different folder starts a fresh shell
  there, so the panel never claims a working directory the shell is not in.
- **A running shell is never moved under the user.** Navigating folders while the panel is open
  leaves the shell alone; the header keeps naming the folder the shell was started in.
- **⌘J is claimed in the capture phase.** It has to work while the xterm textarea has focus,
  which is also why the terminal releases the file selection's ⌘C/⌘X/⌘V/⌘Z while focused.
- **The palette follows the app.** Background and foreground come from the CSS tokens, and the
  16 ANSI colours switch with `prefers-color-scheme`, because xterm's defaults are built for a
  dark sheet.

## Why xterm.js and not libghostty

libghostty-vt 1.0 shipped on 2026-11-06 with a stable C ABI, and it is the emulation core only:
escape parsing, terminal state, scrollback, reflow. It ships no renderer and no pty. In an
Electron app that leaves three routes.

| Route                           | Cost                                                        | Verdict                                            |
| ------------------------------- | ----------------------------------------------------------- | -------------------------------------------------- |
| xterm.js + node-pty             | Days. The stack VS Code, Hyper and Theia ship               | Taken                                              |
| ghostty-web (libghostty in WASM) | Same work, xterm-compatible API, 0.4.0 and young            | The swap to make when Kitty graphics or Ghostty fidelity matter |
| libghostty-vt native + renderer | Own the renderer, selection, IME, links, resize reflow      | Months, for correctness we cannot measure yet      |
| Native NSView overlay           | Fight Electron's view layering, focus and DPI               | High risk for a file manager                       |

The premise to test was "we need Ghostty's engine". It does not survive: the engine draws
nothing, so the terminal still needs a renderer either way, and the renderer seam is the
expensive part. xterm.js puts a working terminal in front of the user now, and ghostty-web
exists to make the later swap an import change in one component.

## The bug the live run caught

Chromium pauses `ResizeObserver` callbacks and CSS transitions while the window is occluded, so
the first build opened the panel with a one-row terminal and never refitted it. The panel now
animates an outer box while an inner box already carries the final height, and a layout effect
fits the terminal as soon as the panel opens. Fitting no longer depends on a layout event.

## Verification

Unit tests cover the size clamp that both processes share.

`bun apps/desktop/scripts/terminalProbe.ts <port> <folder>` launches nothing itself; it drives
a running app over the DevTools protocol and reads the painted rows. That is deliberate: the
check reads what the window drew, not what the IPC answered. Run the app with
`NUFILES_START_PATH` set to the same folder, with the window in front.

| Check                                            | Result |
| ------------------------------------------------ | ------ |
| panel starts closed                              | pass   |
| ⌘J opens the panel at 280px                      | pass   |
| the terminal fills the panel (17 rows)           | pass   |
| header names the browsed folder                  | pass   |
| the shell starts in the browsed folder           | pass   |
| the pty sees `TERM=xterm-256color`, `TERM_PROGRAM=NuFiles` | pass |
| the shell can write in the folder                | pass   |
| a plain `j` does not toggle the panel            | pass   |
| ⌘J closes the panel                              | pass   |
| reopening keeps the shell's scrollback           | pass   |
| ⌘V pastes into the shell, not the file list      | pass   |
| reopening in another folder starts a shell there | pass   |
| the new shell is in the new folder               | pass   |
| no console errors                                | pass   |

Run twice: once against the first build, which failed on the one-row terminal, and once against
the fix, where all fourteen checks pass. ⌘C was checked by hand: a mouse drag over a line, a
real ⌘C through System Events, and `pbpaste` returned the selected text.

Screenshots of the closed, dark and light states were taken over the same protocol.

## Not covered

- Kitty graphics, images in the terminal, and the rest of the Ghostty emulation differences.
- Persisting the panel height or its open state across restarts.
- A terminal for a future SSH session; this one is a local shell only.
