import { Bell, FlaskConical } from "lucide-react";
import type { ReactNode } from "react";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import type { DataState } from "../data/DataProvider";
import { cn } from "../lib/utils";

interface TopBarProps {
  state: DataState;
  preview: boolean;
  unread: number;
  onOpenNotifications: () => void;
  /** Preview-only controls (scenario switcher), injected by the composition root. */
  previewControls?: ReactNode;
}

export function TopBar({
  state,
  preview,
  unread,
  onOpenNotifications,
  previewControls,
}: TopBarProps) {
  const online = state.status === "ready" && state.link === "online";
  const label =
    state.status === "loading"
      ? "Connecting…"
      : state.status === "error"
        ? "Unavailable"
        : online
          ? "Event service online"
          : "Event service offline";
  return (
    <header className="glass sticky top-0 z-20 flex h-14 shrink-0 items-center gap-3 border-x-0 border-t-0 px-4 lg:px-8">
      <span className="inline-flex items-center gap-2 text-xs text-muted" role="status">
        <span
          aria-hidden="true"
          className={cn(
            "size-2 rounded-full",
            state.status === "loading"
              ? "animate-pulse-soft bg-subtle"
              : online
                ? "bg-success"
                : "bg-error",
          )}
        />
        {label}
      </span>

      {preview && (
        <Badge
          tone="accent"
          title="Agent integrations are not connected yet. All activity shown is sample data."
        >
          <FlaskConical aria-hidden="true" />
          Preview data
        </Badge>
      )}

      <div className="ml-auto flex items-center gap-2">
        {previewControls}
        <Button
          variant="ghost"
          size="icon"
          aria-label={unread ? `Notifications, ${unread} unread` : "Notifications"}
          onClick={onOpenNotifications}
          className="relative"
        >
          <Bell aria-hidden="true" />
          {unread > 0 && (
            <span
              aria-hidden="true"
              className="absolute top-1.5 right-1.5 size-2 rounded-full bg-accent ring-2 ring-canvas"
            />
          )}
        </Button>
      </div>
    </header>
  );
}
