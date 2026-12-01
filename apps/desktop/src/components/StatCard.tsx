import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "../lib/utils";
import { Card } from "./ui/card";

interface StatCardProps {
  label: string;
  value: ReactNode;
  hint?: ReactNode;
  icon: LucideIcon;
  tone?: "default" | "warning";
}

export function StatCard({ label, value, hint, icon: Icon, tone = "default" }: StatCardProps) {
  return (
    <Card className={cn("p-4", tone === "warning" && "border-warning/30 bg-warning/[0.04]")}>
      <div className="flex items-center justify-between">
        <span className="text-xs font-medium text-muted">{label}</span>
        <Icon
          aria-hidden="true"
          className={cn("size-4", tone === "warning" ? "text-warning" : "text-subtle")}
        />
      </div>
      <div className="mt-3 text-2xl font-semibold tracking-tight text-fg tabular">{value}</div>
      {hint && <div className="mt-1 text-xs text-muted">{hint}</div>}
    </Card>
  );
}
