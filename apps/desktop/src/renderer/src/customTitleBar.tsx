import { ChevronLeft, ChevronRight } from "lucide-react";

interface CustomTitleBarProps {
  canGoBack: boolean;
  canGoForward: boolean;
  folderName: string;
  folderPath: string;
  /** The sidebar is gone, so its drag strip no longer holds the traffic lights. */
  trafficLightsOverTitleBar: boolean;
  onBack: () => void;
  onForward: () => void;
}

const buttonClass =
  "flex size-6 items-center justify-center rounded-md text-muted-foreground outline-none transition-colors duration-150 ease-out-quart [app-region:no-drag] hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/40 disabled:pointer-events-none disabled:opacity-35";

export function CustomTitleBar({
  canGoBack,
  canGoForward,
  folderName,
  folderPath,
  trafficLightsOverTitleBar,
  onBack,
  onForward,
}: CustomTitleBarProps): React.JSX.Element {
  return (
    // The traffic light group starts at x 16 and ends near 68px, so 96 leaves a gap before Back.
    <div
      className={`flex h-11 shrink-0 items-center gap-1 border-b border-border bg-background pr-2 [app-region:drag] ${
        trafficLightsOverTitleBar ? "pl-[96px]" : "pl-2"
      }`}
    >
      <button
        type="button"
        aria-label="Back"
        title="Back (⌘[)"
        className={buttonClass}
        disabled={!canGoBack}
        onClick={onBack}
      >
        <ChevronLeft className="size-4" strokeWidth={1.5} />
      </button>
      <button
        type="button"
        aria-label="Forward"
        title="Forward (⌘])"
        className={buttonClass}
        disabled={!canGoForward}
        onClick={onForward}
      >
        <ChevronRight className="size-4" strokeWidth={1.5} />
      </button>
      <span title={folderPath} className="ml-1.5 min-w-0 truncate px-1 text-[13px] font-medium">
        {folderName}
      </span>
    </div>
  );
}
