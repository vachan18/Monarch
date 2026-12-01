import { AGENT_KINDS, EVENT_KINDS } from "@devpulse/event-schema";
import { Activity, Search, X } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import type { ScreenProps } from "../app/AppShell";
import { EVENT_LABEL, EventRow } from "../components/EventRow";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { Select } from "../components/ui/select";
import { AGENT_META } from "../domain/agents";
import { filterEvents, groupByDay, type EventFilter } from "../domain/selectors";
import type { AgentKind, EventKind } from "../domain/types";
import { formatDayHeading } from "../lib/format";

export function TimelineScreen({ snapshot, nowMs, params }: ScreenProps) {
  const initial: EventFilter = {
    agent: "all",
    kind: "all",
    query: "",
    projectId: params.projectId,
  };
  const [filter, setFilter] = useState<EventFilter>(initial);
  const ids = { search: useId(), agent: useId(), kind: useId(), project: useId() };
  const set = <K extends keyof EventFilter>(key: K, value: EventFilter[K]) =>
    setFilter((current) => ({ ...current, [key]: value }));

  const results = filterEvents(snapshot.events, filter);
  const groups = groupByDay(results);
  const projectName = (id: string) => snapshot.projects.find((p) => p.id === id)?.name;
  const filtered =
    filter.agent !== "all" || filter.kind !== "all" || filter.query !== "" || !!filter.projectId;

  return (
    <>
      <PageHeader
        title="Activity timeline"
        description={`${results.length} of ${snapshot.events.length} events`}
      />

      <Card className="flex flex-wrap items-end gap-3 p-3">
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
        <FilterSelect id={ids.kind} label="Event type">
          <Select
            id={ids.kind}
            value={filter.kind}
            onChange={(e) => set("kind", e.target.value as EventKind | "all")}
          >
            <option value="all">All events</option>
            {EVENT_KINDS.map((kind) => (
              <option key={kind} value={kind}>
                {EVENT_LABEL[kind]}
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
          <Button
            variant="ghost"
            size="md"
            onClick={() => setFilter({ agent: "all", kind: "all", query: "" })}
          >
            <X aria-hidden="true" /> Clear
          </Button>
        )}
      </Card>

      <Card className="px-5 py-2">
        {groups.length ? (
          groups.map((group) => (
            <section key={group.dayMs} aria-label={formatDayHeading(group.dayMs, nowMs)}>
              <h2 className="sticky top-0 z-[1] -mx-5 border-b border-line bg-surface/95 px-5 py-2.5 text-xs font-medium tracking-wide text-subtle uppercase backdrop-blur">
                {formatDayHeading(group.dayMs, nowMs)}
                <span className="ml-2 normal-case tracking-normal">
                  · {group.events.length} events
                </span>
              </h2>
              <ul className="py-2">
                {group.events.map((event) => (
                  <EventRow
                    key={event.id}
                    event={event}
                    nowMs={nowMs}
                    projectName={projectName(event.projectId)}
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
            description="Try a different agent, event type or search term."
            action={
              <Button size="sm" onClick={() => setFilter({ agent: "all", kind: "all", query: "" })}>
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

function FilterSelect({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-40 flex-1 flex-col gap-1">
      <label htmlFor={id} className="text-[11px] font-medium text-subtle">
        {label}
      </label>
      {children}
    </div>
  );
}
