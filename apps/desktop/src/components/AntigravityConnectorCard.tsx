import { useId, useState, type FormEvent } from "react";
import {
  useAntigravityConnector,
  type AntigravityConnectorState,
} from "../hooks/useAntigravityConnector";
import { useNow } from "../hooks/useNow";
import type { HooksFileStatus } from "../lib/connectors";
import { formatRelative } from "../lib/format";
import { AgentIcon } from "./AgentBadge";
import { HEALTH_BADGE } from "./connectorHealth";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "./ui/card";
import { Input } from "./ui/input";
import { Switch } from "./ui/switch";

/** Google Antigravity integration: global hooks, workspace hooks and health. */
export function AntigravityConnectorCard() {
  const { state, setEnabled, addWorkspace, removeWorkspace } = useAntigravityConnector();
  return (
    <AntigravityConnectorView
      state={state}
      onSetEnabled={setEnabled}
      onAddWorkspace={addWorkspace}
      onRemoveWorkspace={removeWorkspace}
    />
  );
}

/** Short label for one hooks.json file. */
export function hooksFileLabel(file: HooksFileStatus): string {
  if (file.error) return "Unreadable";
  switch (file.installState) {
    case "installed":
      return file.disabledInAntigravity ? "Turned off in Antigravity" : "Installed";
    case "needs_repair":
      return "Needs repair";
    default:
      return "Not installed";
  }
}

export function AntigravityConnectorView({
  state,
  onSetEnabled,
  onAddWorkspace,
  onRemoveWorkspace,
}: {
  state: AntigravityConnectorState;
  onSetEnabled: (enabled: boolean) => void;
  onAddWorkspace: (workspace: string) => void;
  onRemoveWorkspace: (workspace: string) => void;
}) {
  const labelId = useId();
  const inputId = useId();
  const now = useNow();
  const [workspace, setWorkspace] = useState("");
  const connector = state.status === "ready" ? state.connector : null;
  const busy = state.status === "ready" && state.busy;
  const badge = connector ? HEALTH_BADGE[connector.health] : null;

  const submitWorkspace = (event: FormEvent) => {
    event.preventDefault();
    const trimmed = workspace.trim();
    if (trimmed) onAddWorkspace(trimmed);
  };

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center gap-3">
          <AgentIcon agent="antigravity" />
          <div>
            <CardTitle id={labelId}>Google Antigravity</CardTitle>
            <CardDescription>Hooks in Antigravity&apos;s hooks.json files</CardDescription>
          </div>
        </div>
        {badge && <Badge tone={badge.tone}>{badge.label}</Badge>}
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        {state.status === "loading" && <p className="text-sm text-muted">Checking integration…</p>}
        {state.status === "unavailable" && (
          <p className="text-sm text-muted">Available in the Monarch desktop app.</p>
        )}
        {state.status === "error" && (
          <p role="alert" className="text-sm text-error-ink">
            Could not check the integration: {state.message}
          </p>
        )}
        {connector && (
          <>
            <div className="flex items-center justify-between gap-6">
              <div className="flex min-w-0 flex-col gap-0.5">
                <p className="text-sm">{connector.detail}</p>
                <p className="text-xs text-muted">Global hooks apply to every workspace.</p>
              </div>
              <Switch
                aria-labelledby={labelId}
                checked={connector.enabled}
                disabled={busy || (connector.global.error !== null && !connector.enabled)}
                onCheckedChange={onSetEnabled}
              />
            </div>
            {connector.global.installState === "needs_repair" && (
              <div>
                <Button size="sm" disabled={busy} onClick={() => onSetEnabled(true)}>
                  Repair global hooks
                </Button>
              </div>
            )}
            {state.status === "ready" && state.actionError && (
              <p
                role="alert"
                className="rounded-lg border border-error/25 bg-error/[0.06] px-3 py-2 text-sm text-error-ink"
              >
                {state.actionError}
              </p>
            )}
            {connector.warnings.map((warning) => (
              <p
                key={warning}
                className="rounded-lg border border-warning/25 bg-warning/[0.06] px-3 py-2 text-xs"
              >
                {warning}
              </p>
            ))}
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs">
              <dt className="text-muted">Last event</dt>
              <dd>
                {connector.lastEventAtMs
                  ? formatRelative(connector.lastEventAtMs, now)
                  : "None yet"}
              </dd>
              <dt className="text-muted">Buffered</dt>
              <dd>{connector.bufferedEvents}</dd>
              <dt className="text-muted">Global hooks</dt>
              <dd className="truncate font-mono" title={connector.global.path}>
                {connector.global.path}
              </dd>
            </dl>

            <section aria-label="Workspace hooks" className="flex flex-col gap-2">
              <h3 className="text-sm font-medium">Workspace hooks</h3>
              {connector.workspaces.length > 0 && (
                <ul className="divide-y divide-line rounded-lg border border-line">
                  {connector.workspaces.map(({ workspace: path, hooks }) => (
                    <li key={path} className="flex items-center gap-3 px-3 py-2">
                      <div className="min-w-0 flex-1">
                        <p className="truncate font-mono text-xs" title={path}>
                          {path}
                        </p>
                        <p className="text-xs text-muted" title={hooks.error ?? undefined}>
                          {hooksFileLabel(hooks)}
                        </p>
                      </div>
                      {(hooks.installState === "needs_repair" ||
                        hooks.installState === "not_installed") && (
                        <Button
                          size="sm"
                          disabled={busy}
                          aria-label={`Repair hooks in ${path}`}
                          onClick={() => onAddWorkspace(path)}
                        >
                          Repair
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busy}
                        aria-label={`Remove hooks from ${path}`}
                        onClick={() => onRemoveWorkspace(path)}
                      >
                        Remove
                      </Button>
                    </li>
                  ))}
                </ul>
              )}
              <form className="flex items-center gap-2" onSubmit={submitWorkspace}>
                <label htmlFor={inputId} className="sr-only">
                  Workspace folder
                </label>
                <Input
                  id={inputId}
                  value={workspace}
                  placeholder="C:\path\to\project"
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(event) => setWorkspace(event.target.value)}
                />
                <Button type="submit" size="sm" disabled={busy || workspace.trim() === ""}>
                  Add
                </Button>
              </form>
              <p className="text-xs text-muted">
                Adds hooks to the folder&apos;s .agents/hooks.json. Antigravity loads them only in
                folders you trust.
              </p>
            </section>

            <p className="text-xs text-muted">
              Monarch adds its own &ldquo;monarch&rdquo; hook entry and never changes or removes
              yours. It only observes: it answers every hook neutrally and cannot approve, deny or
              block anything. Prompts, commands, file contents and tool output are never stored.
            </p>
          </>
        )}
      </CardContent>
    </Card>
  );
}
