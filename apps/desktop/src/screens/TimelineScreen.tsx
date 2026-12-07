import { AGENT_KINDS } from "@monarch/event-schema";
import { Activity, History, Search, X } from "lucide-react";
import { ToggleGroup } from "radix-ui";
import { useId, useMemo, useState, type ReactNode } from "react";
import type { ScreenProps } from "../app/AppShell";
import { EventRow } from "../components/EventRow";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { Select } from "../components/ui/select";
import { AGENT_META } from "../domain/agents";
import {
  EVENT_CATEGORIES,
  EVENT_CATEGORY_LABEL,
  eventCategory,
  type EventCategory,
} from "../domain/events";
import { filterEvents, groupByDay, projectNamer, type EventFilter } from "../domain/selectors";
import type { AgentKind } from "../domain/types";
import { formatDayHeading } from "../lib/format";
import { cn } from "../lib/utils";

const CLEARED: EventFilter = { agent: "all", kind: "all", category: "all", query: "" };

export function TimelineScreen({ snapshot, nowMs, params, navigate }: ScreenProps) {
  const [filter, setFilter] = useState<EventFilter>({
    ...CLEARED,
    projectId: params.projectId,
    sessionId: params.sessionId,
  });
  const ids = { search: useId(), agent: useId(), project: useId() };
  const set = <K extends keyof EventFilter>(key: K, value: EventFilter[K]) =>
    setFilter((current) => ({ ...current, [key]: value }));

  const results = filterEvents(snapshot.events, filter);
  const groups = groupByDay(results);
  const projectName = projectNamer(snapshot.projects);
  const sessionTitles = useMemo(
    () => new Map(snapshot.sessions.map((s) => [s.id, s.title])),
    [snapshot.sessions],
  );
  // Category counts honour every other filter, so each chip says what selecting it shows.
  const categoryCounts = useMemo(() => {
    const counts = new Map<EventCategory, number>();
    for (const event of filterEvents(snapshot.events, { ...filter, category: "all" })) {
      const category = eventCategory(event);
      counts.set(category, (counts.get(category) ?? 0) + 1);
    }
    return counts;
  }, [snapshot.events, filter]);
  const filtered =
    filter.agent !== "all" ||
    filter.category !== "all" ||
    filter.query !== "" ||
    !!filter.projectId ||
    !!filter.sessionId;
  const openSession = (sessionId: string) => navigate("sessions", { sessionId });

  return (
    <>
      <PageHeader
        title="Activity"
        description={`${results.length} of ${snapshot.events.length} events`}
      />

      <Card className="flex flex-col gap-3 p-3">
        <div className="flex flex-wrap items-end gap-3">
          <div className="relative min-w-56 flex-[2]">
            <label htmlFor={ids.search} className="sr-only">
              Search events
            </label>
            <Search
              aria-hidden="true"
              className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-subtle"
            />
            <Input
              id={ids.search}
              type="search"
              placeholder="Search summaries and tools…"
              value={filter.query}
              onChange={(e) => set("query", e.target.value)}
              className="pl-9"
            />
          </div>
          <FilterSelect id={ids.agent} label="Agent">
            <Select
              id={ids.agent}
              value={filter.agent}
              onChange={(e) => set("agent", e.target.value as AgentKind | "all")}
            >
              <option value="all">All agents</option>
              {AGENT_KINDS.map((agent) => (
                <option key={agent} value={agent}>
                  {AGENT_META[agent].label}
                </option>
              ))}
            </Select>
          </FilterSelect>
          <FilterSelect id={ids.project} label="Project">
            <Select
              id={ids.project}
              value={filter.projectId ?? ""}
              onChange={(e) => set("projectId", e.target.value || undefined)}
            >
              <option value="">All projects</option>
              {snapshot.projects.map((project) => (
                <option key={project.id} value={project.id}>
                  {project.name}
                </option>
              ))}
            </Select>
          </FilterSelect>
          {filtered && (
            <Button variant="ghost" onClick={() => setFilter(CLEARED)}>
              <X aria-hidden="true" /> Clear
            </Button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <ToggleGroup.Root
            type="single"
            aria-label="Event category"
            value={filter.category ?? "all"}
            onValueChange={(next) => next && set("category", next as EventCategory | "all")}
            className="flex flex-wrap gap-1.5"
          >
            <Chip value="all" label="All" count={categoryCountsTotal(categoryCounts)} />
            {EVENT_CATEGORIES.map((category) => (
              <Chip
                key={category}
                value={category}
                label={EVENT_CATEGORY_LABEL[category]}
                count={categoryCounts.get(category) ?? 0}
              />
            ))}
          </ToggleGroup.Root>
          {filter.sessionId && (
            <span className="inline-flex items-center gap-1.5 rounded-full border border-accent/30 bg-accent/10 py-0.5 pr-1 pl-2.5 text-xs text-accent-strong">
              <History aria-hidden="true" className="size-3.5" />
              {sessionTitles.get(filter.sessionId) ?? "Session"}
              <button
                type="button"
                aria-label="Show all sessions"
                onClick={() => set("sessionId", undefined)}
                className="grid size-5 place-items-center rounded-full hover:bg-white/10"
              >
                <X aria-hidden="true" className="size-3" />
              </button>
            </span>
          )}
        </div>
      </Card>

      <Card className="px-5 py-2">
        {groups.length ? (
          groups.map((group) => (
            <section key={group.dayMs} aria-label={formatDayHeading(group.dayMs, nowMs)}>
              <h2 className="sticky top-14 z-[1] -mx-5 flex items-center justify-between border-b border-line bg-surface/95 px-5 py-2.5 backdrop-blur">
                <span className="text-eyebrow text-muted">
                  {formatDayHeading(group.dayMs, nowMs)}
                </span>
                <span className="text-2xs text-subtle tabular">
                  {group.events.length} {group.events.length === 1 ? "event" : "events"}
                </span>
              </h2>
              <ul className="py-2">
                {group.events.map((event) => (
                  <EventRow
                    key={event.id}
                    event={event}
                    nowMs={nowMs}
                    projectName={projectName(event.projectId)}
                    sessionLabel={sessionTitles.get(event.sessionId)}
                    onOpenSession={openSession}
                    leadingTime
                    rail
                  />
                ))}
              </ul>
            </section>
          ))
        ) : filtered ? (
          <EmptyState
            icon={Search}
            title="No events match these filters"
            description="Try a different agent, category, project or search term."
            action={
              <Button size="sm" onClick={() => setFilter(CLEARED)}>
                Clear filters
              </Button>
            }
          />
        ) : (
          <EmptyState
            icon={Activity}
            title="No activity yet"
            description="Prompts, tool calls and completions from your agents will appear here in order."
          />
        )}
      </Card>
    </>
  );
}

function categoryCountsTotal(counts: ReadonlyMap<EventCategory, number>): number {
  let total = 0;
  for (const count of counts.values()) total += count;
  return total;
}

function Chip({ value, label, count }: { value: string; label: string; count: number }) {
  return (
    <ToggleGroup.Item
      value={value}
      className={cn(
        "inline-flex h-7 items-center gap-1.5 rounded-full border border-line px-3 text-xs font-medium text-muted transition-colors hover:border-line-strong hover:text-fg",
        "data-[state=on]:border-accent/40 data-[state=on]:bg-accent/15 data-[state=on]:text-fg",
      )}
    >
      {label}
      <span className="text-2xs text-subtle tabular">{count}</span>
    </ToggleGroup.Item>
  );
}

function FilterSelect({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-40 flex-1 flex-col gap-1">
      <label htmlFor={id} className="text-2xs font-medium text-subtle">
        {label}
      </label>
      {children}
    </div>
  );
}
