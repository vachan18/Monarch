import monarchMark from "../assets/monarch-mark.png";
import { AgentIcon } from "../components/AgentBadge";
import { Tooltip } from "../components/ui/tooltip";
import { AGENT_META } from "../domain/agents";
import type { AgentConnection } from "../domain/types";
import { cn } from "../lib/utils";
import { NAV_ITEMS, type Screen } from "./navigation";

interface SidebarProps {
  current: Screen;
  onNavigate: (screen: Screen) => void;
  counts: Partial<Record<Screen, { value: number; tone: "warning" | "accent" }>>;
  agents: readonly AgentConnection[] | null;
}

export function Sidebar({ current, onNavigate, counts, agents }: SidebarProps) {
  return (
    <aside className="flex w-16 shrink-0 flex-col border-r border-line bg-surface/40 lg:w-60">
      <div className="flex h-14 items-center gap-2.5 px-4">
        {/* Brand navy (#010A33) is fixed so the logo reads the same in every theme. */}
        <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-[#010a33] ring-1 ring-white/10 ring-inset">
          <img src={monarchMark} alt="" aria-hidden="true" className="h-auto w-5" />
        </span>
        <span className="hidden text-sm font-semibold tracking-tight lg:block">Monarch</span>
      </div>

      <nav aria-label="Main" className="flex-1 px-2 py-3 lg:px-3">
        <ul className="flex flex-col gap-0.5">
          {NAV_ITEMS.map((item, index) => {
            const active = current === item.id;
            const count = counts[item.id];
            const Icon = item.icon;
            return (
              <li key={item.id}>
                <Tooltip label={`${item.label} · Ctrl+${index + 1}`} side="right">
                  <button
                    type="button"
                    aria-current={active ? "page" : undefined}
                    onClick={() => onNavigate(item.id)}
                    className={cn(
                      "relative flex h-9 w-full items-center justify-center gap-3 rounded-lg px-2.5 text-sm transition-colors lg:justify-start",
                      active
                        ? "bg-white/[0.06] text-fg"
                        : "text-muted hover:bg-white/[0.03] hover:text-fg",
                    )}
                  >
                    {active && (
                      <span
                        aria-hidden="true"
                        className="absolute top-2 bottom-2 left-0 w-0.5 rounded-full bg-accent"
                      />
                    )}
                    <Icon
                      aria-hidden="true"
                      className={cn("size-4 shrink-0", active && "text-accent-strong")}
                    />
                    <span className="hidden flex-1 truncate text-left lg:block">{item.label}</span>
                    {count && count.value > 0 && (
                      <span
                        className={cn(
                          "absolute top-1 right-1 grid h-4 min-w-4 place-items-center rounded-full px-1 text-[10px] font-semibold tabular lg:static",
                          count.tone === "warning"
                            ? "bg-warning/20 text-amber-300"
                            : "bg-accent/20 text-accent-strong",
                        )}
                      >
                        <span className="sr-only">, </span>
                        {count.value}
                        <span className="sr-only">
                          {count.tone === "warning" ? " need input" : " unread"}
                        </span>
                      </span>
                    )}
                  </button>
                </Tooltip>
              </li>
            );
          })}
        </ul>
      </nav>

      {agents && (
        <div className="hidden border-t border-line p-4 lg:block">
          <p className="mb-2.5 text-[11px] font-medium tracking-wide text-subtle uppercase">
            Integrations
          </p>
          <ul className="flex flex-col gap-2">
            {agents.map((connection) => (
              <li key={connection.agent} className="flex items-center gap-2 text-xs text-muted">
                <AgentIcon agent={connection.agent} size="sm" />
                <span className="flex-1 truncate">{AGENT_META[connection.agent].label}</span>
                <span
                  className={cn(
                    "size-1.5 rounded-full",
                    connection.status === "connected"
                      ? "bg-success"
                      : connection.status === "disconnected"
                        ? "bg-error"
                        : "bg-subtle",
                  )}
                />
                <span className="sr-only">{connection.status.replace("_", " ")}</span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </aside>
  );
}
