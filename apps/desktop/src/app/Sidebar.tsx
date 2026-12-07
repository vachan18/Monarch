import { PanelLeftClose, PanelLeftOpen } from "lucide-react";
import { Fragment } from "react";
import monarchMark from "../assets/monarch-mark.png";
import { Tooltip } from "../components/ui/tooltip";
import { NavItem, type NavCount } from "../components/ui/nav-item";
import { cn } from "../lib/utils";
import {
  NAV_GROUP_LABEL,
  NAV_ITEMS,
  shortcutLabel,
  type NavGroup,
  type Screen,
} from "./navigation";

interface SidebarProps {
  current: Screen;
  onNavigate: (screen: Screen) => void;
  counts: Partial<Record<Screen, NavCount>>;
  /** User preference; below the `lg` breakpoint the sidebar is always icon-only. */
  collapsed: boolean;
  onToggleCollapsed: () => void;
}

const GROUPS: readonly NavGroup[] = ["monitor", "intelligence", "system"];

export function Sidebar({
  current,
  onNavigate,
  counts,
  collapsed,
  onToggleCollapsed,
}: SidebarProps) {
  const expanded = !collapsed;
  return (
    <aside
      className={cn(
        "relative z-30 flex w-16 shrink-0 flex-col border-r border-line bg-linear-to-b from-backdrop/70 to-canvas/40 transition-[width] duration-200 ease-snappy",
        expanded && "lg:w-60",
      )}
    >
      <div className="flex h-14 shrink-0 items-center gap-3 px-4">
        {/* Brand navy (#010A33) is fixed so the logo reads the same in every theme. */}
        <span className="grid size-8 shrink-0 place-items-center rounded-[10px] bg-[#010a33] shadow-[0_0_0_1px_rgb(255_255_255/0.1)_inset,0_4px_14px_-4px_rgb(45_107_245/0.6)]">
          <img src={monarchMark} alt="" aria-hidden="true" className="h-auto w-5" />
        </span>
        <span
          className={cn(
            "sr-only font-semibold tracking-[0.18em] text-fg",
            expanded && "lg:not-sr-only lg:text-[13px]",
          )}
        >
          MONARCH
        </span>
      </div>

      <nav aria-label="Main" className="flex-1 overflow-y-auto px-3 pt-2 pb-3">
        {GROUPS.map((group, index) => (
          <Fragment key={group}>
            {index > 0 && (
              <div
                aria-hidden="true"
                className={cn("mx-1 my-3 h-px bg-line", expanded && "lg:hidden")}
              />
            )}
            <p
              id={`nav-group-${group}`}
              className={cn(
                "text-eyebrow sr-only",
                expanded && "lg:not-sr-only lg:block lg:px-2.5 lg:pt-4 lg:pb-2",
                expanded && index === 0 && "lg:pt-1",
              )}
            >
              {NAV_GROUP_LABEL[group]}
            </p>
            <ul aria-labelledby={`nav-group-${group}`} className="flex flex-col gap-0.5">
              {NAV_ITEMS.filter((item) => item.group === group).map((item) => (
                <li key={item.id}>
                  <Tooltip label={`${item.label} · ${shortcutLabel(item.id)}`} side="right">
                    <NavItem
                      icon={item.icon}
                      label={item.label}
                      active={current === item.id}
                      collapsed={collapsed}
                      count={counts[item.id]}
                      onClick={() => onNavigate(item.id)}
                    />
                  </Tooltip>
                </li>
              ))}
            </ul>
          </Fragment>
        ))}
      </nav>

      <div className="shrink-0 border-t border-line p-3">
        {expanded && (
          <p className="hidden px-2.5 pb-3 text-2xs leading-4 font-medium tracking-[0.06em] text-subtle uppercase lg:block">
            Your AI coding agents.
            <br />
            <span className="text-muted">One command center.</span>
          </p>
        )}
        <Tooltip label={collapsed ? "Expand sidebar" : "Collapse sidebar"} side="right">
          <button
            type="button"
            onClick={onToggleCollapsed}
            aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            aria-pressed={collapsed}
            className={cn(
              "hidden h-8 w-full items-center gap-3 rounded-lg px-2.5 text-xs text-subtle transition-colors hover:bg-white/[0.04] hover:text-fg lg:flex",
              collapsed && "justify-center",
            )}
          >
            {collapsed ? (
              <PanelLeftOpen aria-hidden="true" className="size-4 shrink-0" />
            ) : (
              <>
                <PanelLeftClose aria-hidden="true" className="size-4 shrink-0" />
                <span>Collapse</span>
              </>
            )}
          </button>
        </Tooltip>
      </div>
    </aside>
  );
}
