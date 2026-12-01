import type { ReactNode } from "react";

interface WidgetViewProps {
  expanded: boolean;
  error: string | null;
  onToggleExpanded: () => void;
  onHide: () => void;
  onOpenDashboard: () => void;
}

/**
 * Floating widget. Areas marked `data-tauri-drag-region` move the window; buttons do not.
 * The window itself is transparent, so the rounded card defines the visible shape.
 */
export function WidgetView({
  expanded,
  error,
  onToggleExpanded,
  onHide,
  onOpenDashboard,
}: WidgetViewProps) {
  return (
    <div
      data-tauri-drag-region
      className="flex h-screen w-screen cursor-default flex-col overflow-hidden rounded-2xl border border-slate-700/80 bg-slate-900/90 text-slate-100 select-none"
    >
      <div data-tauri-drag-region className="flex h-16 shrink-0 items-center gap-3 px-4">
        <span
          aria-hidden="true"
          data-tauri-drag-region
          className="h-2.5 w-2.5 shrink-0 rounded-full bg-slate-500"
        />
        <div data-tauri-drag-region className="flex min-w-0 flex-1 flex-col">
          <span data-tauri-drag-region className="text-sm font-semibold">
            DevPulse AI
          </span>
          <span data-tauri-drag-region className="truncate text-xs text-slate-400">
            {error ?? "Idle · no agents connected"}
          </span>
        </div>
        <IconButton label={expanded ? "Collapse" : "Expand"} onClick={onToggleExpanded}>
          <path d={expanded ? "M6 15l6-6 6 6" : "M6 9l6 6 6-6"} />
        </IconButton>
        <IconButton label="Hide widget" onClick={onHide}>
          <path d="M6 6l12 12M18 6L6 18" />
        </IconButton>
      </div>

      {expanded && (
        <div className="flex flex-1 flex-col gap-3 border-t border-slate-800 px-4 py-3">
          <p data-tauri-drag-region className="flex-1 text-xs text-slate-400">
            Agent activity will appear here once Claude Code, VS Code or Antigravity is connected.
          </p>
          <button
            type="button"
            onClick={onOpenDashboard}
            className="rounded-lg bg-slate-800 px-3 py-2 text-xs font-medium hover:bg-slate-700 focus-visible:outline-2 focus-visible:outline-sky-400"
          >
            Open dashboard
          </button>
        </div>
      )}
    </div>
  );
}

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick}
      className="grid h-7 w-7 shrink-0 place-items-center rounded-md text-slate-400 hover:bg-slate-800 hover:text-slate-100 focus-visible:outline-2 focus-visible:outline-sky-400"
    >
      <svg
        aria-hidden="true"
        viewBox="0 0 24 24"
        className="h-4 w-4"
        fill="none"
        stroke="currentColor"
        strokeWidth={2}
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {children}
      </svg>
    </button>
  );
}
