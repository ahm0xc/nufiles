/* oxlint-disable jsx-a11y/prefer-tag-over-role -- modal card is a plain overlay; Escape and focus are owned by the window listener */
import { useEffect, useRef } from "react";

const buttonClass =
  "h-8 rounded-md px-3 text-[13px] outline-none transition-colors duration-150 ease-out-quart focus-visible:ring-2 focus-visible:ring-ring/40 focus-visible:ring-offset-2 focus-visible:ring-offset-card";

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
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-8 dark:bg-black/60">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="permission-dialog-title"
        className="w-full max-w-[440px] rounded-2xl border border-border bg-card p-6 shadow-[0_20px_60px_-20px_rgba(15,23,42,0.45)] dark:shadow-[0_20px_60px_-20px_rgba(0,0,0,0.8)]"
      >
        <h2 id="permission-dialog-title" className="text-[15px] font-medium text-card-foreground">
          Allow access to “{folderName}”?
        </h2>
        <p className="mt-2 text-[13px] leading-5 text-muted-foreground">
          macOS blocked NuFiles from opening this folder. Open System Settings → Privacy &amp;
          Security → Files and Folders, allow access, then try again.
        </p>
        <p className="mt-3 text-[12px] leading-5 text-muted-foreground">
          If NuFiles isn’t listed, allow the app that launched it, such as your terminal. You may
          need to restart NuFiles after granting access.
        </p>
        <div className="mt-6 flex items-center justify-end gap-2">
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
            className={`${buttonClass} border border-border bg-card text-foreground hover:bg-accent`}
          >
            Try again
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
