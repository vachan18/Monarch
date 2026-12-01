import { AGENT_META } from "../domain/agents";
import type { AgentKind } from "../domain/types";
import { cn } from "../lib/utils";

/** Agent icon tile. Identity is never color-only: pair it with the agent's name nearby. */
export function AgentIcon({
  agent,
  size = "md",
  className,
}: {
  agent: AgentKind;
  size?: "sm" | "md" | "lg";
  className?: string;
}) {
  const meta = AGENT_META[agent];
  const Icon = meta.icon;
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid shrink-0 place-items-center rounded-lg",
        meta.bg,
        meta.text,
        size === "sm" && "size-6 rounded-md [&_svg]:size-3.5",
        size === "md" && "size-8 [&_svg]:size-4",
        size === "lg" && "size-10 rounded-xl [&_svg]:size-5",
        className,
      )}
    >
      <Icon />
    </span>
  );
}

export function AgentLabel({ agent, className }: { agent: AgentKind; className?: string }) {
  return (
    <span className={cn("inline-flex items-center gap-2 text-sm", className)}>
      <AgentIcon agent={agent} size="sm" />
      <span>{AGENT_META[agent].label}</span>
    </span>
  );
}
