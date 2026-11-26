/* oxlint-disable jsx-a11y/prefer-tag-over-role -- modal card is a plain overlay; Escape and focus are owned by the window listener */
import { useEffect, useRef } from "react";

const buttonClass =
  "h-8 rounded-md px-3 text-[13px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background";

interface PermissionDialogProps {
  folderName: string;
  onOpenSettings: () => void;
  onRetry: () => void;
  onDismiss: () => void;
}

export function PermissionDialog({
  folderName,
  onOpenSettings,
  onRetry,
  onDismiss,
}: PermissionDialogProps): React.JSX.Element {
  const primaryRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    primaryRef.current?.focus();
  }, []);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-8 dark:bg-black/60">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="permission-dialog-title"
        className="w-full max-w-[420px] rounded-xl border border-border bg-card p-5 shadow-2xl"
      >
        <h2 id="permission-dialog-title" className="text-[15px] font-medium text-card-foreground">
          Allow access to “{folderName}”?
        </h2>
        <p className="mt-2 text-[13px] leading-relaxed text-muted-foreground">
          macOS blocked NuFiles from opening this folder. In System Settings, open Privacy &amp;
          Security → Files and Folders and allow access, then try again.
        </p>
        <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground/80">
          If NuFiles isn’t listed, allow the app that launched it. In development that is your
          terminal or editor. You may need to restart NuFiles after granting access.
        </p>
        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onDismiss}
            className={`${buttonClass} text-muted-foreground hover:text-foreground`}
          >
            Not now
          </button>
          <button
            type="button"
            onClick={onRetry}
            className={`${buttonClass} border border-border text-foreground hover:bg-accent/60`}
          >
            Try Again
          </button>
          <button
            ref={primaryRef}
            type="button"
            onClick={onOpenSettings}
            className={`${buttonClass} bg-primary font-medium text-primary-foreground hover:bg-primary/90`}
          >
            Open System Settings
          </button>
        </div>
      </div>
    </div>
  );
}
