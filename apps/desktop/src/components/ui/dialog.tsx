import { X } from "lucide-react";
import { Dialog as DialogPrimitive } from "radix-ui";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "../../lib/utils";

export const Dialog = DialogPrimitive.Root;
export const DialogTrigger = DialogPrimitive.Trigger;
export const DialogClose = DialogPrimitive.Close;

interface DialogContentProps extends Omit<ComponentProps<typeof DialogPrimitive.Content>, "title"> {
  /** Accessible title. Set `hideTitle` to keep it for screen readers only. */
  title: ReactNode;
  description?: ReactNode;
  hideTitle?: boolean;
  /** Show the corner close button (Escape always closes). */
  showClose?: boolean;
}

/** Modal dialog on a dimmed backdrop: focus is trapped and restored on close. */
export function DialogContent({
  className,
  children,
  title,
  description,
  hideTitle = false,
  showClose = true,
  ...props
}: DialogContentProps) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-canvas/60 backdrop-blur-[2px] data-[state=closed]:animate-fade-out data-[state=open]:animate-fade-in" />
      <DialogPrimitive.Content
        className={cn(
          "glass-strong fixed top-[14vh] left-1/2 z-50 w-[min(560px,calc(100vw-2rem))] -translate-x-1/2 rounded-[var(--radius-panel)] p-5 text-fg focus:outline-none data-[state=closed]:animate-pop-out data-[state=open]:animate-pop-in",
          className,
        )}
        // Without a description, tell Radix there is none instead of warning in the console.
        {...(description ? {} : { "aria-describedby": undefined })}
        {...props}
      >
        <DialogPrimitive.Title
          className={cn("text-base font-semibold tracking-tight", hideTitle && "sr-only")}
        >
          {title}
        </DialogPrimitive.Title>
        {description && (
          <DialogPrimitive.Description
            className={cn("mt-1 text-sm text-muted", hideTitle && "sr-only")}
          >
            {description}
          </DialogPrimitive.Description>
        )}
        {children}
        {showClose && (
          <DialogPrimitive.Close
            aria-label="Close"
            className="absolute top-3.5 right-3.5 grid size-7 place-items-center rounded-md text-subtle transition-[color,background-color,transform] duration-150 hover:bg-white/[0.06] hover:text-fg active:scale-90"
          >
            <X aria-hidden="true" className="size-4" />
          </DialogPrimitive.Close>
        )}
      </DialogPrimitive.Content>
    </DialogPrimitive.Portal>
  );
}
