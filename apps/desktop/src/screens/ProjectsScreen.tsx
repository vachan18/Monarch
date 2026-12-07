import { Activity, FolderGit2, GitBranch, Hand, History, Search } from "lucide-react";
import { useId, useState } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { EventRow } from "../components/EventRow";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { StatusDot } from "../components/StatusIndicator";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { Segmented } from "../components/ui/segmented";
import { AGENT_META, STATUS_LABEL } from "../domain/agents";
import { summarizeProjects, type ProjectSummary } from "../domain/selectors";
import { formatDate, formatRelative } from "../lib/format";

type ProjectSort = "recent" | "name" | "active";

const SORTS: Record<ProjectSort, (a: ProjectSummary, b: ProjectSummary) => number> = {
  recent: (a, b) => b.project.lastActivityMs - a.project.lastActivityMs,
  name: (a, b) => a.project.name.localeCompare(b.project.name),
  active: (a, b) => b.activeSessions - a.activeSessions || b.eventCount - a.eventCount,
};

export function ProjectsScreen({ snapshot, nowMs, navigate }: ScreenProps) {
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<ProjectSort>("recent");
  const searchId = useId();
  const all = summarizeProjects(snapshot);
  const q = query.trim().toLowerCase();
  const projects = all
    .filter(
      ({ project }) =>
        !q || project.name.toLowerCase().includes(q) || project.path.toLowerCase().includes(q),
    )
    .sort(SORTS[sort]);
  const busy = all.filter((p) => p.activeSessions > 0).length;

  return (
    <>
      <PageHeader
        title="Projects"
        description={`${all.length} ${all.length === 1 ? "workspace" : "workspaces"} · ${busy} with live sessions`}
        actions={
          all.length > 0 && (
            <>
              <Segmented
                label="Sort projects"
                value={sort}
                options={[
                  { value: "recent", label: "Recent" },
                  { value: "active", label: "Most active" },
                  { value: "name", label: "Name" },
                ]}
                onChange={setSort}
              />
              <div className="relative w-60">
                <label htmlFor={searchId} className="sr-only">
                  Search projects
                </label>
                <Search
                  aria-hidden="true"
                  className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-subtle"
                />
                <Input
                  id={searchId}
                  type="search"
                  placeholder="Search name or path…"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  className="pl-9"
                />
              </div>
            </>
          )
        }
      />

      {projects.length ? (
        <ul className="grid gap-4 lg:grid-cols-2 2xl:grid-cols-3">
          {projects.map((summary) => (
            <li key={summary.project.id}>
              <ProjectCard
                summary={summary}
                nowMs={nowMs}
                onOpenSessions={() => navigate("sessions", { projectId: summary.project.id })}
                onOpenActivity={() => navigate("timeline", { projectId: summary.project.id })}
              />
            </li>
          ))}
        </ul>
      ) : (
        <Card>
          {all.length ? (
            <EmptyState
              icon={Search}
              title="No matching projects"
              description={`Nothing matches “${query}”.`}
            />
          ) : (
            <EmptyState
              icon={FolderGit2}
              title="No projects yet"
              description="Projects are detected automatically from the workspace each agent session runs in."
            />
          )}
        </Card>
      )}
    </>
  );
}

function ProjectCard({
  summary,
  nowMs,
  onOpenSessions,
  onOpenActivity,
}: {
  summary: ProjectSummary;
  nowMs: number;
  onOpenSessions: () => void;
  onOpenActivity: () => void;
}) {
  const { project, agents, activeSessions, totalSessions, eventCount, needsAttention } = summary;
  return (
    <Card
      role="region"
      aria-label={project.name}
      className="flex h-full flex-col transition-[border-color,transform] duration-200 ease-snappy hover:-translate-y-px hover:border-line-strong"
    >
      <div className="flex items-start gap-3 p-5 pb-4">
        <span className="grid size-10 shrink-0 place-items-center rounded-xl border border-accent/25 bg-accent/10 text-accent-strong">
          <FolderGit2 aria-hidden="true" className="size-5" />
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-sm font-semibold">{project.name}</h2>
          <p className="truncate font-mono text-2xs text-subtle" title={project.path}>
            {project.path}
          </p>
        </div>
        {needsAttention ? (
          <Badge tone="warning">
            <Hand aria-hidden="true" /> Needs input
          </Badge>
        ) : activeSessions > 0 ? (
          <Badge tone="success">{activeSessions} active</Badge>
        ) : (
          <Badge>Quiet</Badge>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-5 text-xs text-muted">
        <span className="sr-only">Agents used:</span>
        {agents.length ? (
          agents.map((agent) => (
            <span key={agent} className="inline-flex items-center gap-1.5">
              <AgentIcon agent={agent} size="sm" />
              {AGENT_META[agent].short}
            </span>
          ))
        ) : (
          <span className="text-subtle">No sessions recorded</span>
        )}
        {project.branch && (
          <span className="inline-flex items-center gap-1.5">
            <GitBranch aria-hidden="true" className="size-3.5 text-subtle" />
            <span className="font-mono text-2xs">{project.branch}</span>
          </span>
        )}
      </div>

      <dl className="mx-5 mt-4 grid grid-cols-4 gap-px overflow-hidden rounded-lg border border-line bg-line">
        <Metric label="Active" value={activeSessions} />
        <Metric label="Sessions" value={totalSessions} />
        <Metric label="Recent events" value={eventCount} />
        <Metric label="Last active" value={formatRelative(project.lastActivityMs, nowMs)} />
      </dl>

      <div className="mt-4 flex-1 border-t border-line px-5 pt-3">
        <h3 className="text-eyebrow">Recent activity</h3>
        {summary.recentEvents.length ? (
          <ul className="mt-1">
            {summary.recentEvents.map((event) => (
              <EventRow key={event.id} event={event} nowMs={nowMs} compact />
            ))}
          </ul>
        ) : (
          <p className="py-3 text-xs text-muted">No recent events for this project.</p>
        )}
      </div>

      {summary.recentSessions.length > 0 && (
        <div className="border-t border-line px-5 py-3">
          <h3 className="text-eyebrow">
            History
            {summary.firstSeenMs !== undefined && (
              <span className="ml-1.5 font-normal tracking-normal normal-case">
                · since {formatDate(summary.firstSeenMs)}
              </span>
            )}
          </h3>
          <ul className="mt-2 flex flex-col gap-1.5">
            {summary.recentSessions.map((session) => (
              <li key={session.id} className="flex items-center gap-2 text-xs">
                <StatusDot status={session.status} />
                <span className="sr-only">{STATUS_LABEL[session.status]}:</span>
                <span className="min-w-0 flex-1 truncate text-fg">{session.title}</span>
                <span className="shrink-0 text-subtle">
                  {formatRelative(session.lastActivityMs, nowMs)}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="flex items-center justify-end gap-1 border-t border-line px-3 py-2">
        <Button variant="ghost" size="sm" onClick={onOpenSessions}>
          <History aria-hidden="true" /> Sessions
        </Button>
        <Button variant="ghost" size="sm" onClick={onOpenActivity}>
          <Activity aria-hidden="true" /> Activity
        </Button>
      </div>
    </Card>
  );
}

function Metric({ label, value }: { label: string; value: string | number }) {
  return (
    <div className="bg-surface/90 px-3 py-2.5">
      <dt className="truncate text-2xs text-subtle">{label}</dt>
      <dd className="mt-0.5 truncate text-sm font-semibold text-fg tabular">{value}</dd>
    </div>
  );
}
