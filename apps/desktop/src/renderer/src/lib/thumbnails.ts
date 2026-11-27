import { useCallback, useEffect, useRef, useState } from "react";
import { isDocumentName } from "../../../shared/documents";
import { isAppBundleName } from "../../../shared/files";
import { isImageName } from "../../../shared/images";
import type { FileEntry } from "../../../shared/files";
import type { ThumbnailRequest } from "../../../shared/thumbnails";
import { thumbnailIdentity } from "../../../shared/thumbnails";
import { isVideoName } from "../../../shared/videos";

const concurrency = 3;

const results = new Map<string, string | null>();
const pending = new Map<string, Promise<string | null>>();

interface Queued {
  identity: string;
  request: ThumbnailRequest;
  resolve: (value: string | null) => void;
}

const queue: Queued[] = [];
let running = 0;

function pump(): void {
  while (running < concurrency && queue.length > 0) {
    const task = queue.shift();

    if (!task) {
      return;
    }

    running += 1;

    const finish = (value: string | null): string | null => {
      results.set(task.identity, value);
      pending.delete(task.identity);
      task.resolve(value);
      running -= 1;
      pump();
      return value;
    };

    window.api.files
      .thumbnail(task.request)
      .then((result) => finish(result.ok ? result.dataUrl : null))
      .catch(() => finish(null));
  }
}

function loadThumbnail(request: ThumbnailRequest): Promise<string | null> {
  const identity = thumbnailIdentity(request);
  const cached = results.get(identity);

  if (cached !== undefined) {
    return Promise.resolve(cached);
  }

  const inFlight = pending.get(identity);

  if (inFlight) {
    return inFlight;
  }

  const promise = new Promise<string | null>((resolve) => {
    queue.push({ identity, request, resolve });
    pump();
  });

  pending.set(identity, promise);
  return promise;
}

const observed = new WeakMap<Element, () => void>();

let observer: IntersectionObserver | null = null;

function ensureObserver(): IntersectionObserver {
  if (observer === null) {
    observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) {
            continue;
          }

          observer?.unobserve(entry.target);
          observed.get(entry.target)?.();
        }
      },
      { rootMargin: "200px" },
    );
  }

  return observer;
}

export function useThumbnail(
  entry: FileEntry,
  edge: number,
): { url: string | null; targetRef: (el: HTMLElement | null) => void } {
  const identity = thumbnailIdentity({
    path: entry.path,
    mtimeMs: entry.modifiedAtMs,
    sizeBytes: entry.sizeBytes,
    edge,
  });
  const [url, setUrl] = useState<string | null>(() => results.get(identity) ?? null);
  const [activeIdentity, setActiveIdentity] = useState(identity);
  const elementRef = useRef<HTMLElement | null>(null);
  const targetRef = useCallback((element: HTMLElement | null) => {
    elementRef.current = element;
  }, []);
  const wanted =
    entry.kind === "file"
      ? isImageName(entry.name) || isVideoName(entry.name) || isDocumentName(entry.name)
      : isAppBundleName(entry.name);

  if (activeIdentity !== identity) {
    setActiveIdentity(identity);
    setUrl(results.get(identity) ?? null);
  }

  useEffect(() => {
    if (results.has(identity)) {
      return;
    }

    const element = elementRef.current;

    if (!wanted || element === null) {
      return;
    }

    let cancelled = false;

    const start = (): void => {
      if (cancelled) {
        return;
      }

      void loadThumbnail({
        path: entry.path,
        mtimeMs: entry.modifiedAtMs,
        sizeBytes: entry.sizeBytes,
        edge,
      }).then((value) => {
        if (!cancelled) {
          setUrl(value);
        }

        return value;
      });
    };

    const io = ensureObserver();
    observed.set(element, start);
    io.observe(element);

    return () => {
      cancelled = true;
      observed.delete(element);
      io.unobserve(element);
    };
  }, [identity, wanted, entry, edge]);

  return {
    url,
    targetRef,
  };
}
