# NuFiles

A keyboard-first alternative to Finder for macOS. Browse, search, preview and manage your
files without reaching for the mouse, with a terminal built in right where you're working.

> **Status:** early-stage (0.1.1). Expect rough edges.

![NuFiles browsing the home folder](docs/screenshot.png)

## Features

- **File explorer:** browse, search, copy, cut, paste, move, rename, trash and undo, all from the keyboard.
- **Quick Look:** press Space for Finder's own preview of whatever is selected.
- **Search:** ⌘F walks the open folder and streams in matches as you type.
- **Terminal:** a built-in terminal in the folder you are browsing, toggled with ⌘J.
- **Type to jump:** start typing to move to a matching item.
- **Thumbnails, drag and drop, light and dark mode** that follow the system.

Planned: a lightweight code editor, and browsing remote machines over SSH.

## Install

Download the latest `.dmg` or `.zip` from the
[Releases page](https://github.com/ahm0xc/nufiles/releases), then drag **NuFiles** into
Applications.

The build is ad-hoc signed and not notarized, so macOS will block the first launch. Right-click
the app and choose **Open**, or run:

```sh
xattr -dr com.apple.quarantine /Applications/NuFiles.app
```

From 0.1.2 on, NuFiles updates itself. It checks GitHub Releases at launch and every six hours,
downloads a new version in the background, and installs it when you relaunch or quit. Use
**NuFiles → Check for Updates…** to check right away. You can turn this off in Settings → About.

Requires macOS 12 or later.

## Contributing

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) covers building from source, how
the code is laid out, testing and how to send a pull request.
