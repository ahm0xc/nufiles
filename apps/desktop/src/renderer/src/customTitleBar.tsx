import { ChevronLeft, ChevronRight } from "lucide-react";

interface CustomTitleBarProps {
  canGoBack: boolean;
  canGoForward: boolean;
  folderName: string;
  folderPath: string;
  onBack: () => void;
  onForward: () => void;
}

const buttonClass =
  "flex size-6 items-center justify-center rounded-md text-muted-foreground transition-colors [app-region:no-drag] hover:bg-accent/60 hover:text-foreground disabled:pointer-events-none disabled:opacity-35";

export function CustomTitleBar({
  canGoBack,
  canGoForward,
  folderName,
  folderPath,
  onBack,
  onForward,
}: CustomTitleBarProps): React.JSX.Element {
  return (
    <div className="flex h-10 shrink-0 items-center gap-1 border-b border-border bg-muted/40 px-2 [app-region:drag]">
      <button
        type="button"
        aria-label="Back"
        title="Back"
        className={buttonClass}
        disabled={!canGoBack}
        onClick={onBack}
      >
        <ChevronLeft className="size-4" />
      </button>
      <button
        type="button"
        aria-label="Forward"
        title="Forward"
        className={buttonClass}
        disabled={!canGoForward}
        onClick={onForward}
      >
        <ChevronRight className="size-4" />
      </button>
      <span title={folderPath} className="min-w-0 truncate px-1.5 text-[12px] font-medium">
        {folderName}
      </span>
    </div>
  );
}
