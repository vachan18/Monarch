import { cva, type VariantProps } from "class-variance-authority";
import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";

export const badgeVariants = cva(
  "inline-flex items-center gap-1.5 rounded-md border px-2 py-0.5 text-[11px] font-medium leading-4 whitespace-nowrap [&_svg]:size-3",
  {
    variants: {
      tone: {
        neutral: "border-line bg-white/[0.04] text-muted",
        accent: "border-accent/30 bg-accent/12 text-accent-strong",
        cyan: "border-cyan/25 bg-cyan/10 text-cyan",
        success: "border-success/25 bg-success/10 text-success-ink",
        warning: "border-warning/25 bg-warning/10 text-warning-ink",
        error: "border-error/25 bg-error/10 text-error-ink",
      },
    },
    defaultVariants: { tone: "neutral" },
  },
);

export function Badge({
  className,
  tone,
  ...props
}: ComponentProps<"span"> & VariantProps<typeof badgeVariants>) {
  return <span className={cn(badgeVariants({ tone }), className)} {...props} />;
}
