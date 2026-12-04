let electron = require("electron");
let node_child_process = require("node:child_process");
let node_path = require("node:path");
let node_util = require("node:util");
let _electron_toolkit_utils = require("@electron-toolkit/utils");
let node_fs = require("node:fs");
let node_os = require("node:os");
let node_crypto = require("node:crypto");
let node_stream = require("node:stream");
let node_fs_promises = require("node:fs/promises");
let node_pty = require("node-pty");
let path = require("path");
// src/shared/files.ts
function isAppBundleName(name) {
	return name.toLowerCase().endsWith(".app");
}
/** Dot-prefixed names are hidden files and folders. */
function isHiddenName(name) {
	return name.startsWith(".");
}
var kindLabels = {
	png: "PNG image",
	jpg: "JPEG image",
	jpeg: "JPEG image",
	gif: "GIF image",
	webp: "WebP image",
	heic: "HEIC image",
	svg: "SVG image",
	pdf: "PDF document",
	md: "Markdown",
	ts: "TypeScript",
	tsx: "TypeScript",
	js: "JavaScript",
	jsx: "JavaScript",
	json: "Text file",
	css: "Text file",
	html: "Text file",
	txt: "Text file",
	zip: "ZIP archive",
	tar: "Tar archive",
	gz: "Gzip archive",
	mp4: "Movie",
	mov: "Movie",
	mp3: "Audio",
	wav: "Audio",
	sh: "Shell script",
	yml: "YAML",
	yaml: "YAML",
	toml: "TOML"
};
/** The label the Kind column shows, and what sorting by kind compares. */
function kindLabel(entry) {
	if (entry.kind === "directory") return isAppBundleName(entry.name) ? "Application" : "Folder";
	const dot = entry.name.lastIndexOf(".");
	if (dot <= 0) return "File";
	const extension = entry.name.slice(dot + 1).toLowerCase();
	return Object.hasOwn(kindLabels, extension) ? kindLabels[extension] : `${extension.toUpperCase()} file`;
}
var permissionsSettingsUrl = "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders";
var filesChannel = {
	home: "files:home",
	list: "files:list",
	setSortOrder: "files:setSortOrder",
	columns: "files:columns",
	setColumns: "files:setColumns",
	rename: "files:rename",
	completePath: "files:completePath",
	resolvePath: "files:resolvePath",
	openPath: "files:openPath",
	openPermissions: "files:openPermissions",
	thumbnail: "files:thumbnail",
	readText: "files:readText",
	quickLookShow: "quicklook:show",
	quickLookHide: "quicklook:hide",
	quickLookEntry: "quicklook:entry",
	quickLookCurrent: "quicklook:current",
	quickLookClose: "quicklook:close",
	quickLookFocus: "quicklook:focus",
	quickLookContentSize: "quicklook:contentSize",
	quickLookClosed: "quicklook:closed",
	quickLookNavigate: "quicklook:navigate",
	favorites: "files:favorites",
	addFavorites: "files:addFavorites",
	moveFavorite: "files:moveFavorite",
	removeFavorite: "files:removeFavorite",
	restoreDefaults: "files:restoreDefaults",
	locations: "files:locations",
	locationsChanged: "files:locationsChanged",
	reveal: "files:reveal",
	openTerminal: "files:openTerminal",
	copyPaths: "files:copyPaths",
	paste: "files:paste",
	duplicate: "files:duplicate",
	trash: "files:trash",
	undo: "files:undo",
	createFolder: "files:createFolder",
	copyText: "files:copyText",
	startDrag: "files:startDrag",
	watch: "files:watch",
	changed: "files:changed",
	fileShortcutScope: "files:fileShortcutScope",
	fileShortcut: "files:fileShortcut",
	contextMenu: "files:contextMenu",
	search: "files:search",
	cancelSearch: "files:cancelSearch",
	searchResults: "files:searchResults"
};
// src/shared/search.ts
var searchDefaults = {
	limit: 200,
	budgetMs: 5e3
};
/**
* How well `name` matches `query`, or null when it does not match at all.
* Lower is better: 0 is the whole name, 1 starts with the query, 2 contains it.
*/
function scoreName(name, query) {
	const needle = query.trim().toLowerCase();
	if (needle.length === 0) return null;
	const folded = name.toLowerCase();
	if (folded === needle) return 0;
	if (folded.startsWith(needle)) return 1;
	return folded.includes(needle) ? 2 : null;
}
// src/shared/terminal.ts
var terminalChannel = {
	start: "terminal:start",
	write: "terminal:write",
	resize: "terminal:resize",
	stop: "terminal:stop",
	data: "terminal:data",
	exit: "terminal:exit"
};
var minCols = 1;
var maxCols = 500;
var minRows = 1;
var maxRows = 300;
function clamp(value, min, max) {
	const whole = Math.trunc(value);
	return Number.isNaN(whole) ? min : Math.min(Math.max(whole, min), max);
}
/** The size of a terminal fit to a window, kept whole and within sane bounds. */
function clampTerminalSize(cols, rows) {
	return {
		cols: clamp(cols, minCols, maxCols),
		rows: clamp(rows, minRows, maxRows)
	};
}
// src/shared/sorting.ts
/** Name with folders on top: what every folder shows until the user picks another order. */
var defaultSortOrder = {
	key: "name",
	direction: "ascending"
};
var sortKeys = /* @__PURE__ */ new Set([
	"name",
	"size",
	"modified",
	"created",
	"kind"
]);
function isSortOrder(value) {
	if (typeof value !== "object" || value === null) return false;
	const { key, direction } = value;
	return typeof key === "string" && sortKeys.has(key) && (direction === "ascending" || direction === "descending");
}
function isDefaultSortOrder(order) {
	return order.key === defaultSortOrder.key && order.direction === defaultSortOrder.direction;
}
var nameCollator = new Intl.Collator(void 0, {
	sensitivity: "base",
	numeric: true
});
var kindCollator = new Intl.Collator(void 0, { sensitivity: "base" });
function compareNames(a, b) {
	return nameCollator.compare(a.name, b.name);
}
function compareBy(a, b, key) {
	switch (key) {
		case "size": return (a.sizeBytes ?? 0) - (b.sizeBytes ?? 0);
		case "modified": return a.modifiedAtMs - b.modifiedAtMs;
		case "created": return a.createdAtMs - b.createdAtMs;
		case "kind": return kindCollator.compare(kindLabel(a), kindLabel(b));
		case "name": return compareNames(a, b);
	}
}
/**
* By name, folders stay above files whatever the direction. By anything else
* the two kinds mix, and entries that tie fall back to their names.
*/
function compareEntries(a, b, order) {
	const flip = order.direction === "descending" ? -1 : 1;
	if (order.key === "name") {
		if (a.kind !== b.kind) return a.kind === "directory" ? -1 : 1;
		return flip * compareNames(a, b);
	}
	const primary = flip * compareBy(a, b, order.key);
	return primary === 0 ? compareNames(a, b) : primary;
}
function sortEntries(entries, order) {
	if (order.key !== "kind") return entries.toSorted((a, b) => compareEntries(a, b, order));
	const flip = order.direction === "descending" ? -1 : 1;
	const labels = entries.map(kindLabel);
	const rank = /* @__PURE__ */ new Map();
	let next = 0;
	let previous;
	for (const label of [...new Set(labels)].toSorted(kindCollator.compare)) {
		if (previous !== void 0 && kindCollator.compare(previous, label) !== 0) next += 1;
		rank.set(label, next);
		previous = label;
	}
	return entries.map((entry, index) => ({
		entry,
		rank: rank.get(labels[index])
	})).toSorted((a, b) => flip * (a.rank - b.rank) || compareNames(a.entry, b.entry)).map((item) => item.entry);
}
// src/main/entries.ts
/** What one entry the disk just showed is, or null when it cannot be read at all. */
async function entryFromDirent(parent, dirent) {
	const path = (0, node_path.join)(parent, dirent.name);
	let stats;
	try {
		stats = await node_fs.promises.stat(path);
	} catch {
		try {
			stats = await node_fs.promises.lstat(path);
		} catch {
			return null;
		}
		return {
			name: dirent.name,
			path,
			kind: "file",
			sizeBytes: 0,
			modifiedAtMs: stats.mtimeMs,
			createdAtMs: stats.birthtimeMs
		};
	}
	if (stats.isDirectory()) return {
		name: dirent.name,
		path,
		kind: "directory",
		sizeBytes: null,
		modifiedAtMs: stats.mtimeMs,
		createdAtMs: stats.birthtimeMs
	};
	return {
		name: dirent.name,
		path,
		kind: "file",
		sizeBytes: stats.size,
		modifiedAtMs: stats.mtimeMs,
		createdAtMs: stats.birthtimeMs
	};
}
// src/main/fsOps.ts
async function exists(path) {
	try {
		await node_fs.promises.lstat(path);
		return true;
	} catch {
		return false;
	}
}
/**
* Whether two paths name the same item on disk. On a case-insensitive volume
* `a.txt` and `A.txt` do, which is what makes a case-only rename possible.
*/
async function sameItem(first, second) {
	try {
		const [a, b] = await Promise.all([node_fs.promises.lstat(first), node_fs.promises.lstat(second)]);
		return a.dev === b.dev && a.ino === b.ino;
	} catch {
		return false;
	}
}
/** Moves `from` to `to`, copying when the two are on different volumes. */
async function movePath(from, to) {
	try {
		await node_fs.promises.rename(from, to);
	} catch (error) {
		if (error.code !== "EXDEV") throw error;
		await node_fs.promises.cp(from, to, { recursive: true });
		await node_fs.promises.rm(from, {
			recursive: true,
			force: true
		});
	}
}
// src/main/sorting.ts
function storePath$2() {
	return (0, node_path.join)(electron.app.getPath("userData"), "sorting.json");
}
var cached$2 = null;
async function load$2() {
	if (cached$2 !== null) return cached$2;
	try {
		const parsed = JSON.parse(await node_fs.promises.readFile(storePath$2(), "utf8"));
		if (typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)) {
			cached$2 = Object.fromEntries(Object.entries(parsed).filter(([, order]) => isSortOrder(order)));
			return cached$2;
		}
	} catch {}
	cached$2 = {};
	return cached$2;
}
/** Folders the user never sorted are not stored at all. */
async function readSortOrder(path) {
	return (await load$2())[path] ?? defaultSortOrder;
}
async function setSortOrder(path, order) {
	if (!isSortOrder(order)) return;
	const next = { ...await load$2() };
	if (isDefaultSortOrder(order)) delete next[path];
	else next[path] = order;
	cached$2 = next;
	try {
		await node_fs.promises.writeFile(storePath$2(), `${JSON.stringify(next, null, 2)}\n`);
	} catch {}
}
// src/main/undo.ts
/** How many file actions one window can walk back. */
var undoLimit = 50;
var steps = [];
/** Records an inverse step, dropping the oldest once the stack passes its limit. */
function recordUndo(step) {
	steps.push(step);
	while (steps.length > undoLimit) steps.shift();
}
/**
* Puts `current` back where it came from. The destination is never overwritten:
* a name that reappeared, or one that no longer exists, is reported instead.
*/
async function moveBack(current, original) {
	if (!await exists(current)) throw new Error(`"${(0, node_path.basename)(current)}" is no longer there`);
	if (await exists(original) && !await sameItem(current, original)) throw new Error(`"${(0, node_path.basename)(original)}" already exists`);
	await movePath(current, original);
}
async function undoTrash(items) {
	const restored = [];
	const missing = [];
	for (const item of items) {
		if (!await exists(item.trashed)) {
			missing.push((0, node_path.basename)(item.original));
			continue;
		}
		await movePath(item.trashed, item.original);
		restored.push(item.original);
	}
	if (missing.length > 0) {
		const message = missing.length === 1 ? `"${missing[0]}" is no longer in the Trash` : `Restored ${restored.length}, but "${missing[0]}" is no longer in the Trash`;
		throw new Error(message);
	}
	return {
		undone: true,
		directories: unique(restored.map(node_path.dirname)),
		select: restored[0]
	};
}
async function undoMoves(items) {
	for (const item of items) await moveBack(item.to, item.from);
	return {
		undone: true,
		directories: unique(items.map((item) => (0, node_path.dirname)(item.from))),
		select: items[0].from
	};
}
async function undoCopies(created) {
	for (const path of created) await node_fs.promises.rm(path, {
		recursive: true,
		force: true
	});
	return {
		undone: true,
		directories: unique(created.map(node_path.dirname)),
		select: null
	};
}
async function undoNewFolder(path) {
	try {
		await node_fs.promises.rmdir(path);
	} catch (error) {
		const code = error.code;
		if (code === "ENOENT") return {
			undone: true,
			directories: [(0, node_path.dirname)(path)],
			select: null
		};
		if (code === "ENOTEMPTY" || code === "EEXIST") throw new Error(`"${(0, node_path.basename)(path)}" is not empty`, { cause: error });
		throw error;
	}
	return {
		undone: true,
		directories: [(0, node_path.dirname)(path)],
		select: null
	};
}
function unique(paths) {
	return [...new Set(paths)];
}
/** Reverses the most recently recorded action, or reports why it cannot. */
async function undoLast() {
	const step = steps.pop();
	if (step === void 0) return {
		undone: false,
		reason: "empty"
	};
	try {
		switch (step.kind) {
			case "trash": return await undoTrash(step.items);
			case "rename":
				await moveBack(step.to, step.from);
				return {
					undone: true,
					directories: [(0, node_path.dirname)(step.from)],
					select: step.from
				};
			case "copies": return await undoCopies(step.created);
			case "moves": return await undoMoves(step.items);
			case "new-folder": return await undoNewFolder(step.path);
		}
	} catch (error) {
		return {
			undone: false,
			reason: "failed",
			message: error instanceof Error ? error.message : String(error)
		};
	}
}
// src/main/files.ts
function homeDirectory() {
	return (0, node_os.homedir)();
}
var statConcurrency = 16;
async function describeEntries(parent, dirents) {
	const described = [];
	let cursor = 0;
	async function worker() {
		while (cursor < dirents.length) {
			const index = cursor;
			cursor += 1;
			described[index] = await entryFromDirent(parent, dirents[index]);
		}
	}
	const workers = Math.min(statConcurrency, dirents.length);
	await Promise.all(Array.from({ length: workers }, () => worker()));
	return described;
}
/** Dotfiles are hidden unless the list was asked to show them. */
async function readDirectory(path, showHidden = false) {
	const dirents = await node_fs.promises.readdir(path, { withFileTypes: true });
	const visible = showHidden ? dirents : dirents.filter((dirent) => !isHiddenName(dirent.name));
	const [described, order] = await Promise.all([describeEntries(path, visible), readSortOrder(path)]);
	return {
		path,
		sort: order,
		entries: sortEntries(described.filter((entry) => entry !== null), order)
	};
}
async function listDirectory(path, showHidden = false) {
	try {
		return {
			ok: true,
			listing: await readDirectory(path, showHidden)
		};
	} catch (error) {
		const code = error instanceof Error ? error.code : void 0;
		if (code === "EPERM" || code === "EACCES") return {
			ok: false,
			error: {
				code: "permission-denied",
				path,
				message: "You don't have permission to open this folder."
			}
		};
		if (code === "ENOENT") return {
			ok: false,
			error: {
				code: "not-found",
				path,
				message: "This folder no longer exists."
			}
		};
		return {
			ok: false,
			error: {
				code: "unknown",
				path,
				message: error instanceof Error ? error.message : String(error)
			}
		};
	}
}
async function renameEntry(path, newName) {
	const name = newName.trim();
	if (name.length === 0) throw new Error("Enter a name for this item");
	if (name.includes("/") || name === "." || name === "..") throw new Error("That name can't be used");
	const target = (0, node_path.join)((0, node_path.dirname)(path), name);
	if (target === path) return;
	if (await exists(target) && !await sameItem(path, target)) throw new Error("An item with that name already exists");
	await node_fs.promises.rename(path, target);
	recordUndo({
		kind: "rename",
		from: path,
		to: target
	});
}
var clipboard$1 = null;
function setClipboard(paths, mode) {
	clipboard$1 = {
		mode,
		paths: [...paths]
	};
}
async function isDirectory$1(path) {
	return (await node_fs.promises.stat(path)).isDirectory();
}
function splitExtension(name) {
	const index = name.lastIndexOf(".");
	if (index <= 0) return {
		base: name,
		extension: ""
	};
	return {
		base: name.slice(0, index),
		extension: name.slice(index)
	};
}
async function uniqueTarget(directory, name, directoryEntry) {
	const first = (0, node_path.join)(directory, name);
	if (!await exists(first)) return first;
	const { base, extension } = directoryEntry ? {
		base: name,
		extension: ""
	} : splitExtension(name);
	for (let index = 1;; index += 1) {
		const suffix = index === 1 ? " copy" : ` copy ${index}`;
		const candidate = (0, node_path.join)(directory, `${base}${suffix}${extension}`);
		if (!await exists(candidate)) return candidate;
	}
}
async function duplicateEntries(paths) {
	const created = [];
	try {
		for (const source of paths) {
			const directoryEntry = await isDirectory$1(source);
			const target = await uniqueTarget((0, node_path.dirname)(source), (0, node_path.basename)(source), directoryEntry);
			await node_fs.promises.cp(source, target, { recursive: true });
			created.push(target);
		}
	} finally {
		if (created.length > 0) recordUndo({
			kind: "copies",
			created
		});
	}
	return created;
}
/**
* Copies or moves the clipboard into `directory`. `move` ignores how the items
* were copied, so ⌘⌥V pastes a copy as a move and leaves nothing behind.
*/
async function pasteInto(directory, move = false) {
	const current = clipboard$1;
	if (current === null) return [];
	const mode = move ? "cut" : current.mode;
	const sources = [];
	for (const source of current.paths) try {
		const stats = await node_fs.promises.stat(source);
		sources.push({
			path: source,
			directoryEntry: stats.isDirectory()
		});
	} catch (error) {
		if (error.code !== "ENOENT") throw error;
	}
	if (sources.length === 0) {
		clipboard$1 = null;
		return [];
	}
	const created = [];
	const moves = [];
	try {
		for (const source of sources) {
			if (mode === "cut" && (0, node_path.dirname)(source.path) === directory) continue;
			const target = await uniqueTarget(directory, (0, node_path.basename)(source.path), source.directoryEntry);
			if (mode === "copy") await node_fs.promises.cp(source.path, target, { recursive: true });
			else {
				await movePath(source.path, target);
				moves.push({
					from: source.path,
					to: target
				});
			}
			created.push(target);
		}
	} finally {
		if (mode === "copy" && created.length > 0) recordUndo({
			kind: "copies",
			created
		});
		else if (moves.length > 0) recordUndo({
			kind: "moves",
			items: moves
		});
	}
	clipboard$1 = mode === "cut" ? null : {
		mode: "copy",
		paths: sources.map((source) => source.path)
	};
	return created;
}
async function createFolder(directory) {
	let index = 1;
	let candidate = (0, node_path.join)(directory, "New Folder");
	while (await exists(candidate)) {
		index += 1;
		candidate = (0, node_path.join)(directory, `New Folder ${index}`);
	}
	await node_fs.promises.mkdir(candidate);
	recordUndo({
		kind: "new-folder",
		path: candidate
	});
	return candidate;
}
/**
* The Trash that holds `source`: the user's own Trash on the boot volume, the
* volume's `.Trashes` anywhere else. Both are ordinary folders, so a move names
* its destination and undo can always put the item back.
*/
async function trashDirectoryFor(source, home) {
	const root = await volumeRoot(source);
	if (root === "/") return (0, node_path.join)(home, ".Trash");
	const perVolume = (0, node_path.join)(root, ".Trashes", String((0, node_os.userInfo)().uid));
	return await exists(perVolume) ? perVolume : (0, node_path.join)(home, ".Trash");
}
/** The mount point holding `path`, found by walking up until the device changes. */
async function volumeRoot(path) {
	const device = (await node_fs.promises.lstat(path)).dev;
	let current = (0, node_path.dirname)(path);
	for (;;) {
		const parent = (0, node_path.dirname)(current);
		if (parent === current) return current;
		if ((await node_fs.promises.lstat(parent)).dev !== device) return current;
		current = parent;
	}
}
/** A name in `directory` that is free, appending `2`, `3` … as needed. */
async function uniqueTrashTarget(directory, name) {
	const first = (0, node_path.join)(directory, name);
	if (!await exists(first)) return first;
	for (let index = 2;; index += 1) {
		const candidate = (0, node_path.join)(directory, `${name} ${index}`);
		if (!await exists(candidate)) return candidate;
	}
}
/**
* Moves every source into the Trash and records how to put each one back.
* The move is done here rather than by `shell.trashItem` because macOS refuses
* to list the Trash, so the name the OS picks cannot be learned and the item
* could not be restored.
*/
async function trashEntries(sources, home) {
	const items = [];
	try {
		for (const source of sources) {
			const target = await uniqueTrashTarget(await trashDirectoryFor(source, home), (0, node_path.basename)(source));
			await movePath(source, target);
			items.push({
				original: source,
				trashed: target
			});
		}
	} finally {
		if (items.length > 0) recordUndo({
			kind: "trash",
			items
		});
	}
	return items;
}
// src/shared/favorites.ts
/**
* Puts the favorite at `path` in front of index `toIndex` of the original list,
* which is where the drop indicator was drawn: dropping below a row keeps it
* after that row.
*/
function moveFavorite$1(favorites, path, toIndex) {
	const from = favorites.findIndex((favorite) => favorite.path === path);
	if (from === -1 || toIndex === from || toIndex === from + 1) return favorites;
	const moved = favorites[from];
	const rest = favorites.filter((_, index) => index !== from);
	const target = Math.min(Math.max(toIndex > from ? toIndex - 1 : toIndex, 0), rest.length);
	return [
		...rest.slice(0, target),
		moved,
		...rest.slice(target)
	];
}
// src/main/favorites.ts
var kinds = /* @__PURE__ */ new Set([
	"home",
	"documents",
	"downloads",
	"applications",
	"desktop",
	"movies",
	"folder"
]);
/** Shown until the user drags their own folders in or reorders the list. */
function defaults() {
	return [
		{
			kind: "home",
			label: "Home",
			path: electron.app.getPath("home")
		},
		{
			kind: "documents",
			label: "Documents",
			path: electron.app.getPath("documents")
		},
		{
			kind: "downloads",
			label: "Downloads",
			path: electron.app.getPath("downloads")
		},
		{
			kind: "applications",
			label: "Applications",
			path: "/Applications"
		},
		{
			kind: "desktop",
			label: "Desktop",
			path: electron.app.getPath("desktop")
		},
		{
			kind: "movies",
			label: "Movies",
			path: electron.app.getPath("videos")
		}
	];
}
function isFavorite(value) {
	if (typeof value !== "object" || value === null) return false;
	const { kind, label, path } = value;
	return typeof label === "string" && typeof path === "string" && typeof kind === "string" && kinds.has(kind);
}
function storePath$1() {
	return (0, node_path.join)(electron.app.getPath("userData"), "favorites.json");
}
var cached$1 = null;
async function load$1() {
	if (cached$1 !== null) return cached$1;
	try {
		const parsed = JSON.parse(await node_fs.promises.readFile(storePath$1(), "utf8"));
		if (Array.isArray(parsed)) {
			const stored = parsed.filter(isFavorite);
			if (stored.length > 0) {
				cached$1 = stored;
				return stored;
			}
		}
	} catch {}
	cached$1 = defaults();
	return cached$1;
}
async function save(favorites) {
	cached$1 = favorites;
	try {
		await node_fs.promises.writeFile(storePath$1(), `${JSON.stringify(favorites, null, 2)}\n`);
	} catch {}
	return favorites;
}
function readFavorites() {
	return load$1();
}
async function moveFavorite(path, toIndex) {
	const favorites = await load$1();
	const moved = moveFavorite$1(favorites, path, toIndex);
	return moved === favorites ? favorites : save(moved);
}
async function removeFavorite(path) {
	const favorites = await load$1();
	const next = favorites.filter((favorite) => favorite.path !== path);
	return next.length === favorites.length ? favorites : save(next);
}
/** Adds back any system folder the user removed, keeping custom ones in place. */
async function restoreDefaults() {
	const favorites = await load$1();
	const missing = defaults().filter((favorite) => !favorites.some((existing) => existing.path === favorite.path));
	return missing.length === 0 ? favorites : save([...favorites, ...missing]);
}
async function addFavorites(paths, index) {
	const favorites = await load$1();
	const next = [...favorites];
	let insertAt = Math.min(Math.max(index, 0), next.length);
	let added = 0;
	let duplicate = false;
	for (const path of paths) {
		if (!(0, node_path.isAbsolute)(path)) continue;
		if (next.some((favorite) => favorite.path === path)) {
			duplicate = true;
			continue;
		}
		try {
			if (!(await node_fs.promises.stat(path)).isDirectory()) continue;
		} catch {
			continue;
		}
		next.splice(insertAt, 0, {
			kind: "folder",
			label: (0, node_path.basename)(path) || path,
			path
		});
		insertAt += 1;
		added += 1;
	}
	if (added === 0) return duplicate ? {
		ok: true,
		favorites
	} : {
		ok: false,
		message: "Only folders can be added to the sidebar"
	};
	return {
		ok: true,
		favorites: await save(next)
	};
}
// src/main/contextMenu.ts
/** Opens a native menu at the pointer and resolves with the id the user picked. */
function showContextMenu(window, request) {
	return new Promise((resolve) => {
		let picked = null;
		const template = [];
		request.groups.forEach((group, index) => {
			if (index > 0) template.push({ type: "separator" });
			for (const command of group) template.push({
				label: command.label,
				enabled: command.enabled,
				...command.accelerator === void 0 ? {} : { accelerator: command.accelerator },
				...command.type === void 0 ? {} : { type: command.type },
				...command.checked === void 0 ? {} : { checked: command.checked },
				click: () => {
					picked = command.id;
				}
			});
		});
		electron.Menu.buildFromTemplate(template).popup({
			...window === null ? {} : { window },
			x: Math.round(request.x),
			y: Math.round(request.y),
			callback: () => resolve(picked)
		});
	});
}
// src/shared/columns.ts
/** The columns the list can show, in heading order. */
var columnKeys = [
	"name",
	"size",
	"modified",
	"created",
	"kind"
];
var defaultColumns = {
	name: true,
	size: true,
	modified: false,
	created: true,
	kind: true
};
function isColumns(value) {
	if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
	const record = value;
	return record["name"] === true && columnKeys.every((key) => typeof record[key] === "boolean");
}
// src/main/columns.ts
function storePath() {
	return (0, node_path.join)(electron.app.getPath("userData"), "columns.json");
}
var cached = null;
async function load() {
	if (cached !== null) return cached;
	try {
		const parsed = JSON.parse(await node_fs.promises.readFile(storePath(), "utf8"));
		if (isColumns(parsed)) {
			cached = parsed;
			return cached;
		}
	} catch {}
	cached = defaultColumns;
	return cached;
}
function readColumns() {
	return load();
}
async function setColumns(columns) {
	if (!isColumns(columns)) return;
	cached = columns;
	try {
		await node_fs.promises.writeFile(storePath(), `${JSON.stringify(columns, null, 2)}\n`);
	} catch {}
}
// src/shared/locations.ts
/**
* The mounted volumes worth listing: folders only, no hidden mounts, sorted by
* label. The boot disk's `/Volumes/Macintosh HD` is a symlink, so a readdir
* reports it as not a directory and it drops out with the files.
*/
function volumeLocations(entries) {
	return entries.filter((entry) => entry.isDirectory && !entry.name.startsWith(".")).toSorted((a, b) => a.name.localeCompare(b.name)).map((entry) => ({
		kind: "volume",
		label: entry.name,
		path: `/Volumes/${entry.name}`
	}));
}
// src/main/locations.ts
var volumesPath = "/Volumes";
var debounceMs$1 = 200;
async function isDirectory(path) {
	try {
		return (await node_fs.promises.stat(path)).isDirectory();
	} catch {
		return false;
	}
}
/** iCloud Drive only exists once the user turns it on, so it is stat-checked. */
function iCloudPath() {
	return (0, node_path.join)(electron.app.getPath("home"), "Library", "Mobile Documents", "com~apple~CloudDocs");
}
async function readLocations() {
	const locations = [];
	const icloud = iCloudPath();
	if (await isDirectory(icloud)) locations.push({
		kind: "icloud",
		label: "iCloud Drive",
		path: icloud
	});
	let volumes = [];
	try {
		volumes = (await node_fs.promises.readdir(volumesPath, { withFileTypes: true })).map((entry) => ({
			name: entry.name,
			isDirectory: entry.isDirectory()
		}));
	} catch {}
	return [...locations, ...volumeLocations(volumes)];
}
/** Mounts change in bursts, so one refetch stands in for the whole burst. */
function watchLocations(onChange) {
	let timer = null;
	try {
		const watcher = (0, node_fs.watch)(volumesPath, () => {
			if (timer !== null) clearTimeout(timer);
			timer = setTimeout(() => {
				timer = null;
				onChange();
			}, debounceMs$1);
		});
		return () => {
			if (timer !== null) clearTimeout(timer);
			watcher.close();
		};
	} catch {
		return () => void 0;
	}
}
// src/main/pathCompletion.ts
/** More suggestions than a dialog can show at once would only slow it down. */
var completionLimit = 50;
/**
* The absolute path `text` names: a leading `~` is the home folder, a relative
* path is resolved against `base`, and everything else is used as it is.
*/
function expandPath(text, base, home = (0, node_os.homedir)()) {
	const trimmed = text.trim();
	if (trimmed === "") return base;
	if (trimmed === "~") return home;
	if (trimmed.startsWith("~/")) return (0, node_path.resolve)(home, trimmed.slice(2));
	return (0, node_path.resolve)(base, trimmed);
}
/**
* Splits typed text into the folder to read and the name prefix to match. A
* trailing slash (or a last segment of `.`/`..`) lists that folder instead of
* completing a name inside its parent.
*/
function splitCompletionInput(text, base, home = (0, node_os.homedir)()) {
	const trimmed = text.trim();
	if (trimmed === "~" || trimmed.endsWith("/")) return {
		directory: expandPath(trimmed, base, home),
		prefix: ""
	};
	const slash = trimmed.lastIndexOf("/");
	const segment = slash === -1 ? trimmed : trimmed.slice(slash + 1);
	if (segment === "" || segment === "." || segment === "..") return {
		directory: expandPath(trimmed, base, home),
		prefix: ""
	};
	return {
		directory: expandPath(slash === -1 ? "" : trimmed.slice(0, slash + 1), base, home),
		prefix: segment
	};
}
/** Whether `path` is a folder, following symlinks to folders. */
async function isFolder(entryPath, direntIsDirectory, direntIsSymlink) {
	if (direntIsDirectory) return true;
	if (!direntIsSymlink) return false;
	try {
		return (await node_fs.promises.stat(entryPath)).isDirectory();
	} catch {
		return false;
	}
}
/**
* Folders whose names start with the typed prefix. Hidden folders are skipped
* unless the prefix itself starts with a dot, matching what the list shows.
*/
async function completePath(text, base, home = (0, node_os.homedir)()) {
	const { directory, prefix } = splitCompletionInput(text, base, home);
	const needle = prefix.toLowerCase();
	const showHidden = prefix.startsWith(".");
	const dirents = await node_fs.promises.readdir(directory, { withFileTypes: true }).catch(() => null);
	if (dirents === null) return {
		directory: null,
		entries: []
	};
	const matches = dirents.filter((dirent) => (showHidden || !dirent.name.startsWith(".")) && dirent.name.toLowerCase().startsWith(needle) && (dirent.isDirectory() || dirent.isSymbolicLink())).toSorted((left, right) => left.name.localeCompare(right.name, void 0, {
		numeric: true,
		sensitivity: "base"
	})).slice(0, completionLimit);
	return {
		directory,
		entries: (await Promise.all(matches.map(async (dirent) => {
			const path = (0, node_path.join)(directory, dirent.name);
			return await isFolder(path, dirent.isDirectory(), dirent.isSymbolicLink()) ? {
				name: dirent.name,
				path
			} : null;
		}))).filter((entry) => entry !== null)
	};
}
function failureMessage(error) {
	switch (error instanceof Error ? error.code : void 0) {
		case "ENOENT": return "That path doesn't exist.";
		case "ENOTDIR": return "That path is not a folder.";
		case "EACCES":
		case "EPERM": return "You don't have permission to open that path.";
		default: return error instanceof Error ? error.message : String(error);
	}
}
/**
* The folder or file a typed path names, so the dialog can open a folder or
* select a file in the folder that holds it.
*/
async function resolvePathTarget(text, base, home = (0, node_os.homedir)()) {
	const trimmed = text.trim();
	if (trimmed === "") return {
		ok: false,
		message: "Type a path to open."
	};
	const path = expandPath(trimmed, base, home);
	try {
		return {
			ok: true,
			target: {
				path,
				kind: (await node_fs.promises.stat(path)).isDirectory() ? "directory" : "file"
			}
		};
	} catch (error) {
		return {
			ok: false,
			message: failureMessage(error)
		};
	}
}
// src/shared/documents.ts
var documentExtensions = /* @__PURE__ */ new Set(["pdf", "epub"]);
function isDocumentName(name) {
	const lower = name.toLowerCase();
	const dot = lower.lastIndexOf(".");
	if (dot <= 0) return false;
	return documentExtensions.has(lower.slice(dot + 1));
}
// src/shared/images.ts
var imageExtensions = /* @__PURE__ */ new Set([
	"png",
	"jpg",
	"jpeg",
	"gif",
	"webp",
	"heic",
	"heif",
	"avif",
	"bmp",
	"tif",
	"tiff",
	"ico",
	"svg"
]);
function isImageName(name) {
	const lower = name.toLowerCase();
	const dot = lower.lastIndexOf(".");
	if (dot <= 0) return false;
	return imageExtensions.has(lower.slice(dot + 1));
}
// src/shared/thumbnails.ts
function thumbnailIdentity(request) {
	return `${request.path}\0${request.mtimeMs}\0${request.sizeBytes ?? -1}\0${request.edge}`;
}
// src/shared/videos.ts
var videoExtensions = /* @__PURE__ */ new Set([
	"mp4",
	"mov",
	"m4v",
	"mkv",
	"webm",
	"avi",
	"mpg",
	"mpeg",
	"wmv",
	"flv",
	"3gp",
	"ogv"
]);
function isVideoName(name) {
	const lower = name.toLowerCase();
	const dot = lower.lastIndexOf(".");
	if (dot <= 0) return false;
	return videoExtensions.has(lower.slice(dot + 1));
}
// src/main/thumbnails.ts
var memoryLimit = 128;
function validRequest(request) {
	return request.path.length > 0 && Number.isFinite(request.mtimeMs) && Number.isInteger(request.edge) && request.edge > 0 && (request.sizeBytes === null || Number.isFinite(request.sizeBytes) && request.sizeBytes >= 0);
}
function isThumbnailable(path) {
	return isImageName(path) || isVideoName(path) || isDocumentName(path) || isAppBundleName(path);
}
function dataUrlOf(png) {
	return `data:image/png;base64,${png.toString("base64")}`;
}
async function persist(cacheDir, key, png) {
	try {
		await node_fs.promises.mkdir(cacheDir, { recursive: true });
		await node_fs.promises.writeFile((0, node_path.join)(cacheDir, `${key}.png`), png);
	} catch {
		return;
	}
}
function createThumbnailer(cacheDir) {
	const memory = /* @__PURE__ */ new Map();
	const inFlight = /* @__PURE__ */ new Map();
	function remember(key, dataUrl) {
		if (memory.size >= memoryLimit) {
			const oldest = memory.keys().next().value;
			if (oldest !== void 0) memory.delete(oldest);
		}
		memory.set(key, dataUrl);
	}
	async function generate(request, key) {
		const started = Date.now();
		const image = await electron.nativeImage.createThumbnailFromPath(request.path, {
			width: request.edge * 2,
			height: request.edge * 2
		});
		if (image.isEmpty()) return { ok: false };
		const png = image.toPNG();
		await persist(cacheDir, key, png);
		if (process.env["NUFILES_THUMB_DEBUG"]) console.log(`[thumbnails] generated ${key} in ${Date.now() - started}ms`);
		return {
			ok: true,
			dataUrl: dataUrlOf(png)
		};
	}
	async function resolve(request, key) {
		try {
			return {
				ok: true,
				dataUrl: dataUrlOf(await node_fs.promises.readFile((0, node_path.join)(cacheDir, `${key}.png`)))
			};
		} catch {
			return generate(request, key);
		}
	}
	async function thumbnail(request) {
		if (!validRequest(request) || !isThumbnailable(request.path)) return { ok: false };
		const key = (0, node_crypto.createHash)("sha1").update(thumbnailIdentity(request)).digest("hex");
		const cached = memory.get(key);
		if (cached !== void 0) return {
			ok: true,
			dataUrl: cached
		};
		const pending = inFlight.get(key);
		if (pending) return pending;
		const task = (async () => {
			try {
				const result = await resolve(request, key);
				if (result.ok) remember(key, result.dataUrl);
				return result;
			} catch {
				return { ok: false };
			}
		})();
		inFlight.set(key, task);
		try {
			return await task;
		} finally {
			inFlight.delete(key);
		}
	}
	return { thumbnail };
}
// src/shared/preview.ts
var textExtensions = /* @__PURE__ */ new Set([
	"txt",
	"text",
	"md",
	"mdx",
	"markdown",
	"json",
	"jsonc",
	"json5",
	"js",
	"mjs",
	"cjs",
	"jsx",
	"ts",
	"mts",
	"cts",
	"tsx",
	"css",
	"scss",
	"sass",
	"less",
	"html",
	"htm",
	"xml",
	"plist",
	"yml",
	"yaml",
	"toml",
	"ini",
	"conf",
	"cfg",
	"env",
	"sh",
	"bash",
	"zsh",
	"fish",
	"command",
	"py",
	"pyi",
	"rb",
	"go",
	"rs",
	"java",
	"kt",
	"kts",
	"swift",
	"c",
	"h",
	"cc",
	"cpp",
	"cxx",
	"hpp",
	"hh",
	"hxx",
	"cs",
	"php",
	"sql",
	"graphql",
	"gql",
	"vue",
	"svelte",
	"astro",
	"csv",
	"tsv",
	"log",
	"diff",
	"patch",
	"lock"
]);
var textFileNames = /* @__PURE__ */ new Set([
	"makefile",
	"dockerfile",
	"license",
	"licence",
	"copying",
	"readme",
	"changelog",
	"authors",
	"procfile",
	"gemfile",
	"rakefile",
	"podfile",
	"brewfile",
	".gitignore",
	".gitattributes",
	".gitmodules",
	".npmrc",
	".nvmrc",
	".env",
	".zshrc",
	".bashrc",
	".bash_profile",
	".profile"
]);
function extensionOf(name) {
	const dot = name.lastIndexOf(".");
	return dot > 0 ? name.slice(dot + 1).toLowerCase() : null;
}
function isTextName(name) {
	const lower = name.toLowerCase();
	if (textFileNames.has(lower)) return true;
	const extension = extensionOf(lower);
	return extension !== null && textExtensions.has(extension);
}
// src/main/preview.ts
var previewScheme = "nufiles-preview";
/** Bigger files stop here; the preview says so rather than loading all of it. */
var textLimitBytes = 2097152;
function messageOf$1(error) {
	return error instanceof Error ? error.message : String(error);
}
/** The first chunk of a text file, refusing anything that looks binary. */
async function readTextPreview(path) {
	if (!isTextName(path)) return {
		ok: false,
		message: "No text preview is available for this file"
	};
	let handle = null;
	try {
		handle = await node_fs.promises.open(path, "r");
		const buffer = Buffer.alloc(2097153);
		const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0);
		const data = buffer.subarray(0, bytesRead);
		if (data.includes(0)) return {
			ok: false,
			message: "This file is not plain text"
		};
		return {
			ok: true,
			text: data.subarray(0, Math.min(bytesRead, textLimitBytes)).toString("utf8"),
			truncated: bytesRead > textLimitBytes
		};
	} catch (error) {
		return {
			ok: false,
			message: messageOf$1(error)
		};
	} finally {
		await handle?.close().catch(() => void 0);
	}
}
// src/main/previewProtocol.ts
var mimeTypes = {
	mp4: "video/mp4",
	m4v: "video/x-m4v",
	mov: "video/quicktime",
	mkv: "video/x-matroska",
	webm: "video/webm",
	avi: "video/x-msvideo",
	mpg: "video/mpeg",
	mpeg: "video/mpeg",
	wmv: "video/x-ms-wmv",
	flv: "video/x-flv",
	"3gp": "video/3gpp",
	ogv: "video/ogg",
	mp3: "audio/mpeg",
	wav: "audio/wav",
	m4a: "audio/mp4",
	aac: "audio/aac",
	flac: "audio/flac",
	ogg: "audio/ogg",
	oga: "audio/ogg",
	opus: "audio/ogg",
	aiff: "audio/aiff",
	aif: "audio/aiff",
	wma: "audio/x-ms-wma",
	png: "image/png",
	jpg: "image/jpeg",
	jpeg: "image/jpeg",
	gif: "image/gif",
	webp: "image/webp",
	avif: "image/avif",
	bmp: "image/bmp",
	svg: "image/svg+xml",
	ico: "image/x-icon",
	tif: "image/tiff",
	tiff: "image/tiff",
	heic: "image/heic",
	pdf: "application/pdf",
	txt: "text/plain; charset=utf-8",
	text: "text/plain; charset=utf-8",
	md: "text/plain; charset=utf-8",
	json: "application/json; charset=utf-8",
	xml: "application/xml; charset=utf-8",
	html: "text/html; charset=utf-8",
	htm: "text/html; charset=utf-8",
	css: "text/css; charset=utf-8",
	js: "text/javascript; charset=utf-8",
	mjs: "text/javascript; charset=utf-8",
	ts: "text/plain; charset=utf-8",
	tsx: "text/plain; charset=utf-8",
	jsx: "text/plain; charset=utf-8",
	yml: "text/plain; charset=utf-8",
	yaml: "text/plain; charset=utf-8",
	toml: "text/plain; charset=utf-8",
	csv: "text/csv; charset=utf-8",
	log: "text/plain; charset=utf-8"
};
function mimeTypeOf(path) {
	const extension = (0, node_path.extname)(path).slice(1).toLowerCase();
	return Object.hasOwn(mimeTypes, extension) ? mimeTypes[extension] : "application/octet-stream";
}
/**
* Parses one `bytes=` range against a file's size. Returns null when the header
* cannot be satisfied, which the caller answers with 416 so the player stops
* asking for bytes that do not exist.
*/
function parseByteRange(header, size) {
	if (header === null || size <= 0) return null;
	const match = /^bytes=(\d*)-(\d*)$/.exec(header.trim());
	if (match === null) return null;
	const [, startText, endText] = match;
	if (startText === "" && endText === "") return null;
	if (startText === "") {
		const suffix = Number(endText);
		if (!Number.isFinite(suffix) || suffix <= 0) return null;
		return {
			start: Math.max(0, size - suffix),
			end: size - 1
		};
	}
	const start = Number(startText);
	const end = endText === "" ? size - 1 : Math.min(Number(endText), size - 1);
	if (!Number.isFinite(start) || start >= size || end < start) return null;
	return {
		start,
		end
	};
}
function bodyOf(path, range) {
	const stream = (0, node_fs.createReadStream)(path, range ?? {});
	return node_stream.Readable.toWeb(stream);
}
/**
* Serves a file for Quick Look. Chromium seeks media by re-requesting byte
* ranges, so a plain 200 response leaves every video stuck at the start; each
* answer has to advertise `Accept-Ranges` and honour `Range` with a 206.
*/
async function previewFileResponse(request) {
	const path = new URL(request.url).searchParams.get("path");
	if (path === null || path === "") return new Response("Not found", { status: 404 });
	let size;
	try {
		const stats = await node_fs.promises.stat(path);
		if (!stats.isFile()) throw new Error("Not a file");
		size = stats.size;
	} catch {
		return new Response("Not found", { status: 404 });
	}
	const headers = new Headers({
		"Accept-Ranges": "bytes",
		"Content-Type": mimeTypeOf(path)
	});
	const requested = request.headers.get("Range");
	if (size === 0) return new Response(null, {
		status: 200,
		headers
	});
	const range = parseByteRange(requested, size);
	if (range === null) {
		if (requested !== null) {
			headers.set("Content-Range", `bytes */${size}`);
			return new Response(null, {
				status: 416,
				headers
			});
		}
		headers.set("Content-Length", String(size));
		return new Response(bodyOf(path, null), {
			status: 200,
			headers
		});
	}
	headers.set("Content-Length", String(range.end - range.start + 1));
	headers.set("Content-Range", `bytes ${range.start}-${range.end}/${size}`);
	return new Response(bodyOf(path, range), {
		status: 206,
		headers
	});
}
// src/main/quickLookWindow.ts
var minWindowWidth = 340;
var minWindowHeight = 220;
var previewWindow = null;
var owner = null;
var guardedOwner = null;
var pendingEntry = null;
var loaded = false;
var readyToShow = false;
var presented = false;
var pendingPresent = false;
/** Shows the window once it has painted, at the size the content asked for. */
function presentPreview() {
	const win = previewWindow;
	if (win === null || win.isDestroyed() || presented) return;
	if (!readyToShow) {
		pendingPresent = true;
		return;
	}
	win.show();
	presented = true;
}
function focusPreview() {
	if (previewWindow !== null && !previewWindow.isDestroyed() && previewWindow.isVisible()) previewWindow.focus();
}
/** While the preview is open, any focus pulled back to the file list bounces here. */
function guardOwnerFocus(ownerContents) {
	const ownerWindow = electron.BrowserWindow.fromWebContents(ownerContents);
	if (ownerWindow === null || guardedOwner === ownerWindow) return;
	releaseOwnerFocus();
	guardedOwner = ownerWindow;
	ownerWindow.on("focus", focusPreview);
}
function releaseOwnerFocus() {
	if (guardedOwner !== null && !guardedOwner.isDestroyed()) guardedOwner.removeListener("focus", focusPreview);
	guardedOwner = null;
}
function windowBackground() {
	if (process.platform === "darwin") return "#00000000";
	return electron.nativeTheme.shouldUseDarkColors ? "#0a0a0a" : "#ffffff";
}
/** macOS blurs the desktop behind the window; other platforms get the tint only. */
var glass = process.platform === "darwin" ? {
	transparent: true,
	vibrancy: "under-window",
	visualEffectState: "active"
} : {};
/**
* A preview window sized from the screen the file list is on, not from the file
* list itself, so a small browser still gets a large preview.
*/
function boundsFor(ownerContents) {
	const ownerWindow = electron.BrowserWindow.fromWebContents(ownerContents);
	const { workArea } = ownerWindow ? electron.screen.getDisplayMatching(ownerWindow.getBounds()) : electron.screen.getPrimaryDisplay();
	const width = Math.round(Math.min(Math.max(workArea.width * .62, 560), workArea.width));
	const height = Math.round(Math.min(Math.max(workArea.height * .72, 420), workArea.height));
	return {
		width,
		height,
		x: Math.round(workArea.x + (workArea.width - width) / 2),
		y: Math.round(workArea.y + (workArea.height - height) / 2)
	};
}
function sendEntry(entry) {
	if (previewWindow !== null && !previewWindow.isDestroyed() && loaded) previewWindow.webContents.send(filesChannel.quickLookEntry, entry);
}
/**
* Fits the window to the content: never bigger than 90% of the screen, never
* scaled past 1:1, and always keeping the content's aspect ratio. Header and
* footer keep their exact height, so the body is edge to edge.
*/
function resizeQuickLookContent(size) {
	const win = previewWindow;
	if (win === null || win.isDestroyed()) return;
	const { width: naturalWidth, height: naturalHeight } = size;
	if (!Number.isFinite(naturalWidth) || !Number.isFinite(naturalHeight)) return;
	if (naturalWidth <= 0 || naturalHeight <= 0) return;
	const { workArea } = electron.screen.getDisplayMatching(win.getBounds());
	const maxWidth = Math.round(workArea.width * .9);
	const maxHeight = Math.round(workArea.height * .9);
	const chrome = Math.round(Number.isFinite(size.chrome) ? Math.min(Math.max(size.chrome, 0), 240) : 78);
	const availableHeight = Math.max(120, maxHeight - chrome);
	let contentWidth;
	let contentHeight;
	if (size.fit) {
		const aspect = naturalWidth / naturalHeight;
		if (maxWidth / availableHeight > aspect) {
			contentHeight = availableHeight;
			contentWidth = contentHeight * aspect;
		} else {
			contentWidth = maxWidth;
			contentHeight = contentWidth / aspect;
		}
	} else {
		const scale = Math.min(1, maxWidth / naturalWidth, availableHeight / naturalHeight);
		contentWidth = naturalWidth * scale;
		contentHeight = naturalHeight * scale;
	}
	const width = Math.round(Math.min(maxWidth, Math.max(minWindowWidth, contentWidth)));
	const height = Math.round(Math.min(maxHeight, Math.max(minWindowHeight, contentHeight + chrome)));
	const current = win.getBounds();
	const centerX = current.x + current.width / 2;
	const centerY = current.y + current.height / 2;
	const x = Math.round(Math.min(Math.max(centerX - width / 2, workArea.x), workArea.x + workArea.width - width));
	const y = Math.round(Math.min(Math.max(centerY - height / 2, workArea.y), workArea.y + workArea.height - height));
	win.setBounds({
		x,
		y,
		width,
		height
	});
	presentPreview();
}
function createWindow$1(ownerContents) {
	const win = new electron.BrowserWindow({
		...boundsFor(ownerContents),
		title: "Quick Look",
		show: false,
		frame: false,
		resizable: true,
		movable: true,
		minWidth: minWindowWidth,
		minHeight: minWindowHeight,
		minimizable: false,
		maximizable: false,
		fullscreenable: false,
		skipTaskbar: true,
		acceptFirstMouse: true,
		backgroundColor: windowBackground(),
		...glass,
		webPreferences: {
			preload: (0, node_path.join)(__dirname, "../preload/index.js"),
			sandbox: false,
			plugins: true
		}
	});
	const syncBackground = () => {
		if (!win.isDestroyed()) win.setBackgroundColor(windowBackground());
	};
	if (process.platform === "darwin") win.setVisibleOnAllWorkspaces(true, {
		visibleOnFullScreen: true,
		skipTransformProcessType: true
	});
	electron.nativeTheme.on("updated", syncBackground);
	loaded = false;
	readyToShow = false;
	presented = false;
	pendingPresent = false;
	win.webContents.on("before-input-event", (event, input) => {
		if (input.type !== "keyDown" || input.isAutoRepeat) return;
		if (input.meta || input.control || input.alt) return;
		if (input.key === " " || input.code === "Space" || input.key === "Escape") {
			event.preventDefault();
			hideQuickLook();
		}
	});
	win.webContents.once("did-finish-load", () => {
		if (previewWindow !== win) return;
		loaded = true;
		if (pendingEntry !== null) sendEntry(pendingEntry);
	});
	win.once("ready-to-show", () => {
		if (previewWindow !== win) return;
		readyToShow = true;
		if (pendingPresent) presentPreview();
	});
	const fallback = setTimeout(() => {
		if (previewWindow === win) presentPreview();
	}, 400);
	win.on("closed", () => {
		clearTimeout(fallback);
		electron.nativeTheme.off("updated", syncBackground);
		if (previewWindow !== win) return;
		previewWindow = null;
		loaded = false;
		presented = false;
		readyToShow = false;
		pendingPresent = false;
		releaseOwnerFocus();
		const previousOwner = owner;
		owner = null;
		if (previousOwner !== null && !previousOwner.isDestroyed()) {
			previousOwner.send(filesChannel.quickLookClosed);
			electron.BrowserWindow.fromWebContents(previousOwner)?.focus();
		}
	});
	if (_electron_toolkit_utils.is.dev && process.env["ELECTRON_RENDERER_URL"]) win.loadURL(`${process.env["ELECTRON_RENDERER_URL"]}/preview.html`);
	else win.loadFile((0, node_path.join)(__dirname, "../renderer/preview.html"));
	return win;
}
/** Opens the preview for `entry`, or updates the one already open. */
function showQuickLook(ownerContents, entry) {
	owner = ownerContents;
	pendingEntry = entry;
	guardOwnerFocus(ownerContents);
	if (previewWindow === null || previewWindow.isDestroyed()) {
		previewWindow = createWindow$1(ownerContents);
		return;
	}
	sendEntry(entry);
}
/** Brings the preview to the front when something tries to focus the file list. */
function focusQuickLook() {
	focusPreview();
}
function hideQuickLook() {
	if (previewWindow !== null && !previewWindow.isDestroyed()) previewWindow.close();
}
/** The entry the open preview should show, fetched by the window on first paint. */
function currentQuickLookEntry() {
	return previewWindow === null || previewWindow.isDestroyed() ? null : pendingEntry;
}
/** Arrow keys pressed while the preview has focus move the file list selection. */
function forwardQuickLookNavigation(direction) {
	if (owner !== null && !owner.isDestroyed()) owner.send(filesChannel.quickLookNavigate, direction);
}
// src/main/shortcuts.ts
var shortcutByKey = {
	c: "copy",
	v: "paste",
	x: "cut",
	z: "undo"
};
/** ⌘⌥V turns a copied item into a move, the way Finder's "Move Item Here" does. */
var moveShortcutKey = "v";
/**
* On macOS the Edit menu owns ⌘C/⌘X/⌘V/⌘Z: the accelerator is resolved in the
* browser process and the keystroke never reaches the renderer. While the
* renderer has a file selection to act on it claims those keys, and they are
* turned into `files:fileShortcut` messages before the menu sees them.
*/
var active = /* @__PURE__ */ new WeakSet();
function setFileShortcutScope(webContents, enabled) {
	if (enabled) active.add(webContents);
	else active.delete(webContents);
}
function fileShortcutFor(input, platform = process.platform) {
	if (platform !== "darwin" || input.type !== "keyDown" || input.isAutoRepeat) return null;
	if (!input.meta || input.control || input.shift) return null;
	const key = input.key.toLowerCase();
	if (input.alt) return key === moveShortcutKey || input.code?.toLowerCase() === `key${moveShortcutKey}` ? "paste-move" : null;
	return Object.hasOwn(shortcutByKey, key) ? shortcutByKey[key] : null;
}
/** Claims the keystroke before the Edit menu does, when the renderer asked for it. */
function interceptFileShortcut(webContents, input, prevent) {
	if (!active.has(webContents)) return;
	const shortcut = fileShortcutFor(input);
	if (shortcut === null) return;
	prevent();
	webContents.send(filesChannel.fileShortcut, shortcut);
}
// src/main/search.ts
/** A batch goes out on whichever comes first, so a slow folder still shows progress. */
var batchSize = 25;
var batchIntervalMs = 60;
/**
* How many folders are read at once. One at a time left the disk idle between
* reads; on a real tree eight is about eight times faster, and more gains little.
*/
var walkConcurrency = 8;
var readEntries = (path) => (0, node_fs_promises.readdir)(path, { withFileTypes: true });
/**
* Walks `request.root` and yields the entries whose names match, in whatever
* order the folders finish reading. Only matching entries are stat-ed: a miss
* costs one directory read and nothing else.
*
* Hidden entries are skipped, app bundles and symlinked folders are reported
* but not walked into, and folders that cannot be read are passed over.
*/
async function* searchTree(request, signal, read = readEntries) {
	const startedAtMs = Date.now();
	const stack = [request.root];
	const reading = /* @__PURE__ */ new Set();
	let batch = [];
	let lastFlushMs = startedAtMs;
	let hits = 0;
	let seen = 0;
	let stats = 0;
	let truncated = false;
	const summary = () => ({
		truncated,
		seen,
		stats
	});
	if (request.query.trim() === "") return summary();
	const start = (directory) => {
		const loaded = {
			directory,
			dirents: null,
			read: Promise.resolve(null)
		};
		loaded.read = read(directory).then((dirents) => {
			loaded.dirents = dirents;
			return loaded;
		}, () => loaded);
		reading.add(loaded.read);
	};
	while (!truncated && (stack.length > 0 || reading.size > 0)) {
		if (signal.aborted) return summary();
		while (reading.size < walkConcurrency && stack.length > 0) start(stack.pop());
		const { directory, dirents, read: finished } = await Promise.race(reading);
		reading.delete(finished);
		for (const dirent of dirents ?? []) {
			if (signal.aborted) return summary();
			if (Date.now() - startedAtMs >= request.budgetMs) {
				truncated = true;
				break;
			}
			if (isHiddenName(dirent.name)) continue;
			seen += 1;
			const path = (0, node_path.join)(directory, dirent.name);
			if (dirent.isDirectory() && !isAppBundleName(dirent.name)) stack.push(path);
			const score = scoreName(dirent.name, request.query);
			if (score === null) continue;
			stats += 1;
			const entry = await entryFromDirent(directory, dirent);
			if (entry === null) continue;
			hits += 1;
			batch.push({
				...entry,
				relativePath: (0, node_path.relative)(request.root, path),
				score
			});
			if (hits >= request.limit) {
				truncated = true;
				break;
			}
			if (batch.length >= batchSize || Date.now() - lastFlushMs >= batchIntervalMs) {
				yield batch;
				batch = [];
				lastFlushMs = Date.now();
			}
		}
	}
	if (batch.length > 0) yield batch;
	return summary();
}
/**
* Runs one walk at a time and hands its batches to `emit`. Starting a new walk
* stops the old one, so a window never shows results from a query it left.
*/
function createSearchSession(emit, walk = searchTree) {
	let current = null;
	async function run(request, controller) {
		const finish = (truncated) => {
			emit({
				root: request.root,
				query: request.query,
				hits: [],
				done: true,
				truncated
			});
		};
		try {
			const iterator = walk(request, controller.signal);
			for (;;) {
				const next = await iterator.next();
				if (controller.signal.aborted) return;
				if (next.done) {
					finish(next.value.truncated);
					return;
				}
				emit({
					root: request.root,
					query: request.query,
					hits: next.value,
					done: false,
					truncated: false
				});
			}
		} catch {
			if (!controller.signal.aborted) finish(false);
		} finally {
			if (current === controller) current = null;
		}
	}
	return {
		start(request) {
			current?.abort();
			const controller = new AbortController();
			current = controller;
			run(request, controller);
		},
		cancel() {
			current?.abort();
			current = null;
		}
	};
}
// src/main/watcher.ts
var debounceMs = 150;
var retryDelayMs = 1e3;
var retryLimit = 5;
var watched = /* @__PURE__ */ new Map();
var hooked = /* @__PURE__ */ new Set();
var pending = /* @__PURE__ */ new Map();
function close(id) {
	const current = watched.get(id);
	if (!current) return;
	if (current.timer !== null) clearTimeout(current.timer);
	if (current.retry !== null) clearTimeout(current.retry);
	current.watcher?.close();
	watched.delete(id);
}
function isIgnored(filename) {
	return filename.startsWith(".");
}
/**
* Directory reads for one window run in order, so a listing read before an
* operation can never be pushed after the `files:list` result that read it
* again afterwards.
*/
function readListing(id, path, showHidden = false) {
	const next = (pending.get(id) ?? Promise.resolve()).then(() => listDirectory(path, showHidden));
	pending.set(id, next.catch(() => void 0));
	return next;
}
async function refresh(id, entry) {
	if (entry.refreshing) {
		entry.dirty = true;
		return;
	}
	entry.refreshing = true;
	try {
		const result = await readListing(id, entry.path, entry.showHidden);
		if (watched.get(id) !== entry || entry.sender.isDestroyed()) return;
		entry.sender.send(filesChannel.changed, result);
		if (!result.ok && result.error.code === "not-found") close(id);
	} finally {
		entry.refreshing = false;
	}
	if (entry.dirty && watched.get(id) === entry) {
		entry.dirty = false;
		schedule(id, entry);
	}
}
function schedule(id, entry) {
	if (entry.timer !== null) clearTimeout(entry.timer);
	entry.timer = setTimeout(() => {
		entry.timer = null;
		refresh(id, entry);
	}, debounceMs);
}
function retryAttach(id, entry) {
	if (watched.get(id) !== entry || entry.retry !== null || entry.attempts >= retryLimit) return;
	entry.attempts += 1;
	entry.retry = setTimeout(() => {
		entry.retry = null;
		attach(id, entry);
	}, retryDelayMs);
}
function attach(id, entry) {
	if (watched.get(id) !== entry) return;
	try {
		const watcher = (0, node_fs.watch)(entry.path, { persistent: true }, (_event, filename) => {
			const name = filename?.toString();
			if (name === void 0 || !isIgnored(name)) schedule(id, entry);
		});
		const recovered = entry.attempts > 0;
		entry.watcher = watcher;
		entry.attempts = 0;
		watcher.on("error", () => {
			watcher.close();
			entry.watcher = null;
			retryAttach(id, entry);
		});
		if (recovered) schedule(id, entry);
	} catch {
		retryAttach(id, entry);
	}
}
function unwatchDirectory(sender) {
	close(sender.id);
}
function watchDirectory(sender, path, showHidden = false) {
	close(sender.id);
	const entry = {
		path,
		showHidden,
		watcher: null,
		sender,
		timer: null,
		retry: null,
		attempts: 0,
		refreshing: false,
		dirty: false
	};
	watched.set(sender.id, entry);
	if (!hooked.has(sender.id)) {
		hooked.add(sender.id);
		sender.once("destroyed", () => {
			hooked.delete(sender.id);
			close(sender.id);
		});
	}
	attach(sender.id, entry);
}
// src/main/terminal.ts
var sessions = /* @__PURE__ */ new WeakMap();
var live = /* @__PURE__ */ new Set();
var nextId = 1;
function messageOf(error) {
	return error instanceof Error ? error.message : String(error);
}
/**
* The folder to start in. Only an absolute path to an existing directory is
* trusted; anything else falls back to the home folder.
*/
function terminalCwd(path) {
	if (!(0, node_path.isAbsolute)(path)) return (0, node_os.homedir)();
	try {
		return (0, node_fs.statSync)(path).isDirectory() ? path : (0, node_os.homedir)();
	} catch {
		return (0, node_os.homedir)();
	}
}
function dispose(session) {
	live.delete(session);
	try {
		session.pty.kill();
	} catch {}
}
/**
* Starts the shell for `contents`, replacing whatever session it had before.
* A failure to spawn is reported rather than thrown, so the renderer can show it.
*/
function startTerminal(contents, request) {
	stopTerminal(contents);
	const { cols, rows } = clampTerminalSize(request.cols, request.rows);
	let pty;
	try {
		pty = (0, node_pty.spawn)(process.env.SHELL || "/bin/zsh", ["-l"], {
			cols,
			rows,
			cwd: terminalCwd(request.cwd),
			env: {
				...process.env,
				TERM: "xterm-256color",
				COLORTERM: "truecolor",
				TERM_PROGRAM: "NuFiles"
			}
		});
	} catch (error) {
		return {
			ok: false,
			message: messageOf(error)
		};
	}
	const id = nextId;
	nextId += 1;
	const session = {
		id,
		pty
	};
	sessions.set(contents, session);
	live.add(session);
	pty.onData((data) => {
		if (sessions.get(contents) === session && !contents.isDestroyed()) contents.send(terminalChannel.data, {
			id,
			data
		});
	});
	pty.onExit(({ exitCode }) => {
		if (sessions.get(contents) === session) sessions.delete(contents);
		live.delete(session);
		if (!contents.isDestroyed()) contents.send(terminalChannel.exit, {
			id,
			exitCode
		});
	});
	return {
		ok: true,
		id
	};
}
/** Input for `id`, dropped when it names a session this window no longer has. */
function writeTerminal(contents, id, data) {
	const session = sessions.get(contents);
	if (session !== void 0 && session.id === id) session.pty.write(data);
}
function resizeTerminal(contents, id, cols, rows) {
	const session = sessions.get(contents);
	if (session === void 0 || session.id !== id) return;
	const size = clampTerminalSize(cols, rows);
	session.pty.resize(size.cols, size.rows);
}
/** Ends the shell this window owns, if there is one. */
function stopTerminal(contents) {
	const session = sessions.get(contents);
	if (session === void 0) return;
	sessions.delete(contents);
	dispose(session);
}
function stopAllTerminals() {
	for (const session of live) dispose(session);
	live.clear();
}
// resources/icon.png?asset
var icon_default = (0, path.join)(__dirname, "../../resources/icon.png");
// src/main/index.ts
var execFileAsync = (0, node_util.promisify)(node_child_process.execFile);
electron.protocol.registerSchemesAsPrivileged([{
	scheme: previewScheme,
	privileges: {
		standard: true,
		secure: true,
		supportFetchAPI: true,
		corsEnabled: true,
		stream: true
	}
}]);
function windowBackgroundColor() {
	return electron.nativeTheme.shouldUseDarkColors ? "#0e1116" : "#ffffff";
}
var dragIconEdge = 64;
var dragIcon = null;
/** A small icon under the cursor; falls back to the app icon for non-image entries. */
function dragImageOf(dataUrl) {
	if (dataUrl !== null && dataUrl.startsWith("data:image/png")) {
		const image = electron.nativeImage.createFromDataURL(dataUrl);
		if (!image.isEmpty()) return image.resize({
			width: dragIconEdge,
			height: dragIconEdge,
			quality: "good"
		});
	}
	dragIcon ??= electron.nativeImage.createFromPath(icon_default).resize({
		width: dragIconEdge,
		height: dragIconEdge,
		quality: "good"
	});
	return dragIcon;
}
var searches = /* @__PURE__ */ new WeakMap();
/** The one search session a window owns, made the first time it searches. */
function searchSession(contents) {
	const existing = searches.get(contents);
	if (existing !== void 0) return existing;
	const session = createSearchSession((batch) => {
		if (!contents.isDestroyed()) contents.send(filesChannel.searchResults, batch);
	});
	searches.set(contents, session);
	return session;
}
/** A request is trusted only once every field is the type the pty needs. */
function terminalStartRequest(value) {
	if (typeof value !== "object" || value === null) return null;
	const { cwd, cols, rows } = value;
	if (typeof cwd !== "string" || typeof cols !== "number" || typeof rows !== "number") return null;
	return {
		cwd,
		cols,
		rows
	};
}
function createWindow() {
	const mainWindow = new electron.BrowserWindow({
		width: 1080,
		height: 670,
		show: false,
		backgroundColor: windowBackgroundColor(),
		autoHideMenuBar: true,
		...process.platform === "darwin" ? {
			titleBarStyle: "hidden",
			trafficLightPosition: {
				x: 16,
				y: 14
			}
		} : {},
		...process.platform === "linux" ? { icon: icon_default } : {},
		webPreferences: {
			preload: (0, node_path.join)(__dirname, "../preload/index.js"),
			sandbox: false,
			plugins: true
		}
	});
	const syncBackground = () => {
		if (!mainWindow.isDestroyed()) mainWindow.setBackgroundColor(windowBackgroundColor());
	};
	electron.nativeTheme.on("updated", syncBackground);
	mainWindow.on("closed", () => electron.nativeTheme.off("updated", syncBackground));
	mainWindow.on("closed", () => hideQuickLook());
	const contents = mainWindow.webContents;
	mainWindow.on("closed", () => searches.get(contents)?.cancel());
	mainWindow.on("closed", () => stopTerminal(contents));
	mainWindow.on("ready-to-show", () => {
		mainWindow.show();
	});
	mainWindow.webContents.setWindowOpenHandler((details) => {
		electron.shell.openExternal(details.url);
		return { action: "deny" };
	});
	mainWindow.webContents.on("before-input-event", (event, input) => {
		interceptFileShortcut(mainWindow.webContents, input, () => event.preventDefault());
	});
	if (_electron_toolkit_utils.is.dev && process.env["ELECTRON_RENDERER_URL"]) mainWindow.loadURL(process.env["ELECTRON_RENDERER_URL"]);
	else mainWindow.loadFile((0, node_path.join)(__dirname, "../renderer/index.html"));
}
electron.app.whenReady().then(() => {
	electron.nativeTheme.themeSource = "system";
	if (_electron_toolkit_utils.is.dev && process.platform === "darwin") electron.app.dock?.setIcon(icon_default);
	electron.protocol.handle(previewScheme, (request) => previewFileResponse(request));
	_electron_toolkit_utils.electronApp.setAppUserModelId("me.ahm0xc.nufiles");
	electron.app.on("browser-window-created", (_, window) => {
		_electron_toolkit_utils.optimizer.watchWindowShortcuts(window);
	});
	const thumbnailer = createThumbnailer((0, node_path.join)(electron.app.getPath("userData"), "thumbnails"));
	electron.ipcMain.handle(filesChannel.home, () => _electron_toolkit_utils.is.dev && process.env["NUFILES_START_PATH"] ? process.env["NUFILES_START_PATH"] : homeDirectory());
	electron.ipcMain.handle(filesChannel.list, (event, path, showHidden) => readListing(event.sender.id, path, showHidden === true));
	electron.ipcMain.handle(filesChannel.setSortOrder, (_event, path, order) => setSortOrder(path, order));
	electron.ipcMain.handle(filesChannel.columns, () => readColumns());
	electron.ipcMain.handle(filesChannel.setColumns, (_event, columns) => setColumns(columns));
	electron.ipcMain.handle(filesChannel.rename, (_event, path, newName) => renameEntry(path, newName));
	electron.ipcMain.handle(filesChannel.completePath, (_event, text, base) => completePath(text, base));
	electron.ipcMain.handle(filesChannel.resolvePath, (_event, text, base) => resolvePathTarget(text, base));
	electron.ipcMain.handle(filesChannel.thumbnail, (_event, request) => thumbnailer.thumbnail(request));
	electron.ipcMain.handle(filesChannel.readText, (_event, path) => readTextPreview(path));
	electron.ipcMain.handle(filesChannel.quickLookShow, (event, entry) => showQuickLook(event.sender, entry));
	electron.ipcMain.handle(filesChannel.quickLookHide, () => hideQuickLook());
	electron.ipcMain.handle(filesChannel.quickLookCurrent, () => currentQuickLookEntry());
	electron.ipcMain.on(filesChannel.quickLookClose, () => hideQuickLook());
	electron.ipcMain.on(filesChannel.quickLookFocus, () => focusQuickLook());
	electron.ipcMain.on(filesChannel.quickLookContentSize, (_event, size) => resizeQuickLookContent(size));
	electron.ipcMain.on(filesChannel.quickLookNavigate, (_event, direction) => forwardQuickLookNavigation(direction));
	electron.ipcMain.handle(filesChannel.favorites, () => readFavorites());
	electron.ipcMain.handle(filesChannel.addFavorites, (_event, paths, index) => addFavorites(paths, index));
	electron.ipcMain.handle(filesChannel.moveFavorite, (_event, path, toIndex) => moveFavorite(path, toIndex));
	electron.ipcMain.handle(filesChannel.removeFavorite, (_event, path) => removeFavorite(path));
	electron.ipcMain.handle(filesChannel.restoreDefaults, () => restoreDefaults());
	electron.ipcMain.handle(filesChannel.locations, () => readLocations());
	electron.ipcMain.handle(filesChannel.openPath, async (_event, path) => {
		const message = await electron.shell.openPath(path);
		return message === "" ? { ok: true } : {
			ok: false,
			message: message || "Could not open file"
		};
	});
	electron.ipcMain.handle(filesChannel.openPermissions, () => electron.shell.openExternal(permissionsSettingsUrl));
	electron.ipcMain.handle(filesChannel.reveal, (_event, paths) => {
		for (const path of paths) electron.shell.showItemInFolder(path);
	});
	electron.ipcMain.handle(filesChannel.openTerminal, async (_event, path) => {
		if (process.platform !== "darwin") throw new Error("Opening a terminal is only supported on macOS");
		await execFileAsync("open", [
			"-a",
			"Terminal",
			path
		]);
	});
	electron.ipcMain.handle(filesChannel.copyPaths, (_event, paths, mode) => setClipboard(paths, mode));
	electron.ipcMain.handle(filesChannel.paste, (_event, directory, move) => pasteInto(directory, move === true));
	electron.ipcMain.handle(filesChannel.duplicate, (_event, paths) => duplicateEntries(paths));
	electron.ipcMain.handle(filesChannel.trash, (_event, paths) => trashEntries(paths, homeDirectory()));
	electron.ipcMain.handle(filesChannel.undo, () => undoLast());
	electron.ipcMain.handle(filesChannel.createFolder, (_event, directory) => createFolder(directory));
	electron.ipcMain.handle(filesChannel.copyText, (_event, text) => electron.clipboard.writeText(text));
	electron.ipcMain.on(filesChannel.startDrag, (event, payload) => {
		const paths = payload.paths.filter((path) => typeof path === "string" && path.length > 0);
		if (paths.length === 0) return;
		event.sender.startDrag({
			file: paths[0],
			files: paths,
			icon: dragImageOf(payload.icon)
		});
	});
	electron.ipcMain.handle(filesChannel.watch, (event, path, showHidden) => {
		if (path === null) {
			unwatchDirectory(event.sender);
			return;
		}
		watchDirectory(event.sender, path, showHidden === true);
	});
	electron.ipcMain.handle(filesChannel.fileShortcutScope, (event, active) => setFileShortcutScope(event.sender, active));
	electron.ipcMain.handle(filesChannel.contextMenu, (event, request) => showContextMenu(electron.BrowserWindow.fromWebContents(event.sender), request));
	electron.ipcMain.on(filesChannel.search, (event, root, query) => {
		if (typeof root !== "string" || typeof query !== "string" || root.length === 0) return;
		searchSession(event.sender).start({
			root,
			query,
			...searchDefaults
		});
	});
	electron.ipcMain.on(filesChannel.cancelSearch, (event) => {
		searches.get(event.sender)?.cancel();
	});
	electron.ipcMain.handle(terminalChannel.start, (event, value) => {
		const request = terminalStartRequest(value);
		if (request === null) return {
			ok: false,
			message: "Invalid terminal request"
		};
		return startTerminal(event.sender, request);
	});
	electron.ipcMain.on(terminalChannel.write, (event, id, data) => {
		if (typeof id !== "number" || typeof data !== "string") return;
		writeTerminal(event.sender, id, data);
	});
	electron.ipcMain.on(terminalChannel.resize, (event, id, cols, rows) => {
		if (typeof id !== "number" || typeof cols !== "number" || typeof rows !== "number") return;
		resizeTerminal(event.sender, id, cols, rows);
	});
	electron.ipcMain.on(terminalChannel.stop, (event) => stopTerminal(event.sender));
	const stopWatchingLocations = watchLocations(() => {
		for (const window of electron.BrowserWindow.getAllWindows()) window.webContents.send(filesChannel.locationsChanged);
	});
	electron.app.on("will-quit", () => stopWatchingLocations());
	electron.app.on("will-quit", () => stopAllTerminals());
	createWindow();
	electron.app.on("activate", function() {
		if (electron.BrowserWindow.getAllWindows().length === 0) createWindow();
	});
});
electron.app.on("window-all-closed", () => {
	if (process.platform !== "darwin") electron.app.quit();
});
