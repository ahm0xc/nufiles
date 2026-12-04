let electron = require("electron");
let _electron_toolkit_preload = require("@electron-toolkit/preload");
// src/shared/files.ts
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
// src/shared/terminal.ts
var terminalChannel = {
	start: "terminal:start",
	write: "terminal:write",
	resize: "terminal:resize",
	stop: "terminal:stop",
	data: "terminal:data",
	exit: "terminal:exit"
};
// src/preload/index.ts
var api = {
	files: {
		home: () => electron.ipcRenderer.invoke(filesChannel.home),
		list: (path, showHidden) => electron.ipcRenderer.invoke(filesChannel.list, path, showHidden),
		setSortOrder: (path, order) => electron.ipcRenderer.invoke(filesChannel.setSortOrder, path, order),
		columns: () => electron.ipcRenderer.invoke(filesChannel.columns),
		setColumns: (columns) => electron.ipcRenderer.invoke(filesChannel.setColumns, columns),
		rename: (path, newName) => electron.ipcRenderer.invoke(filesChannel.rename, path, newName),
		completePath: (text, base) => electron.ipcRenderer.invoke(filesChannel.completePath, text, base),
		resolvePath: (text, base) => electron.ipcRenderer.invoke(filesChannel.resolvePath, text, base),
		openPath: (path) => electron.ipcRenderer.invoke(filesChannel.openPath, path),
		openPermissionSettings: () => electron.ipcRenderer.invoke(filesChannel.openPermissions),
		thumbnail: (request) => electron.ipcRenderer.invoke(filesChannel.thumbnail, request),
		readText: (path) => electron.ipcRenderer.invoke(filesChannel.readText, path),
		showQuickLook: (entry) => electron.ipcRenderer.invoke(filesChannel.quickLookShow, entry),
		hideQuickLook: () => electron.ipcRenderer.invoke(filesChannel.quickLookHide),
		closeQuickLook: () => electron.ipcRenderer.send(filesChannel.quickLookClose),
		focusQuickLook: () => electron.ipcRenderer.send(filesChannel.quickLookFocus),
		setQuickLookContentSize: (size) => electron.ipcRenderer.send(filesChannel.quickLookContentSize, size),
		navigateQuickLook: (direction) => electron.ipcRenderer.send(filesChannel.quickLookNavigate, direction),
		onQuickLookEntry: (listener) => {
			const handler = (_event, entry) => listener(entry);
			electron.ipcRenderer.on(filesChannel.quickLookEntry, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.quickLookEntry, handler);
			};
		},
		currentQuickLook: () => electron.ipcRenderer.invoke(filesChannel.quickLookCurrent),
		onQuickLookClosed: (listener) => {
			const handler = () => listener();
			electron.ipcRenderer.on(filesChannel.quickLookClosed, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.quickLookClosed, handler);
			};
		},
		onQuickLookNavigate: (listener) => {
			const handler = (_event, direction) => listener(direction);
			electron.ipcRenderer.on(filesChannel.quickLookNavigate, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.quickLookNavigate, handler);
			};
		},
		favorites: () => electron.ipcRenderer.invoke(filesChannel.favorites),
		addFavorites: (paths, index) => electron.ipcRenderer.invoke(filesChannel.addFavorites, paths, index),
		moveFavorite: (path, toIndex) => electron.ipcRenderer.invoke(filesChannel.moveFavorite, path, toIndex),
		removeFavorite: (path) => electron.ipcRenderer.invoke(filesChannel.removeFavorite, path),
		restoreDefaults: () => electron.ipcRenderer.invoke(filesChannel.restoreDefaults),
		locations: () => electron.ipcRenderer.invoke(filesChannel.locations),
		onLocationsChanged: (listener) => {
			const handler = () => listener();
			electron.ipcRenderer.on(filesChannel.locationsChanged, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.locationsChanged, handler);
			};
		},
		pathForFile: (file) => {
			const path = electron.webUtils.getPathForFile(file);
			return path === "" ? null : path;
		},
		reveal: (paths) => electron.ipcRenderer.invoke(filesChannel.reveal, paths),
		openTerminal: (path) => electron.ipcRenderer.invoke(filesChannel.openTerminal, path),
		copyPaths: (paths, mode) => electron.ipcRenderer.invoke(filesChannel.copyPaths, paths, mode),
		paste: (directory, move) => electron.ipcRenderer.invoke(filesChannel.paste, directory, move),
		duplicate: (paths) => electron.ipcRenderer.invoke(filesChannel.duplicate, paths),
		trash: (paths) => electron.ipcRenderer.invoke(filesChannel.trash, paths),
		undo: () => electron.ipcRenderer.invoke(filesChannel.undo),
		createFolder: (directory) => electron.ipcRenderer.invoke(filesChannel.createFolder, directory),
		copyText: (text) => electron.ipcRenderer.invoke(filesChannel.copyText, text),
		startDrag: (payload) => electron.ipcRenderer.send(filesChannel.startDrag, payload),
		watch: (path, showHidden) => electron.ipcRenderer.invoke(filesChannel.watch, path, showHidden),
		onChanged: (listener) => {
			const handler = (_event, result) => listener(result);
			electron.ipcRenderer.on(filesChannel.changed, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.changed, handler);
			};
		},
		setFileShortcutScope: (active) => electron.ipcRenderer.invoke(filesChannel.fileShortcutScope, active),
		showContextMenu: (request) => electron.ipcRenderer.invoke(filesChannel.contextMenu, request),
		onFileShortcut: (listener) => {
			const handler = (_event, shortcut) => listener(shortcut);
			electron.ipcRenderer.on(filesChannel.fileShortcut, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.fileShortcut, handler);
			};
		},
		search: (root, query) => electron.ipcRenderer.send(filesChannel.search, root, query),
		cancelSearch: () => electron.ipcRenderer.send(filesChannel.cancelSearch),
		onSearchResults: (listener) => {
			const handler = (_event, batch) => listener(batch);
			electron.ipcRenderer.on(filesChannel.searchResults, handler);
			return () => {
				electron.ipcRenderer.removeListener(filesChannel.searchResults, handler);
			};
		}
	},
	terminal: {
		start: (request) => electron.ipcRenderer.invoke(terminalChannel.start, request),
		write: (id, data) => electron.ipcRenderer.send(terminalChannel.write, id, data),
		resize: (id, cols, rows) => electron.ipcRenderer.send(terminalChannel.resize, id, cols, rows),
		stop: () => electron.ipcRenderer.send(terminalChannel.stop),
		onData: (listener) => {
			const handler = (_event, data) => listener(data);
			electron.ipcRenderer.on(terminalChannel.data, handler);
			return () => {
				electron.ipcRenderer.removeListener(terminalChannel.data, handler);
			};
		},
		onExit: (listener) => {
			const handler = (_event, exit) => listener(exit);
			electron.ipcRenderer.on(terminalChannel.exit, handler);
			return () => {
				electron.ipcRenderer.removeListener(terminalChannel.exit, handler);
			};
		}
	}
};
if (process.contextIsolated) try {
	electron.contextBridge.exposeInMainWorld("electron", _electron_toolkit_preload.electronAPI);
	electron.contextBridge.exposeInMainWorld("api", api);
} catch (error) {
	console.error(error);
}
else {
	window.electron = _electron_toolkit_preload.electronAPI;
	window.api = api;
}
