import { describe, expect, test } from "bun:test";
import type { FileEntry } from "./files";
import { isAudioName, isTextName, previewKindOf, previewUrl } from "./preview";

function entry(overrides: Partial<FileEntry> & { name: string }): FileEntry {
  return {
    path: `/tmp/${overrides.name}`,
    kind: "file",
    sizeBytes: 0,
    modifiedAtMs: 0,
    createdAtMs: 0,
    ...overrides,
  };
}

describe("previewKindOf", () => {
  test("picks a renderer by extension", () => {
    expect(previewKindOf(entry({ name: "photo.PNG" }))).toBe("image");
    expect(previewKindOf(entry({ name: "clip.mov" }))).toBe("video");
    expect(previewKindOf(entry({ name: "song.flac" }))).toBe("audio");
    expect(previewKindOf(entry({ name: "paper.pdf" }))).toBe("pdf");
    expect(previewKindOf(entry({ name: "app.tsx" }))).toBe("text");
  });

  test("falls back to the icon panel", () => {
    expect(previewKindOf(entry({ name: "archive.zip" }))).toBe("icon");
    expect(previewKindOf(entry({ name: "Folder", kind: "directory" }))).toBe("icon");
  });
});

describe("isTextName", () => {
  test("accepts extensions and bare file names", () => {
    expect(isTextName("notes.md")).toBe(true);
    expect(isTextName("Makefile")).toBe(true);
    expect(isTextName(".gitignore")).toBe(true);
    expect(isTextName("photo.png")).toBe(false);
  });

  test("ignores a leading dot with no extension", () => {
    expect(isTextName(".zshrc")).toBe(true);
    expect(isTextName(".DS_Store")).toBe(false);
  });
});

describe("isAudioName", () => {
  test("recognises common audio formats", () => {
    expect(isAudioName("voice.m4a")).toBe(true);
    expect(isAudioName("track.MP3")).toBe(true);
    expect(isAudioName("movie.mp4")).toBe(false);
  });
});

describe("previewUrl", () => {
  test("keeps the path in the query so spaces and unicode survive", () => {
    const url = previewUrl("/Users/me/My Photos/été.png");

    expect(url.startsWith("nufiles-preview://file/?path=")).toBe(true);
    expect(new URL(url).searchParams.get("path")).toBe("/Users/me/My Photos/été.png");
  });
});
