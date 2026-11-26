export interface ThumbnailRequest {
  path: string;
  mtimeMs: number;
  sizeBytes: number | null;
  edge: number;
}

export type ThumbnailResult = { ok: true; dataUrl: string } | { ok: false };

export function thumbnailIdentity(request: ThumbnailRequest): string {
  return `${request.path}\0${request.mtimeMs}\0${request.sizeBytes ?? -1}\0${request.edge}`;
}
