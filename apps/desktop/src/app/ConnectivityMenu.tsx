import { ChevronDown, PlugZap, Radio } from "lucide-react";
import { AgentIcon } from "../components/AgentBadge";
import { ConnectionBadge } from "../components/StatusIndicator";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "../components/ui/dropdown-menu";
import type { DataState } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import type { AgentConnection } from "../domain/types";
import { cn } from "../lib/utils";

type Link = "connecting" | "online" | "offline" | "unavailable";

const LINK: Record<Link, { label: string; dot: string }> = {
  connecting: { label: "Connecting…", dot: "animate-pulse-soft bg-subtle" },
  online: { label: "Live", dot: "bg-success shadow-[0_0_8px_rgb(16_185_129/0.8)]" },
  offline: { label: "Offline", dot: "bg-error" },
  unavailable: { label: "Unavailable", dot: "bg-error" },
};

const SERVICE: Record<Link, string> = {
  connecting: "Connecting to the event service",
  online: "Event service online",
  offline: "Event service offline",
  unavailable: "Event service unavailable",
};

function linkOf(state: DataState): Link {
  if (state.status === "loading") return "connecting";
  if (state.status === "error") return "unavailable";
  return state.link === "online" ? "online" : "offline";
}

interface ConnectivityMenuProps {
  state: DataState;
  onManage: () => void;
}

/** Top-bar status: event-service link plus each agent integration, with details on open. */
export function ConnectivityMenu({ state, onManage }: ConnectivityMenuProps) {
  const link = linkOf(state);
  const agents: readonly AgentConnection[] = state.status === "ready" ? state.snapshot.agents : [];
  const connected = agents.filter((a) => a.status === "connected").length;
  const agentSummary = agents.length ? `${connected} of ${agents.length} agents connected` : "";
  return (
    <>
      {/* Announces link changes; the trigger's own name is static while focused. */}
      <span role="status" className="sr-only">
        {SERVICE[link]}
      </span>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label={[SERVICE[link], agentSummary].filter(Boolean).join(", ")}
            className="inline-flex h-8 items-center gap-2 rounded-full border border-line bg-white/[0.03] pr-2 pl-3 text-xs text-muted transition-colors hover:border-line-strong hover:text-fg data-[state=open]:border-line-strong data-[state=open]:text-fg"
          >
            <span aria-hidden="true" className={cn("size-2 rounded-full", LINK[link].dot)} />
            <span className="font-medium">{LINK[link].label}</span>
            {agents.length > 0 && (
              <>
                <span aria-hidden="true" className="h-3.5 w-px bg-line-strong" />
                <span aria-hidden="true" className="flex items-center -space-x-1">
                  {agents.map((a) => (
                    <span
                      key={a.agent}
                      className={cn(
                        "relative rounded-md ring-2 ring-canvas",
                        a.status !== "connected" && "opacity-45 grayscale",
                      )}
                    >
                      <AgentIcon agent={a.agent} size="sm" className="size-5 rounded-md" />
                    </span>
                  ))}
                </span>
                <span aria-hidden="true" className="hidden font-mono tabular md:inline">
                  {connected}/{agents.length}
                </span>
              </>
            )}
            <ChevronDown aria-hidden="true" className="size-3.5 text-subtle" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent className="w-72">
          <DropdownMenuLabel>Event service</DropdownMenuLabel>
          <div className="flex items-center gap-2.5 px-2.5 pb-2 text-sm">
            <Radio aria-hidden="true" className="size-4 text-subtle" />
            <span className="flex-1">{SERVICE[link]}</span>
            <span aria-hidden="true" className={cn("size-2 rounded-full", LINK[link].dot)} />
          </div>
          <DropdownMenuSeparator />
          <DropdownMenuLabel>Agents</DropdownMenuLabel>
          {agents.length ? (
            <ul className="flex flex-col gap-1 px-2.5 pb-2">
              {agents.map((a) => (
                <li key={a.agent} className="flex items-center gap-2.5 py-1 text-sm">
                  <AgentIcon agent={a.agent} size="sm" />
                  <span className="flex-1 truncate">{AGENT_META[a.agent].label}</span>
                  <ConnectionBadge status={a.status} />
                </li>
              ))}
            </ul>
          ) : (
            <p className="px-2.5 pb-2 text-xs text-muted">
              Agent status appears once activity loads.
            </p>
          )}
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={onManage}>
            <PlugZap aria-hidden="true" />
            Manage integrations
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  );
}
