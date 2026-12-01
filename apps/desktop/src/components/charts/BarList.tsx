import { cn } from "../../lib/utils";

interface BarListItem {
  key: string;
  label: string;
  value: number;
  /** Optional per-row bar color class (entity identity); defaults to the accent. */
  barClass?: string;
}

/** Ranked horizontal bars with direct value labels (single measure, one axis). */
export function BarList({
  items,
  formatValue = String,
  label,
  monoLabels = false,
}: {
  items: readonly BarListItem[];
  formatValue?: (value: number) => string;
  label: string;
  /** Render item labels in the monospace face (identifiers such as tool names). */
  monoLabels?: boolean;
}) {
  const max = Math.max(1, ...items.map((item) => item.value));
  return (
    <ul aria-label={label} className="flex flex-col gap-2.5">
      {items.map((item) => (
        <li
          key={item.key}
          className="group flex items-center gap-3"
          title={`${item.label}: ${formatValue(item.value)}`}
        >
          <span
            className={cn("w-24 shrink-0 truncate text-xs text-muted", monoLabels && "font-mono")}
          >
            {item.label}
          </span>
          <span className="relative h-2 flex-1 overflow-hidden rounded-full bg-white/[0.04]">
            <span
              className={cn(
                "absolute inset-y-0 left-0 rounded-full transition-[width] duration-500 group-hover:brightness-125",
                item.barClass ?? "bg-accent",
              )}
              style={{ width: `${(item.value / max) * 100}%` }}
            />
          </span>
          <span className="w-16 shrink-0 text-right text-xs whitespace-nowrap text-fg tabular">
            {formatValue(item.value)}
          </span>
        </li>
      ))}
    </ul>
  );
}
