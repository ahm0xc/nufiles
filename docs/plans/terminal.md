# Terminal

Implemented 2026-11-29 as five commits on `main`, plus this record. Each unit ended green on
`bun run check-types && bun run lint && bun run fmt:check && bun test` (181 tests).

| Commit    | Change                                                   |
| --------- | -------------------------------------------------------- |
| `ebeb1d1` | Run a shell in a panel at the bottom of the window on ⌘J |
| `db56520` | Make the file list and the terminal one draggable split  |
| `45fa8be` | Render Nerd Font icons in the terminal                   |
| `8dfbd78` | Keep the terminal panel's state in step with the split   |
| `18d846f` | Start the terminal closed without spawning a shell       |

## What changes

⌘J opens a shell in a panel at the bottom of the window, started in the folder the path bar is
showing. The file list and the terminal are one vertical split: dragging the divider resizes
both panes, and the terminal closes with ⌘J again, the close button, or by dragging the divider
shut. Dragging the divider back up reopens it. Closing with ⌘J remembers the height the panel
had; a divider dragged to zero reopens at the minimum, since that is the size the drag left
behind.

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
- **The split owns whether the terminal is showing.** A drag, an arrow key on the divider and
  ⌘J all move the panel; the app mirrors the panel's resize events into one boolean and never
  writes the panel's height itself, so the two cannot disagree.
- **Closing hides the shell, it does not kill it.** Reopening in the same folder keeps the
  scrollback and whatever is running, at the last height. Reopening in a different folder
  starts a fresh shell there, so the panel never claims a working directory the shell is not
  in.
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

| Route                            | Cost                                                   | Verdict                                                         |
| -------------------------------- | ------------------------------------------------------ | --------------------------------------------------------------- |
| xterm.js + node-pty              | Days. The stack VS Code, Hyper and Theia ship          | Taken                                                           |
| ghostty-web (libghostty in WASM) | Same work, xterm-compatible API, 0.4.0 and young       | The swap to make when Kitty graphics or Ghostty fidelity matter |
| libghostty-vt native + renderer  | Own the renderer, selection, IME, links, resize reflow | Months, for correctness we cannot measure yet                   |
| Native NSView overlay            | Fight Electron's view layering, focus and DPI          | High risk for a file manager                                    |

The premise to test was "we need Ghostty's engine". It does not survive: the engine draws
nothing, so the terminal still needs a renderer either way, and the renderer seam is the
expensive part. xterm.js puts a working terminal in front of the user now, and ghostty-web
exists to make the later swap an import change in one component.

## Why the panel became a shadcn split

The first version animated one box's height and hosted xterm in an absolutely positioned
child. Only the bottom box changed size, the terminal host was out of the layout flow, and the
opening transition had to refit the terminal mid-animation to avoid a one-row grid. It also
held a second copy of the height in React state, next to the one the DOM already had.

`shadcn add resizable` gives a `Group`/`Panel`/`Separator` wrapper around
`react-resizable-panels` 4. The split now owns both sizes, the terminal sits in normal flow
inside its panel, drags are 1:1 with the pointer, arrow keys move a focused divider, and the
panel remembers the height it was dragged to before collapsing. The app keeps one boolean, mirrored from the
panel's resize events, so a drag that reaches zero, an arrow key that collapses the divider and
⌘J all close the terminal the same way, and ⌘J always reopens it in one press.

Panels transition `flex-grow` for 160ms when the split changes, and the transition is switched
off while a separator is being dragged, so the divider still tracks the pointer exactly. The
divider itself claims 6px of layout with a 1px line drawn through the middle: a hairline is
awkward to grab, and a one-pixel target loses half its area to the status footer. It stays
grabbable while the terminal is closed, which is how a drag brings the panel back.

The panel's default size is measured before the terminal is closed. An earlier cut collapsed the
panel on mount, before the library had reported that default; one launch then restored the
minimum instead of 280px, and another started a shell while the panel was still hidden. The
initial collapse now waits for the first size report, with the panel's own transitions off for
that one step so nothing flashes.

## Why the terminal bundles an icon font

`alias ls="eza --color=always --icons=always"` prints Nerd Fonts private-use glyphs, and no
macOS system font covers that range, so they came out as boxes. The app now ships Nerd Fonts'
symbols-only build as a 1.2 MB WOFF2 and lists it after the app font in xterm's family: cell
width still comes from SF Mono, and only glyphs the app font is missing fall through to the
icon font. The notice is in `THIRD_PARTY_NOTICES.md`.

## The bug the live run caught

Chromium pauses `ResizeObserver` callbacks and CSS transitions while the window is occluded, so
the first build opened the panel with a one-row terminal and never refitted it. The fix is the
same guarantee in both layouts: the terminal's size is in the DOM before the first fit, and a
layout effect fits as soon as the panel opens, so fitting never waits for a layout event. In
the split, that layout effect runs after the panel has been expanded, so the first fit measures
the real height.

## Verification

Unit tests cover the size clamp that both processes share.

`bun apps/desktop/scripts/terminalProbe.ts <port> <folder>` launches nothing itself; it drives
a running app over the DevTools protocol and reads the painted rows. That is deliberate: the
check reads what the window drew, not what the IPC answered. Run the app with
`NUFILES_START_PATH` set to the same folder, with the window in front.

| Check                                                      | Result |
| ---------------------------------------------------------- | ------ |
| panel starts closed                                        | pass   |
| ⌘J opens the panel at 280px                                | pass   |
| the terminal fills the panel (18 rows)                     | pass   |
| header names the browsed folder                            | pass   |
| dragging the separator resizes both panes                  | pass   |
| an arrow key on the divider closes the terminal            | pass   |
| one ⌘J reopens after a keyboard close                      | pass   |
| dragging the closed divider reopens the terminal           | pass   |
| `eza` icons render instead of boxes                        | pass   |
| the shell starts in the browsed folder                     | pass   |
| the pty sees `TERM=xterm-256color`, `TERM_PROGRAM=NuFiles` | pass   |
| the shell can write in the folder                          | pass   |
| a plain `j` does not toggle the panel                      | pass   |
| ⌘J closes the panel                                        | pass   |
| reopening keeps the shell's scrollback                     | pass   |
| ⌘V pastes into the shell, not the file list                | pass   |
| reopening in another folder starts a shell there           | pass   |
| the new shell is in the new folder                         | pass   |
| no console errors                                          | pass   |

Run against each layout: the first build failed on the one-row terminal, the rebuilt split
passes all eighteen checks. Closing was sampled by hand at 45ms and 105ms and landed at 120px
and 5px on the way from 280px to 0, so the open and close animation is real and not a snap.
⌘C was checked by hand: a mouse drag over a line, a real ⌘C through System Events, and
`pbpaste` returned the selected text.

Screenshots of the closed, dark and light states were taken over the same protocol.

## Not covered

- Kitty graphics, images in the terminal, and the rest of the Ghostty emulation differences.
- Persisting the panel height or its open state across restarts.
- A terminal for a future SSH session; this one is a local shell only.
