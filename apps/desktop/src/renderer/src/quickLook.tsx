/* oxlint-disable jsx-a11y/media-has-caption, jsx-a11y/prefer-tag-over-role, jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/no-static-element-interactions -- Quick Look is a keyboard-driven window; local media rarely carries a caption track */
import { useCallback, useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { kindLabel } from "../../shared/files";
import type { FileEntry } from "../../shared/files";
import { previewKindOf, previewUrl } from "../../shared/preview";
import type { PreviewKind } from "../../shared/preview";
import { fileIconUrl, folderIconUrl } from "./lib/fileIcons";
import { formatDate, formatSize } from "./lib/format";

type TextState =
  | { phase: "loading" }
  | { phase: "ready"; text: string; truncated: boolean }
  | { phase: "error"; message: string };

/** Reports a content's natural size so the window can fit it. */
type MeasureContent = (width: number, height: number, fit?: boolean) => void;

function TextPreview({
  entry,
  onMeasure,
}: {
  entry: FileEntry;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  const [text, setText] = useState<TextState>({ phase: "loading" });

  useEffect(() => {
    let active = true;

    window.api.files
      .readText(entry.path)
      .then((result) => {
        if (!active) {
          return undefined;
        }

        setText(
          result.ok
            ? { phase: "ready", text: result.text, truncated: result.truncated }
            : { phase: "error", message: result.message },
        );

        return undefined;
      })
      .catch((error: unknown) => {
        if (active) {
          setText({ phase: "error", message: String(error) });
        }
      });

    return () => {
      active = false;
    };
  }, [entry.path]);

  useEffect(() => {
    if (text.phase === "ready") {
      onMeasure(760, 600);
    }
  }, [text.phase, onMeasure]);

  if (text.phase === "loading") {
    return <span className="text-[13px] text-muted-foreground">Loading preview...</span>;
  }

  if (text.phase === "error") {
    return <IconPreview entry={entry} onMeasure={onMeasure} />;
  }

  return (
    <div className="flex h-full w-full flex-col">
      <pre className="min-h-0 flex-1 select-text overflow-auto whitespace-pre px-5 py-4 text-left font-mono text-[12px] leading-relaxed text-foreground selection:bg-primary/30">
        {text.text}
      </pre>
      {text.truncated ? (
        <div className="shrink-0 border-t border-border px-5 py-2 text-[11px] text-muted-foreground">
          Only the first 2 MB are shown.
        </div>
      ) : null}
    </div>
  );
}

function ImagePreview({
  entry,
  onMeasure,
}: {
  entry: FileEntry;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  const [failed, setFailed] = useState(false);

  if (failed) {
    return <IconPreview entry={entry} onMeasure={onMeasure} />;
  }

  return (
    <img
      src={previewUrl(entry.path)}
      alt={entry.name}
      draggable={false}
      onLoad={(event) =>
        onMeasure(event.currentTarget.naturalWidth, event.currentTarget.naturalHeight)
      }
      onError={() => setFailed(true)}
      className="max-h-full max-w-full object-contain"
    />
  );
}

function VideoPreview({
  entry,
  onMeasure,
}: {
  entry: FileEntry;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  const [failed, setFailed] = useState(false);

  if (failed) {
    return <IconPreview entry={entry} onMeasure={onMeasure} />;
  }

  return (
    <video
      key={entry.path}
      src={previewUrl(entry.path)}
      controls
      autoPlay
      onLoadedMetadata={(event) =>
        onMeasure(event.currentTarget.videoWidth, event.currentTarget.videoHeight)
      }
      onError={() => setFailed(true)}
      className="max-h-full max-w-full bg-black"
    />
  );
}

function AudioPreview({
  entry,
  onMeasure,
}: {
  entry: FileEntry;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!failed) {
      onMeasure(440, 240);
    }
  }, [failed, onMeasure]);

  if (failed) {
    return <IconPreview entry={entry} onMeasure={onMeasure} />;
  }

  return (
    <div className="flex w-full max-w-sm flex-col items-center gap-6">
      <img
        src={fileIconUrl(entry)}
        alt=""
        aria-hidden="true"
        className="size-20"
        draggable={false}
      />
      <span className="max-w-full truncate text-[14px] font-medium">{entry.name}</span>
      <audio
        key={entry.path}
        src={previewUrl(entry.path)}
        controls
        autoPlay
        onError={() => setFailed(true)}
        className="w-full"
      />
    </div>
  );
}

function PdfPreview({
  entry,
  onMeasure,
}: {
  entry: FileEntry;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    onMeasure(8.5, 11, true);
  }, [onMeasure]);

  if (failed) {
    return <IconPreview entry={entry} onMeasure={onMeasure} />;
  }

  return (
    <iframe
      key={entry.path}
      title={entry.name}
      src={previewUrl(entry.path)}
      onError={() => setFailed(true)}
      className="h-full w-full border-0 bg-white"
    />
  );
}

function IconPreview({
  entry,
  onMeasure,
}: {
  entry: FileEntry;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  const folder = entry.kind === "directory";

  useEffect(() => {
    onMeasure(420, 300);
  }, [onMeasure]);

  return (
    <div className="flex max-w-full flex-col items-center gap-5 px-6 text-center">
      <img
        src={folder ? folderIconUrl : fileIconUrl(entry)}
        alt=""
        aria-hidden="true"
        draggable={false}
        className="size-24"
      />
      <div className="flex min-w-0 flex-col gap-1">
        <span className="truncate text-[15px] font-medium">{entry.name}</span>
        <span className="text-[12px] text-muted-foreground">{kindLabel(entry)}</span>
      </div>
    </div>
  );
}

function PreviewBody({
  entry,
  kind,
  onMeasure,
}: {
  entry: FileEntry;
  kind: PreviewKind;
  onMeasure: MeasureContent;
}): React.JSX.Element {
  switch (kind) {
    case "image":
      return <ImagePreview entry={entry} onMeasure={onMeasure} />;

    case "video":
      return <VideoPreview entry={entry} onMeasure={onMeasure} />;

    case "audio":
      return <AudioPreview entry={entry} onMeasure={onMeasure} />;

    case "pdf":
      return <PdfPreview entry={entry} onMeasure={onMeasure} />;

    case "text":
      return <TextPreview entry={entry} onMeasure={onMeasure} />;

    case "icon":
    default:
      return <IconPreview entry={entry} onMeasure={onMeasure} />;
  }
}

interface QuickLookPanelProps {
  entry: FileEntry;
  onClose: () => void;
}

/** The whole preview window: a draggable header, the preview, and its metadata. */
export function QuickLookPanel({ entry, onClose }: QuickLookPanelProps): React.JSX.Element {
  const kind = previewKindOf(entry);
  const headerRef = useRef<HTMLElement>(null);
  const footerRef = useRef<HTMLElement>(null);

  const measure = useCallback<MeasureContent>((width, height, fit = false) => {
    if (width <= 0 || height <= 0) {
      return;
    }

    const chrome =
      (headerRef.current?.offsetHeight ?? 44) + (footerRef.current?.offsetHeight ?? 34);

    window.api.files.setQuickLookContentSize({ width, height, fit, chrome });
  }, []);

  return (
    <div className="flex h-full w-full flex-col overflow-hidden rounded-xl bg-transparent text-foreground ring-1 ring-black/[0.08] backdrop-blur-2xl dark:ring-white/10">
      <header
        ref={headerRef}
        className="flex h-11 shrink-0 items-center gap-2.5 border-b border-border/60 bg-transparent px-4 [app-region:drag]"
      >
        <img
          src={entry.kind === "directory" ? folderIconUrl : fileIconUrl(entry)}
          alt=""
          aria-hidden="true"
          className="size-4 shrink-0"
          draggable={false}
        />
        <span className="min-w-0 flex-1 truncate text-[13px] font-medium">{entry.name}</span>
        <button
          type="button"
          title="Close (Space)"
          onClick={onClose}
          className="flex size-6 shrink-0 cursor-default items-center justify-center rounded-md text-muted-foreground outline-none transition-colors duration-150 ease-out-quart [app-region:no-drag] hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/40"
        >
          <X className="size-4" strokeWidth={1.5} aria-hidden="true" />
        </button>
      </header>

      <div className="flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-transparent">
        <PreviewBody key={entry.path} entry={entry} kind={kind} onMeasure={measure} />
      </div>

      <footer
        ref={footerRef}
        className="flex shrink-0 items-center gap-x-4 overflow-hidden border-t border-border/60 bg-transparent px-4 py-2 text-[11px] text-muted-foreground"
      >
        <span className="shrink-0">{kindLabel(entry)}</span>
        {entry.sizeBytes !== null ? (
          <span className="shrink-0 tabular-nums">{formatSize(entry.sizeBytes)}</span>
        ) : null}
        <span className="shrink-0">{formatDate(entry.modifiedAtMs)}</span>
        <span dir="ltr" className="min-w-0 flex-1 truncate text-right font-mono" title={entry.path}>
          {entry.path}
        </span>
      </footer>
    </div>
  );
}

/**
 * Root of the Quick Look window. The main process sends the entry for whichever
 * row is active, so arrow keys in the file list keep the preview in step.
 * Space and Escape close it; Up and Down are forwarded back to the list.
 */
export function QuickLookWindow(): React.JSX.Element {
  const [entry, setEntry] = useState<FileEntry | null>(null);

  useEffect(() => {
    const unsubscribe = window.api.files.onQuickLookEntry((next) => setEntry(next));

    // The window may already be showing an entry before this effect subscribed.
    void window.api.files
      .currentQuickLook()
      .then((current) => {
        if (current !== null) {
          setEntry((shown) => shown ?? current);
        }

        return undefined;
      })
      .catch(() => undefined);

    return unsubscribe;
  }, []);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      if (event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }

      if (event.key === " " || event.key === "Escape") {
        // Capture phase plus stopPropagation means a focused button, media
        // control, text field or PDF viewer never sees the key first.
        event.preventDefault();
        event.stopPropagation();
        window.api.files.closeQuickLook();
        return;
      }

      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        event.stopPropagation();
        window.api.files.navigateQuickLook(event.key === "ArrowDown" ? "down" : "up");
      }
    }

    window.addEventListener("keydown", onKeyDown, true);

    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, []);

  if (entry === null) {
    return (
      <div className="flex h-full items-center justify-center rounded-xl bg-transparent text-[13px] text-muted-foreground backdrop-blur-2xl">
        Loading preview…
      </div>
    );
  }

  return <QuickLookPanel entry={entry} onClose={() => window.api.files.closeQuickLook()} />;
}
