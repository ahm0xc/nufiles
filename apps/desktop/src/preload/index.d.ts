import type { ElectronAPI } from "@electron-toolkit/preload";
import type { FilesApi } from "../shared/files";
import type { TerminalApi } from "../shared/terminal";

declare global {
  interface Window {
    electron: ElectronAPI;
    api: { files: FilesApi; terminal: TerminalApi };
  }
}
