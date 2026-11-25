import type { ElectronAPI } from "@electron-toolkit/preload";
import type { FilesApi } from "../shared/files";

declare global {
  interface Window {
    electron: ElectronAPI;
    api: { files: FilesApi };
  }
}
