import { FolderGit2, GitBranch, Hand, Search } from "lucide-react";
import { useId, useState } from "react";
import type { ScreenProps } from "../app/AppShell";
import { AgentIcon } from "../components/AgentBadge";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { Badge } from "../components/ui/badge";
import { Card } from "../components/ui/card";
import { Input } from "../components/ui/input";
import { AGENT_META } from "../domain/agents";
import { summarizeProjects } from "../domain/selectors";
import { formatRelative } from "../lib/format";

export function ProjectsScreen({ snapshot, nowMs, navigate }: ScreenProps) {
  const [query, setQuery] = useState("");
  const searchId = useId();
  const all = summarizeProjects(snapshot);
  const q = query.trim().toLowerCase();
  const projects = all.filter(
    ({ project }) =>
      !q || project.name.toLowerCase().includes(q) || project.path.toLowerCase().includes(q),
  );

  return (
    <>
      <PageHeader
        title="Projects"
        description="Workspaces your agents have worked in"
        actions={
          all.length > 0 && (
            <div className="relative w-64">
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
                placeholder="Search projects…"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                className="pl-9"
              />
            </div>
          )
        }
      />

      {projects.length ? (
        <ul className="grid gap-4 md:grid-cols-2 2xl:grid-cols-3">
          {projects.map(
            ({ project, agents, activeSessions, totalSessions, eventCount, needsAttention }) => (
              <li key={project.id}>
                <Card className="h-full transition-colors hover:border-line-strong">
                  <button
                    type="button"
                    onClick={() => navigate("timeline", { projectId: project.id })}
                    className="flex h-full w-full flex-col gap-4 rounded-[var(--radius-card)] p-5 text-left"
                    aria-label={`${project.name}: open activity timeline`}
                  >
                    <div className="flex w-full items-start gap-3">
                      <span className="grid size-10 shrink-0 place-items-center rounded-xl border border-line bg-white/[0.03] text-muted">
                        <FolderGit2 aria-hidden="true" className="size-5" />
                      </span>
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-semibold">{project.name}</p>
                        <p className="truncate font-mono text-[11px] text-subtle">{project.path}</p>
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

                    {(project.branch || project.language) && (
                      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
                        {project.branch && (
                          <span className="inline-flex items-center gap-1.5">
                            <GitBranch aria-hidden="true" className="size-3.5 text-subtle" />
                            <span className="font-mono text-[11px]">{project.branch}</span>
                          </span>
                        )}
                        {project.language && <span>{project.language}</span>}
                      </div>
                    )}

                    <dl className="grid w-full grid-cols-3 gap-3 border-t border-line pt-4">
                      <Metric label="Sessions" value={totalSessions} />
                      <Metric label="Events" value={eventCount} />
                      <Metric
                        label="Last active"
                        value={formatRelative(project.lastActivityMs, nowMs)}
                      />
                    </dl>

                    <div className="flex items-center gap-2">
                      <span className="sr-only">Agents used:</span>
                      {agents.map((agent) => (
                        <span
                          key={agent}
                          className="inline-flex items-center gap-1.5 text-xs text-muted"
                        >
                          <AgentIcon agent={agent} size="sm" />
                          {AGENT_META[agent].short}
                        </span>
                      ))}
                    </div>
                  </button>
                </Card>
              </li>
            ),
          )}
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

function Metric({ label, value }: { label: string; value: string | number }) {
  return (
    <div>
      <dt className="text-[11px] text-subtle">{label}</dt>
      <dd className="mt-0.5 text-sm font-medium text-fg tabular">{value}</dd>
    </div>
  );
}
