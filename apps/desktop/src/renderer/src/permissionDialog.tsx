/* oxlint-disable jsx-a11y/prefer-tag-over-role -- modal card is a plain overlay; Escape and focus are owned by the window listener */
import { useEffect, useRef } from "react";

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
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-8">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="permission-dialog-title"
        className="w-full max-w-[420px] rounded-xl bg-neutral-900 p-5 shadow-2xl ring-1 ring-white/10"
      >
        <h2 id="permission-dialog-title" className="text-[15px] font-medium text-neutral-100">
          Allow access to “{folderName}”?
        </h2>
        <p className="mt-2 text-[13px] leading-relaxed text-neutral-400">
          macOS blocked NuFiles from opening this folder. In System Settings, open Privacy &amp;
          Security → Files and Folders and allow access, then try again.
        </p>
        <p className="mt-3 text-[11px] leading-relaxed text-neutral-500">
          If NuFiles isn’t listed, allow the app that launched it. In development that is your
          terminal or editor. You may need to restart NuFiles after granting access.
        </p>
        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onDismiss}
            className="h-8 px-3 text-[13px] text-neutral-400 hover:text-neutral-200"
          >
            Not now
          </button>
          <button
            type="button"
            onClick={onRetry}
            className="h-8 rounded-md border border-white/10 px-3 text-[13px] text-neutral-200 hover:bg-white/5"
          >
            Try Again
          </button>
          <button
            ref={primaryRef}
            type="button"
            onClick={onOpenSettings}
            className="h-8 rounded-md bg-[#0a84ff] px-3 text-[13px] font-medium text-white hover:bg-[#0a84ff]/90"
          >
            Open System Settings
          </button>
        </div>
      </div>
    </div>
  );
}
