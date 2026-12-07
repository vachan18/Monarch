import { LoaderCircle } from "lucide-react";
import { cn } from "../../lib/utils";

/** Inline busy indicator. Pass `label` when nothing nearby says what is loading. */
export function Spinner({ className, label }: { className?: string; label?: string }) {
  return (
    <span role={label ? "status" : undefined} className="inline-flex items-center">
      <LoaderCircle
        aria-hidden="true"
        className={cn(
          "size-4 animate-spin text-accent-strong motion-reduce:animate-none",
          className,
        )}
      />
      {label && <span className="sr-only">{label}</span>}
    </span>
  );
}
