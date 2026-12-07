import { CornerDownLeft, Search } from "lucide-react";
import { useId, useMemo, useState, type KeyboardEvent } from "react";
import { Dialog, DialogContent } from "../components/ui/dialog";
import { Kbd } from "../components/ui/kbd";
import { cn } from "../lib/utils";
import { NAV_GROUP_LABEL, NAV_ITEMS, shortcutLabel, type Screen } from "./navigation";

interface QuickNavProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onNavigate: (screen: Screen) => void;
}

/** Ctrl+K page switcher: type to filter, arrows to move, Enter to open. */
export function QuickNav({ open, onOpenChange, onNavigate }: QuickNavProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent title="Go to page" hideTitle showClose={false} className="p-0">
        {/* Remounted on every open so the query and selection start fresh. */}
        {open && (
          <QuickNavBody
            onSelect={(screen) => {
              onOpenChange(false);
              onNavigate(screen);
            }}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}

function QuickNavBody({ onSelect }: { onSelect: (screen: Screen) => void }) {
  const listId = useId();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);

  const results = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return NAV_ITEMS;
    return NAV_ITEMS.filter(
      (item) =>
        item.label.toLowerCase().includes(needle) ||
        NAV_GROUP_LABEL[item.group].toLowerCase().includes(needle),
    );
  }, [query]);
  const current = Math.min(active, Math.max(results.length - 1, 0));
  const optionId = (index: number) => `${listId}-option-${index}`;

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (results.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setActive((current + step + results.length) % results.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const item = results[current];
      if (item) onSelect(item.id);
    }
  };

  return (
    <div>
      <div className="flex items-center gap-3 border-b border-line px-4">
        <Search aria-hidden="true" className="size-4 shrink-0 text-subtle" />
        <input
          autoFocus
          role="combobox"
          aria-label="Search pages"
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-activedescendant={results.length ? optionId(current) : undefined}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            setActive(0);
          }}
          onKeyDown={onKeyDown}
          placeholder="Jump to a page…"
          className="h-12 flex-1 bg-transparent text-sm text-fg placeholder:text-subtle focus:outline-none"
        />
        <Kbd>Esc</Kbd>
      </div>
      <ul id={listId} role="listbox" aria-label="Pages" className="max-h-80 overflow-y-auto p-1.5">
        {results.map((item, index) => {
          const Icon = item.icon;
          const selected = index === current;
          return (
            <li
              key={item.id}
              id={optionId(index)}
              role="option"
              aria-selected={selected}
              onMouseMove={() => setActive(index)}
              onClick={() => onSelect(item.id)}
              className={cn(
                "flex cursor-pointer items-center gap-3 rounded-lg px-3 py-2 text-sm",
                selected ? "bg-accent/15 text-fg" : "text-muted",
              )}
            >
              <Icon
                aria-hidden="true"
                className={cn("size-4 shrink-0", selected ? "text-accent-strong" : "text-subtle")}
              />
              <span className="flex-1 truncate">{item.label}</span>
              <span className="text-2xs text-subtle">{NAV_GROUP_LABEL[item.group]}</span>
              <Kbd aria-hidden="true">{shortcutLabel(item.id)}</Kbd>
            </li>
          );
        })}
      </ul>
      {results.length === 0 && (
        <p className="px-4 pt-2 pb-6 text-center text-sm text-muted">No matching pages</p>
      )}
      <div className="flex items-center gap-4 border-t border-line px-4 py-2 text-2xs text-subtle">
        <span className="inline-flex items-center gap-1.5">
          <Kbd>↑</Kbd>
          <Kbd>↓</Kbd> to move
        </span>
        <span className="inline-flex items-center gap-1.5">
          <Kbd>
            <CornerDownLeft aria-hidden="true" className="size-3" />
          </Kbd>
          to open
        </span>
      </div>
    </div>
  );
}
