import {
  ChevronDown,
  ChevronUp,
  CircleAlert,
  Hand,
  LayoutDashboard,
  WifiOff,
  X,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import type { ReactNode } from "react";
import { AgentIcon } from "../components/AgentBadge";
import { StatusDot } from "../components/StatusIndicator";
import { STATUS_LABEL } from "../domain/agents";
import { formatDuration, formatRelative } from "../lib/format";
import { cn } from "../lib/utils";
import type { WidgetMode, WidgetModel, WidgetSession } from "./model";

interface WidgetViewProps {
  expanded: boolean;
  model: WidgetModel;
  nowMs: number;
  /** Error from a widget action (expand, hide…), shown in place of the detail line. */
  error: string | null;
  onToggleExpanded: () => void;
  onHide: () => void;
  onOpenDashboard: () => void;
  className?: string;
}

/**
 * Floating widget card. Areas marked `data-tauri-drag-region` move the window; buttons do not.
 * The window is transparent, so the rounded card defines the visible shape. It fills its
 * container: the backend sizes the window (320×64 collapsed, 320×280 expanded).
 */
export function WidgetView({
  expanded,
  model,
  nowMs,
  error,
  onToggleExpanded,
  onHide,
  onOpenDashboard,
  className,
}: WidgetViewProps) {
  const attention = model.mode === "attention";
  // The expanded window is a fixed 320×280: the attention card leaves room for one row.
  const visibleRows = model.attention ? 1 : 3;
  const hiddenRows = Math.max(0, model.sessions.length - visibleRows);
  return (
    <div
      data-tauri-drag-region
      data-mode={model.mode}
      className={cn(
        "flex h-full w-full cursor-default flex-col overflow-hidden rounded-2xl border bg-surface/95 text-fg shadow-2xl shadow-black/50 select-none",
        attention ? "border-warning/45" : "border-line-strong",
        className,
      )}
    >
      {/* Faint top highlight gives the glass edge without a gradient-heavy look. */}
      <div aria-hidden="true" className="pointer-events-none h-px shrink-0 bg-white/[0.06]" />
      <div data-tauri-drag-region className="flex h-[63px] shrink-0 items-center gap-3 px-3.5">
        <ModeIcon mode={model.mode} />
        <div
          data-tauri-drag-region
          className="flex min-w-0 flex-1 flex-col"
          role="status"
          aria-live="polite"
        >
          <span
            data-tauri-drag-region
            className={cn("truncate text-sm font-semibold", attention && "text-amber-200")}
          >
            {model.headline}
          </span>
          <span
            data-tauri-drag-region
            className={cn("truncate text-xs", error ? "text-error-ink" : "text-muted")}
          >
            {error ?? model.detail}
          </span>
        </div>
        <IconButton label={expanded ? "Collapse" : "Expand"} onClick={onToggleExpanded}>
          {expanded ? <ChevronUp /> : <ChevronDown />}
        </IconButton>
        <IconButton label="Hide widget" onClick={onHide}>
          <X />
        </IconButton>
      </div>

      <AnimatePresence initial={false}>
        {expanded && (
          <motion.div
            key="panel"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            className="flex min-h-0 flex-1 flex-col gap-2 border-t border-line px-3 pt-3 pb-3"
          >
            {model.attention && (
              <div className="rounded-xl border border-warning/30 bg-warning/[0.08] p-2.5">
                <p className="line-clamp-2 font-mono text-[11px] leading-4 text-amber-100">
                  {model.attention.session.attention?.reason}
                </p>
                <p className="mt-1 text-[11px] text-muted">
                  Respond in the agent ·{" "}
                  {model.attention.session.attention &&
                    formatRelative(model.attention.session.attention.sinceMs, nowMs)}
                </p>
              </div>
            )}
            <ul
              data-tauri-drag-region
              className="flex min-h-0 flex-1 flex-col gap-1 overflow-hidden"
            >
              {model.sessions.length ? (
                <>
                  {model.sessions.slice(0, visibleRows).map((entry) => (
                    <SessionLine key={entry.session.id} entry={entry} nowMs={nowMs} />
                  ))}
                  {hiddenRows > 0 && (
                    <li data-tauri-drag-region className="px-1.5 text-[11px] text-subtle">
                      +{hiddenRows} more in the dashboard
                    </li>
                  )}
                </>
              ) : (
                <li
                  data-tauri-drag-region
                  className="grid flex-1 place-items-center text-xs text-subtle"
                >
                  {model.attention ? "No other active sessions" : "Agent sessions will appear here"}
                </li>
              )}
            </ul>
            <button
              type="button"
              onClick={onOpenDashboard}
              className={cn(
                "flex h-8 shrink-0 items-center justify-center gap-2 rounded-lg text-xs font-medium transition-colors [&_svg]:size-3.5",
                attention
                  ? "bg-warning/90 text-canvas hover:bg-warning"
                  : "bg-elevated text-fg hover:bg-elevated/70",
              )}
            >
              <LayoutDashboard aria-hidden="true" />
              {attention ? "Review in dashboard" : "Open dashboard"}
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function ModeIcon({ mode }: { mode: WidgetMode }) {
  if (mode === "attention") {
    return (
      <span
        aria-hidden="true"
        className="relative grid size-9 shrink-0 place-items-center rounded-xl bg-warning/15 text-warning"
      >
        <span className="absolute inset-0 animate-pulse-soft rounded-xl ring-1 ring-warning/50" />
        <Hand className="size-4" />
      </span>
    );
  }
  if (mode === "offline" || mode === "error") {
    const Icon = mode === "offline" ? WifiOff : CircleAlert;
    return (
      <span
        aria-hidden="true"
        className="grid size-9 shrink-0 place-items-center rounded-xl bg-error/12 text-error-ink"
      >
        <Icon className="size-4" />
      </span>
    );
  }
  return (
    <span
      aria-hidden="true"
      data-tauri-drag-region
      className="grid size-9 shrink-0 place-items-center rounded-xl bg-white/[0.04]"
    >
      <span
        className={cn(
          "size-2.5 rounded-full",
          mode === "active"
            ? "bg-success shadow-[0_0_10px] shadow-success/60"
            : mode === "loading"
              ? "animate-pulse-soft bg-subtle"
              : "bg-subtle",
        )}
      />
    </span>
  );
}

function SessionLine({ entry, nowMs }: { entry: WidgetSession; nowMs: number }) {
  const { session, projectName } = entry;
  return (
    <li
      data-tauri-drag-region
      className="flex items-center gap-2.5 rounded-lg px-1.5 py-1.5 hover:bg-white/[0.03]"
    >
      <AgentIcon agent={session.agent} size="sm" />
      <div data-tauri-drag-region className="min-w-0 flex-1">
        <p data-tauri-drag-region className="truncate text-xs font-medium">
          {session.title}
        </p>
        <p
          data-tauri-drag-region
          className="flex items-center gap-1.5 truncate text-[11px] text-muted"
        >
          <StatusDot status={session.status} />
          {STATUS_LABEL[session.status]} · {projectName}
        </p>
      </div>
      <span className="shrink-0 text-[11px] text-subtle tabular">
        {formatDuration(nowMs - session.startedAtMs)}
      </span>
    </li>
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
      className="grid size-7 shrink-0 place-items-center rounded-md text-muted transition-colors hover:bg-white/[0.06] hover:text-fg [&_svg]:size-4"
    >
      {children}
    </button>
  );
}
