import { promises as fs } from "node:fs";
import type { FileHandle } from "node:fs/promises";
import { isTextName } from "../shared/preview";
import type { TextPreview } from "../shared/preview";

export const previewScheme = "nufiles-preview";

/** Bigger files stop here; the preview says so rather than loading all of it. */
const textLimitBytes = 2 * 1024 * 1024;

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The first chunk of a text file, refusing anything that looks binary. */
export async function readTextPreview(path: string): Promise<TextPreview> {
  if (!isTextName(path)) {
    return { ok: false, message: "No text preview is available for this file" };
  }

  let handle: FileHandle | null = null;

  try {
    handle = await fs.open(path, "r");

    const buffer = Buffer.alloc(textLimitBytes + 1);
    const { bytesRead } = await handle.read(buffer, 0, buffer.length, 0);
    const data = buffer.subarray(0, bytesRead);

    if (data.includes(0)) {
      return { ok: false, message: "This file is not plain text" };
    }

    return {
      ok: true,
      text: data.subarray(0, Math.min(bytesRead, textLimitBytes)).toString("utf8"),
      truncated: bytesRead > textLimitBytes,
    };
  } catch (error) {
    return { ok: false, message: messageOf(error) };
  } finally {
    await handle?.close().catch(() => undefined);
  }
}
