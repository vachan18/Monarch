import { Bell, FlaskConical, Search, Settings } from "lucide-react";
import type { ReactNode } from "react";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Kbd } from "../components/ui/kbd";
import { Tooltip } from "../components/ui/tooltip";
import type { DataState } from "../data/DataProvider";
import { ConnectivityMenu } from "./ConnectivityMenu";
import { navItem, type Navigate, type Screen } from "./navigation";

interface TopBarProps {
  screen: Screen;
  state: DataState;
  preview: boolean;
  unread: number;
  onNavigate: Navigate;
  onOpenQuickNav: () => void;
  /** Preview-only controls (scenario switcher), injected by the composition root. */
  previewControls?: ReactNode;
}

export function TopBar({
  screen,
  state,
  preview,
  unread,
  onNavigate,
  onOpenQuickNav,
  previewControls,
}: TopBarProps) {
  const page = navItem(screen);
  const PageIcon = page.icon;
  return (
    <header className="glass sticky top-0 z-20 flex h-14 shrink-0 items-center gap-3 border-x-0 border-t-0 px-4 shadow-none lg:px-8">
      {/* The page's own <h1> carries the heading; this is a location cue. */}
      <div className="flex shrink-0 items-center gap-2 text-sm">
        <PageIcon aria-hidden="true" className="size-4 shrink-0 text-accent-strong" />
        <span className="font-medium whitespace-nowrap text-fg">{page.label}</span>
      </div>

      {preview && (
        <Badge
          tone="accent"
          title="Agent integrations are not connected yet. All activity shown is sample data."
        >
          <FlaskConical aria-hidden="true" />
          <span className="sr-only xl:not-sr-only">Preview data</span>
        </Badge>
      )}

      <div className="ml-auto flex items-center gap-1.5">
        <button
          type="button"
          onClick={onOpenQuickNav}
          aria-label="Go to page"
          aria-keyshortcuts="Control+K"
          className="mr-1 inline-flex h-8 items-center gap-2 rounded-lg border border-line bg-white/[0.03] px-2.5 text-xs text-subtle transition-colors hover:border-line-strong hover:text-muted xl:w-56"
        >
          <Search aria-hidden="true" className="size-3.5 shrink-0" />
          <span className="hidden flex-1 text-left xl:inline">Go to page…</span>
          <Kbd aria-hidden="true" className="hidden xl:inline-flex">
            Ctrl K
          </Kbd>
        </button>
        <ConnectivityMenu
          state={state}
          onManage={() => onNavigate("settings", { settingsSection: "integrations" })}
        />
        {previewControls}
        <Tooltip label="Notifications">
          <Button
            variant="ghost"
            size="icon"
            aria-label={unread ? `Notifications, ${unread} unread` : "Notifications"}
            aria-current={screen === "notifications" ? "page" : undefined}
            onClick={() => onNavigate("notifications")}
            className="relative"
          >
            <Bell aria-hidden="true" />
            {unread > 0 && (
              <span
                aria-hidden="true"
                className="absolute top-1.5 right-1.5 size-2 rounded-full bg-accent-strong ring-2 ring-canvas"
              />
            )}
          </Button>
        </Tooltip>
        <Tooltip label="Settings">
          <Button
            variant="ghost"
            size="icon"
            aria-label="Settings"
            aria-current={screen === "settings" ? "page" : undefined}
            onClick={() => onNavigate("settings")}
          >
            <Settings aria-hidden="true" />
          </Button>
        </Tooltip>
      </div>
    </header>
  );
}
