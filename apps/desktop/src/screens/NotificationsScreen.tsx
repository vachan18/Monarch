import {
  BellOff,
  CheckCheck,
  CheckCircle2,
  CircleX,
  Eye,
  Hand,
  Info,
  Sparkles,
  Trash2,
  X,
  type LucideIcon,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState, type Ref } from "react";
import type { ScreenProps } from "../app/AppShell";
import { PageHeader } from "../components/PageHeader";
import { SummaryPanel } from "../components/SummaryPanel";
import { EmptyState, ErrorState, PageSkeleton } from "../components/StateViews";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { Tooltip } from "../components/ui/tooltip";
import { useInsightsClient } from "../data/InsightsContext";
import { useNotificationCenter } from "../data/NotificationCenter";
import { AGENT_META } from "../domain/agents";
import { filterNotifications, type NotificationView } from "../domain/selectors";
import type { AppNotification, NotificationKind } from "../domain/types";
import { formatRelative } from "../lib/format";
import { PRIORITY_LABEL } from "../lib/notifications";
import { cn } from "../lib/utils";

const KIND: Record<NotificationKind, { icon: LucideIcon; className: string }> = {
  attention: { icon: Hand, className: "bg-warning/12 text-warning" },
  completed: { icon: CheckCircle2, className: "bg-success/12 text-success" },
  failed: { icon: CircleX, className: "bg-error/12 text-red-400" },
  info: { icon: Info, className: "bg-accent/12 text-accent-strong" },
};

const PRIORITY_TONE = {
  low: "neutral",
  normal: "neutral",
  high: "warning",
  critical: "error",
} as const;

export function NotificationsScreen({ nowMs, navigate, params }: ScreenProps) {
  const center = useNotificationCenter();
  const [view, setView] = useState<NotificationView>("all");
  const [expanded, setExpanded] = useState<string | undefined>(params.notificationId);
  const focusedRef = useRef<HTMLLIElement | null>(null);

  // A notification click opens this screen on that entry; bring it into view once loaded.
  const focusId = params.notificationId;
  const focusedLoaded = center.items.some((n) => n.id === focusId);
  useEffect(() => {
    if (focusId && focusedLoaded) focusedRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [focusId, focusedLoaded]);

  if (center.status === "loading") return <PageSkeleton />;
  if (center.status === "error" && !center.items.length) {
    return <ErrorState message={center.error ?? "Could not load notifications"} />;
  }

  const list = filterNotifications(center.items, view);
  const unread = center.unread;

  return (
    <>
      <PageHeader
        title="Notifications"
        description={unread ? `${unread} unread` : "You’re all caught up"}
        actions={
          <>
            <Segmented
              label="Show"
              value={view}
              onChange={setView}
              options={[
                { value: "all", label: "All" },
                { value: "unread", label: "Unread" },
                { value: "attention", label: "Needs input" },
              ]}
            />
            <Button size="sm" variant="outline" disabled={!unread} onClick={center.markAllRead}>
              <CheckCheck aria-hidden="true" /> Mark all read
            </Button>
            {center.clear && (
              <Button
                size="sm"
                variant="ghost"
                disabled={!center.items.length}
                onClick={center.clear}
              >
                <Trash2 aria-hidden="true" /> Clear
              </Button>
            )}
          </>
        }
      />

      {center.error && (
        <p
          role="alert"
          className="rounded-lg border border-error/25 bg-error/[0.06] px-3 py-2 text-sm text-error-ink"
        >
          {center.error}
        </p>
      )}

      <Card className="overflow-hidden">
        {list.length ? (
          <ul aria-label="Notifications" className="divide-y divide-line">
            <AnimatePresence initial={false}>
              {list.map((n) => (
                <NotificationItem
                  key={n.id}
                  notification={n}
                  nowMs={nowMs}
                  live={center.live}
                  focused={n.id === focusId}
                  expanded={expanded === n.id}
                  itemRef={n.id === focusId ? focusedRef : undefined}
                  onToggle={() => {
                    setExpanded((current) => (current === n.id ? undefined : n.id));
                    if (!n.read) center.markRead(n.id);
                  }}
                  onView={() => {
                    center.markRead(n.id);
                    navigate("sessions", { sessionId: n.sessionId });
                  }}
                  onMarkRead={() => center.markRead(n.id, !n.read)}
                  onDismiss={() => center.dismiss(n.id)}
                />
              ))}
            </AnimatePresence>
          </ul>
        ) : (
          <EmptyState
            icon={BellOff}
            title={
              view === "all"
                ? "No notifications"
                : view === "unread"
                  ? "No unread notifications"
                  : "Nothing needs your input"
            }
            description="Completions, failures and permission requests from your agents show up here."
          />
        )}
      </Card>
    </>
  );
}

interface NotificationItemProps {
  notification: AppNotification;
  nowMs: number;
  live: boolean;
  focused: boolean;
  expanded: boolean;
  itemRef?: Ref<HTMLLIElement>;
  onToggle: () => void;
  onView: () => void;
  onMarkRead: () => void;
  onDismiss: () => void;
}

function NotificationItem({
  notification: n,
  nowMs,
  live,
  focused,
  expanded,
  itemRef,
  onToggle,
  onView,
  onMarkRead,
  onDismiss,
}: NotificationItemProps) {
  const { icon: Icon, className } = KIND[n.kind];
  const detailsId = `notification-details-${n.id}`;
  return (
    <motion.li
      ref={itemRef}
      layout
      exit={{ opacity: 0, height: 0 }}
      transition={{ duration: 0.18 }}
      aria-current={focused ? "true" : undefined}
      className={cn(
        "group flex items-start gap-3 px-5 py-4",
        !n.read && "bg-accent/[0.03]",
        focused && "ring-1 ring-accent/50 ring-inset",
      )}
    >
      <span className={cn("grid size-8 shrink-0 place-items-center rounded-lg", className)}>
        <Icon aria-hidden="true" className="size-4" />
      </span>
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-2 text-sm font-medium text-fg">
          {!n.read && (
            <>
              <span aria-hidden="true" className="size-1.5 rounded-full bg-accent-strong" />
              <span className="sr-only">Unread:</span>
            </>
          )}
          {n.title}
          {n.priority && (n.priority === "high" || n.priority === "critical") && (
            <Badge tone={PRIORITY_TONE[n.priority]}>{PRIORITY_LABEL[n.priority]}</Badge>
          )}
        </p>
        <p className="mt-0.5 text-xs leading-5 text-muted">{n.body}</p>
        <NotificationContext notification={n} />
        <p className="mt-1 text-[11px] text-subtle">
          {n.agent && `${AGENT_META[n.agent].label} · `}
          {formatRelative(n.createdAtMs, nowMs)}
        </p>
        {expanded && live && <SessionDetails id={detailsId} notification={n} />}
      </div>
      <div className="flex shrink-0 items-center gap-1">
        {n.sessionId &&
          (live ? (
            <Button
              size="sm"
              variant="ghost"
              aria-expanded={expanded}
              aria-controls={expanded ? detailsId : undefined}
              onClick={onToggle}
            >
              {expanded ? "Hide session" : "Session"}
            </Button>
          ) : (
            <Button size="sm" variant="ghost" onClick={onView}>
              View
            </Button>
          ))}
        <Button size="sm" variant="ghost" onClick={onMarkRead}>
          {n.read ? "Mark unread" : "Mark read"}
        </Button>
        <Tooltip label="Dismiss">
          <Button
            size="icon-sm"
            variant="ghost"
            aria-label={`Dismiss: ${n.title}`}
            onClick={onDismiss}
          >
            <X aria-hidden="true" />
          </Button>
        </Tooltip>
      </div>
    </motion.li>
  );
}

/** Context added after the alert: observed steps (facts) and, if enabled, an AI reading. */
function NotificationContext({ notification: n }: { notification: AppNotification }) {
  if (!n.observedContext && !n.aiContext) return null;
  return (
    <div className="mt-1.5 flex flex-col gap-1 text-xs leading-5">
      {n.observedContext && (
        <p className="text-muted">
          <span className="mr-1.5 inline-flex items-center gap-1 text-subtle">
            <Eye aria-hidden="true" className="size-3" />
            Observed:
          </span>
          {n.observedContext}
        </p>
      )}
      {n.aiContext && (
        <p className="text-muted">
          <span className="mr-1.5 inline-flex items-center gap-1 text-accent-strong">
            <Sparkles aria-hidden="true" className="size-3" />
            AI interpretation:
          </span>
          {n.aiContext}
        </p>
      )}
    </div>
  );
}

/** The session a notification came from. Monarch only points to it: approvals happen there. */
function SessionDetails({ id, notification: n }: { id: string; notification: AppNotification }) {
  const insights = useInsightsClient();
  const agent = n.agent ? AGENT_META[n.agent].label : "the agent";
  return (
    <div id={id} className="mt-3 rounded-lg border border-line bg-canvas/50 p-3 text-xs">
      {n.kind === "attention" && (
        <p className="mb-2 font-medium text-warning">
          Switch to {agent} to approve, deny or answer. Monarch never responds on your behalf, and
          dismissing this notification does not answer the agent.
        </p>
      )}
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-muted">
        <dt className="text-subtle">Agent</dt>
        <dd>{agent}</dd>
        {n.workspace && (
          <>
            <dt className="text-subtle">Workspace</dt>
            <dd className="font-mono break-all">{n.workspace}</dd>
          </>
        )}
        <dt className="text-subtle">Session</dt>
        <dd className="font-mono break-all">{n.sessionId}</dd>
      </dl>
      {insights && n.agent && n.sessionId && (
        <div className="mt-3 border-t border-line pt-3">
          <SummaryPanel
            client={insights}
            scope={{ kind: "session", agent: n.agent, sessionId: n.sessionId }}
          />
        </div>
      )}
    </div>
  );
}
