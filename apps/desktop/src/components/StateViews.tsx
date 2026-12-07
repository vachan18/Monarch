import { CircleAlert, Inbox, RefreshCw, WifiOff, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/utils";
import { Button } from "./ui/button";
import { Skeleton } from "./ui/skeleton";

export function EmptyState({
  icon: Icon = Inbox,
  title,
  description,
  action,
  className,
}: {
  icon?: LucideIcon;
  title: string;
  description?: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn("flex flex-col items-center justify-center px-6 py-12 text-center", className)}
    >
      <span className="grid size-11 place-items-center rounded-xl border border-line bg-white/[0.03] text-subtle">
        <Icon aria-hidden="true" className="size-5" />
      </span>
      <h3 className="mt-4 text-sm font-medium text-fg">{title}</h3>
      {description && <p className="mt-1 max-w-sm text-xs leading-5 text-muted">{description}</p>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function ErrorState({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <div role="alert" className="flex flex-col items-center justify-center px-6 py-16 text-center">
      <span className="grid size-11 place-items-center rounded-xl border border-error/25 bg-error/10 text-error-ink">
        <CircleAlert aria-hidden="true" className="size-5" />
      </span>
      <h3 className="mt-4 text-sm font-medium text-fg">Couldn’t load activity</h3>
      <p className="mt-1 max-w-sm text-xs leading-5 text-muted">{message}</p>
      {onRetry && (
        <Button size="sm" className="mt-4" onClick={onRetry}>
          <RefreshCw aria-hidden="true" />
          Try again
        </Button>
      )}
    </div>
  );
}

export function DisconnectedBanner({ onRetry }: { onRetry?: () => void }) {
  return (
    <div
      role="status"
      className="flex flex-wrap items-center gap-3 rounded-xl border border-error/25 bg-error/[0.06] px-4 py-3"
    >
      <WifiOff aria-hidden="true" className="size-4 shrink-0 text-error-ink" />
      <div className="min-w-0 flex-1">
        <p className="text-sm font-medium text-fg">Disconnected from the Monarch event service</p>
        <p className="text-xs text-muted">
          Showing the last known activity. New events will appear when the connection returns.
        </p>
      </div>
      {onRetry && (
        <Button size="sm" variant="outline" onClick={onRetry}>
          <RefreshCw aria-hidden="true" />
          Reconnect
        </Button>
      )}
    </div>
  );
}

/** Generic page skeleton: stat row + two panels. */
export function PageSkeleton() {
  return (
    <div role="status" aria-label="Loading" className="flex flex-col gap-6">
      <div className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        {Array.from({ length: 4 }, (_, i) => (
          <Skeleton key={i} className="h-[104px] rounded-[var(--radius-card)]" />
        ))}
      </div>
      <div className="grid gap-4 xl:grid-cols-[1.6fr_1fr]">
        <Skeleton className="h-80 rounded-[var(--radius-card)]" />
        <Skeleton className="h-80 rounded-[var(--radius-card)]" />
      </div>
      <span className="sr-only">Loading activity…</span>
    </div>
  );
}
