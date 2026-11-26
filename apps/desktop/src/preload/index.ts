import { contextBridge, ipcRenderer } from "electron";
import { electronAPI } from "@electron-toolkit/preload";
import { filesChannel } from "../shared/files";
import type { FilesApi } from "../shared/files";

const files: FilesApi = {
  home: () => ipcRenderer.invoke(filesChannel.home),
  list: (path) => ipcRenderer.invoke(filesChannel.list, path),
  rename: (path, newName) => ipcRenderer.invoke(filesChannel.rename, path, newName),
  openPath: (path) => ipcRenderer.invoke(filesChannel.openPath, path),
  openPermissionSettings: () => ipcRenderer.invoke(filesChannel.openPermissions),
  thumbnail: (request) => ipcRenderer.invoke(filesChannel.thumbnail, request),
  favorites: () => ipcRenderer.invoke(filesChannel.favorites),
  reveal: (paths) => ipcRenderer.invoke(filesChannel.reveal, paths),
  openTerminal: (path) => ipcRenderer.invoke(filesChannel.openTerminal, path),
  copyPaths: (paths, mode) => ipcRenderer.invoke(filesChannel.copyPaths, paths, mode),
  paste: (directory) => ipcRenderer.invoke(filesChannel.paste, directory),
  duplicate: (paths) => ipcRenderer.invoke(filesChannel.duplicate, paths),
  trash: (paths) => ipcRenderer.invoke(filesChannel.trash, paths),
  createFolder: (directory) => ipcRenderer.invoke(filesChannel.createFolder, directory),
  copyText: (text) => ipcRenderer.invoke(filesChannel.copyText, text),
};

// Custom APIs for renderer
const api = { files };

// Use `contextBridge` APIs to expose Electron APIs to
// renderer only if context isolation is enabled, otherwise
// just add to the DOM global.
if (process.contextIsolated) {
  try {
    contextBridge.exposeInMainWorld("electron", electronAPI);
    contextBridge.exposeInMainWorld("api", api);
  } catch (error) {
    console.error(error);
  }
} else {
  // @ts-ignore (define in dts)
  window.electron = electronAPI;
  // @ts-ignore (define in dts)
  window.api = api;
}
