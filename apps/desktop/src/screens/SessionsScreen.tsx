import { AGENT_KINDS } from "@monarch/event-schema";
import { History, MousePointerClick, Search, X } from "lucide-react";
import { useId, useRef, useState, type ReactNode } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { PageHeader } from "../components/PageHeader";
import { SessionDetail } from "../components/SessionDetail";
import { EmptyState } from "../components/StateViews";
import { StatusBadge } from "../components/StatusIndicator";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { Segmented } from "../components/ui/segmented";
import { Select } from "../components/ui/select";
import { AGENT_META, isActive } from "../domain/agents";
import {
  filterSessions,
  projectNamer,
  sortSessions,
  type SessionFilter,
  type SessionScope,
  type SessionSort,
} from "../domain/selectors";
import type { AgentKind, Session } from "../domain/types";
import { formatClock, formatDate, formatDuration, formatRelative } from "../lib/format";
import { cn } from "../lib/utils";

const SCOPES = [
  { value: "all", label: "All" },
  { value: "active", label: "Active" },
  { value: "attention", label: "Needs input" },
  { value: "ended", label: "Ended" },
] as const satisfies readonly { value: SessionScope; label: string }[];

const SORT_LABEL: Record<SessionSort, string> = {
  recent: "Last activity",
  started: "Start time",
  duration: "Duration",
};

export function SessionsScreen({ snapshot, nowMs, navigate, params }: ScreenProps) {
  const cleared: SessionFilter = { agent: "all", scope: "all", query: "" };
  const [filter, setFilter] = useState<SessionFilter>({
    ...cleared,
    agent: params.agent ?? "all",
    projectId: params.projectId,
  });
  const [sort, setSort] = useState<SessionSort>("recent");
  const [selectedId, setSelectedId] = useState<string | undefined>(params.sessionId);
  const ids = { search: useId(), agent: useId(), project: useId(), sort: useId() };
  const detailRef = useRef<HTMLDivElement>(null);
  const set = <K extends keyof SessionFilter>(key: K, value: SessionFilter[K]) =>
    setFilter((current) => ({ ...current, [key]: value }));

  const projectName = projectNamer(snapshot.projects);
  const results = sortSessions(filterSessions(snapshot.sessions, filter, projectName), sort, nowMs);
  const selected =
    results.find((s) => s.id === selectedId) ?? (selectedId ? undefined : results[0]);
  const activeCount = snapshot.sessions.filter((s) => isActive(s.status)).length;
  const filtered =
    filter.agent !== "all" || filter.scope !== "all" || filter.query !== "" || !!filter.projectId;

  const select = (id: string) => {
    setSelectedId(id);
    // Side by side from `xl`; below it the detail sits under the list, so bring it into view.
    if (!window.matchMedia?.("(min-width: 1280px)").matches) {
      requestAnimationFrame(() => detailRef.current?.scrollIntoView?.({ block: "start" }));
    }
  };

  // Only non-empty groups render, so an empty result falls through to the empty state.
  const groups = (
    filter.scope === "all"
      ? [
          { label: "Active", sessions: results.filter((s) => isActive(s.status)) },
          { label: "History", sessions: results.filter((s) => !isActive(s.status)) },
        ]
      : [{ label: SCOPES.find((s) => s.value === filter.scope)?.label ?? "", sessions: results }]
  ).filter((group) => group.sessions.length > 0);

  return (
    <>
      <PageHeader
        title="Sessions"
        description={`${activeCount} active · ${snapshot.sessions.length - activeCount} in history · ${results.length} shown`}
      />

      <Card className="flex flex-wrap items-end gap-3 p-3">
        <div className="relative min-w-52 flex-[2]">
          <label htmlFor={ids.search} className="sr-only">
            Search sessions
          </label>
          <Search
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-subtle"
          />
          <Input
            id={ids.search}
            type="search"
            placeholder="Search title, project, branch or tool…"
            value={filter.query}
            onChange={(e) => set("query", e.target.value)}
            className="pl-9"
          />
        </div>
        <Field id={ids.agent} label="Agent">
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
        </Field>
        <Field id={ids.project} label="Project">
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
        </Field>
        <Field id={ids.sort} label="Sort by">
          <Select
            id={ids.sort}
            value={sort}
            onChange={(e) => setSort(e.target.value as SessionSort)}
          >
            {Object.entries(SORT_LABEL).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </Select>
        </Field>
        <Segmented
          label="Session status"
          value={filter.scope}
          options={SCOPES}
          onChange={(scope) => set("scope", scope)}
        />
        {filtered && (
          <Button variant="ghost" onClick={() => setFilter(cleared)}>
            <X aria-hidden="true" /> Clear
          </Button>
        )}
      </Card>

      <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]">
        <Card className="overflow-hidden">
          {groups.length ? (
            groups.map((group) => (
              <section key={group.label} aria-label={`${group.label} sessions`}>
                <h2 className="text-eyebrow flex items-center justify-between border-b border-line bg-white/[0.015] px-4 py-2.5">
                  {group.label}
                  <span className="tabular">{group.sessions.length}</span>
                </h2>
                <ul className="divide-y divide-line">
                  {group.sessions.map((session) => (
                    <li key={session.id}>
                      <SessionRow
                        session={session}
                        projectName={projectName(session.projectId)}
                        nowMs={nowMs}
                        selected={selected?.id === session.id}
                        onSelect={select}
                      />
                    </li>
                  ))}
                </ul>
              </section>
            ))
          ) : filtered ? (
            <EmptyState
              icon={Search}
              title="No sessions match these filters"
              description="Try another agent, status, project or search term."
              action={
                <Button size="sm" onClick={() => setFilter(cleared)}>
                  Clear filters
                </Button>
              }
            />
          ) : (
            <EmptyState
              icon={History}
              title="No sessions yet"
              description="Sessions appear here as soon as an agent reports activity."
            />
          )}
        </Card>

        <div ref={detailRef} className="scroll-mt-20 xl:sticky xl:top-20">
          <Card>
            {selected ? (
              <SessionDetail
                session={selected}
                snapshot={snapshot}
                nowMs={nowMs}
                projectName={projectName(selected.projectId)}
                onOpenActivity={(sessionId) => navigate("timeline", { sessionId })}
              />
            ) : (
              <EmptyState
                icon={MousePointerClick}
                title="Select a session"
                description="Choose a session to see its details and event history."
              />
            )}
          </Card>
        </div>
      </div>
    </>
  );
}

function SessionRow({
  session,
  projectName,
  nowMs,
  selected,
  onSelect,
}: {
  session: Session;
  projectName: string;
  nowMs: number;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={selected}
      onClick={() => onSelect(session.id)}
      className={cn(
        "relative flex w-full items-center gap-3 px-4 py-3 text-left transition-colors",
        selected ? "bg-accent/[0.08]" : "hover:bg-white/[0.025]",
      )}
    >
      {selected && (
        <span
          aria-hidden="true"
          className="absolute inset-y-2 left-0 w-0.5 rounded-r bg-accent-strong"
        />
      )}
      <AgentIcon agent={session.agent} />
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm font-medium text-fg">{session.title}</span>
        <span className="block truncate text-xs text-muted">
          {AGENT_META[session.agent].short} · {projectName}
        </span>
      </span>
      <span className="hidden shrink-0 text-right text-xs text-muted tabular sm:block">
        <span className="block">
          {formatDate(session.startedAtMs)}, {formatClock(session.startedAtMs)}
        </span>
        <span className="block text-subtle">
          {formatDuration((session.endedAtMs ?? nowMs) - session.startedAtMs)} ·{" "}
          {formatRelative(session.lastActivityMs, nowMs)}
        </span>
      </span>
      <span className="w-28 shrink-0 text-right">
        <StatusBadge status={session.status} />
      </span>
    </button>
  );
}

function Field({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-36 flex-1 flex-col gap-1">
      <label htmlFor={id} className="text-2xs font-medium text-subtle">
        {label}
      </label>
      {children}
    </div>
  );
}
