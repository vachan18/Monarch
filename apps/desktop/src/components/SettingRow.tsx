import { useId, type ReactNode } from "react";

export function SettingList({ children }: { children: ReactNode }) {
  return <ul className="-my-3 divide-y divide-line">{children}</ul>;
}

/** A labelled setting; `children` receives the label's id for `aria-labelledby`. */
export function SettingRow({
  label,
  description,
  children,
}: {
  label: string;
  description?: string;
  children: (labelId: string) => ReactNode;
}) {
  const id = useId();
  return (
    <li className="flex items-center justify-between gap-6 py-3">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span id={id} className="text-sm font-medium">
          {label}
        </span>
        {description && <span className="text-xs text-muted">{description}</span>}
      </div>
      {children(id)}
    </li>
  );
}
