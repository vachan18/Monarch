import type { LucideIcon } from "lucide-react";
import { motion } from "motion/react";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";

export interface NavCount {
  value: number;
  tone: "warning" | "accent";
}

interface NavItemProps extends Omit<ComponentProps<"button">, "children"> {
  icon: LucideIcon;
  label: string;
  active?: boolean;
  /** When collapsed, the label is kept for screen readers and the count floats on the icon. */
  collapsed?: boolean;
  count?: NavCount;
}

/**
 * Sidebar navigation button. Below the `lg` breakpoint it always renders icon-only; above it,
 * `collapsed` decides.
 */
export function NavItem({
  icon: Icon,
  label,
  active = false,
  collapsed = false,
  count,
  className,
  ...props
}: NavItemProps) {
  const showCount = count !== undefined && count.value > 0;
  return (
    <button
      type="button"
      aria-current={active ? "page" : undefined}
      className={cn(
        "group relative flex h-9 w-full items-center justify-center gap-3 rounded-lg px-2.5 text-sm transition-[color,background-color] duration-150 ease-snappy",
        !collapsed && "lg:justify-start",
        active
          ? "bg-linear-to-r from-accent/18 to-accent/[0.04] text-fg shadow-[inset_0_0_0_1px_rgb(45_107_245/0.22)]"
          : "text-muted hover:bg-white/[0.04] hover:text-fg",
        className,
      )}
      {...props}
    >
      {active && (
        // Shared layout id: the rail slides from the previous item to the new one.
        <motion.span
          layoutId="sidebar-active-rail"
          transition={{ duration: 0.22, ease: [0.2, 0.8, 0.2, 1] }}
          aria-hidden="true"
          className="absolute top-2 bottom-2 -left-3 w-[3px] rounded-r-full bg-accent-strong shadow-[0_0_10px_rgb(121_166_255/0.7)]"
        />
      )}
      <Icon
        aria-hidden="true"
        className={cn(
          "size-[18px] shrink-0 transition-colors",
          active ? "text-accent-strong" : "text-subtle group-hover:text-muted",
        )}
      />
      <span
        className={cn(
          "sr-only",
          !collapsed && "lg:not-sr-only lg:flex-1 lg:truncate lg:text-left",
          active && "font-medium",
        )}
      >
        {label}
      </span>
      {showCount && (
        <span
          className={cn(
            "absolute top-0.5 right-0.5 grid h-4 min-w-4 place-items-center rounded-full px-1 text-2xs font-semibold tabular",
            !collapsed && "lg:static lg:h-5 lg:min-w-5",
            count.tone === "warning"
              ? "bg-warning/20 text-warning-ink"
              : "bg-accent/25 text-accent-strong",
          )}
        >
          <span className="sr-only">, </span>
          {count.value}
          <span className="sr-only">{count.tone === "warning" ? " need input" : " unread"}</span>
        </span>
      )}
    </button>
  );
}
