# Undo

Implemented 2026-11-28 as two commits on `main`, plus this record. Each unit ended green on
`bun run check-types && bun run lint && bun run fmt:check && bun test` (175 tests).

| Commit    | Change                                                         |
| --------- | -------------------------------------------------------------- |
| `6af3de3` | Record how to reverse each file change, and own the Trash move |
| `64a9341` | Claim ⌘Z in the file list and undo the last change             |

## What changes

Move to Trash, rename, duplicate, paste (copy and cut), and New Folder can be reversed with
⌘Z. The window reloads the folder that holds the restored item and selects it. A change made
in another folder still happens; the watcher refreshes whichever window shows that folder.

Undo does nothing when the history is empty. While a name is being edited, the file list
releases ⌘Z along with ⌘C/⌘X/⌘V, so the field keeps its own text undo.

## Premises

- **The main process owns the history.** It is the only place that touches the filesystem, so
  it is the only place that can record an inverse without the UI guessing. The renderer sends
  one message and reloads.
- **One history for the app**, capped at 50 steps. It is not per window and not per folder.
- **Copy and Cut alone record nothing.** They change no file, so there is nothing to put
  back; the move a paste makes is recorded instead.
- **Undo removes copies it made.** Duplicating and pasting a copy are reversed by deleting
  what was created, even if the user edited the copy meanwhile.
- **New Folder is only removed while empty.** A folder that gained files is the user's data;
  undo reports it is not empty and leaves it alone.
- **No redo.** ⌘⇧Z still belongs to the text fields.

## Why Move to Trash no longer calls `shell.trashItem`

Undo needs to know where the item went. macOS refuses to list `~/.Trash`
(`Operation not permitted`, Full Disk Access territory), and on a name collision it invents a
timestamped name that no API reports. Two probes with the same name produced `x.txt`, then
`x.txt 22-08-25-685.txt`; `shell.trashItem` returns nothing either time. With no readable
directory and no returned path, the item cannot be found again, so it could not be restored.

The move is now done by NuFiles:

- The boot volume's trash is `~/.Trash`; any other volume uses its own
  `.Trashes/<uid>` when that folder exists, else the home Trash. A `rename` is used, and the
  cross-volume copy path is the same one a paste already uses.
- A free name is chosen before the move (`a.txt`, then `a.txt 2`), so the destination is known
  exactly. Collisions no longer depend on a name the OS picks.
- The items still land in the system Trash, where Finder lists them and Empty Trash removes
  them. What is lost is Finder's Put Back, which has no public API to write, and, on a volume
  with no `.Trashes` folder, the item is copied to the home Trash instead of staying on its
  own volume. NuFiles' own undo replaces Put Back.

## Verification

Unit tests cover each inverse through the real forward functions: rename, duplicate,
paste-copy, paste-cut, New Folder (empty and non-empty), Move to Trash with and without a
name collision, an item already gone, and an empty history. The Trash tests use a temporary
home folder, so no test can touch the real `~/.Trash`.

The built app was launched against a temporary workspace and driven over the DevTools
protocol. Each action was performed through `window.api.files`, then ⌘Z was sent as a real
OS keystroke (`System Events`), because a CDP-dispatched key reaches the renderer but does
not fire `before-input-event`, which is where the shortcut is claimed.

| Check                                    | Result |
| ---------------------------------------- | ------ |
| ⌘Z undoes a rename                       | pass   |
| ⌘Z removes a duplicate                   | pass   |
| ⌘Z removes a copied file                 | pass   |
| ⌘Z moves a cut file back                 | pass   |
| ⌘Z removes a new folder                  | pass   |
| ⌘Z restores a trashed file               | pass   |
| ⌘Z with an empty history changes nothing | pass   |

The first live run also caught the Trash problem above: rename, duplicate, copy, cut and new
folder all passed while trash restore timed out, which is how the `shell.trashItem`
limitation surfaced.

Not covered: undo across an app restart, redo, and the Finder Put Back metadata.
