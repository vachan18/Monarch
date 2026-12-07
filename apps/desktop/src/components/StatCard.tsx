import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/utils";
import { Card } from "./ui/card";

type Tone = "default" | "accent" | "cyan" | "success" | "warning";

const TONE: Record<Tone, { tile: string; card?: string }> = {
  default: { tile: "border-line bg-white/[0.04] text-muted" },
  accent: { tile: "border-accent/30 bg-accent/12 text-accent-strong" },
  cyan: { tile: "border-cyan/25 bg-cyan/10 text-cyan" },
  success: { tile: "border-success/25 bg-success/10 text-success-ink" },
  warning: {
    tile: "border-warning/30 bg-warning/12 text-warning",
    card: "border-warning/30 bg-warning/[0.05]",
  },
};

interface StatCardProps {
  label: string;
  value: ReactNode;
  hint?: ReactNode;
  icon: LucideIcon;
  tone?: Tone;
  className?: string;
}

export function StatCard({
  label,
  value,
  hint,
  icon: Icon,
  tone = "default",
  className,
}: StatCardProps) {
  const style = TONE[tone];
  return (
    <Card
      className={cn("group p-4 transition-colors hover:border-line-strong", style.card, className)}
    >
      <div className="flex items-center justify-between gap-3">
        <span className="text-xs font-medium text-muted">{label}</span>
        <span
          aria-hidden="true"
          className={cn("grid size-7 place-items-center rounded-lg border", style.tile)}
        >
          <Icon className="size-3.5" />
        </span>
      </div>
      <div className="mt-2 text-display font-semibold text-fg tabular">{value}</div>
      {hint && <div className="mt-0.5 truncate text-xs text-muted">{hint}</div>}
    </Card>
  );
}
