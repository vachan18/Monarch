import type { ComponentProps } from "react";
import { cn } from "../../lib/utils";

/**
 * Blurred, translucent panel for chrome and floating content. Blur is costly in a WebView: use
 * this for a few large surfaces (shell bars, overlays), and `Card` for repeated content.
 */
export function GlassPanel({
  className,
  strong = false,
  ...props
}: ComponentProps<"div"> & { strong?: boolean }) {
  return (
    <div
      className={cn(strong ? "glass-strong" : "glass", "rounded-[var(--radius-panel)]", className)}
      {...props}
    />
  );
}
