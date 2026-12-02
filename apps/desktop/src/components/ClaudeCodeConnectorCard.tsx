import { useId } from "react";
import type { ConnectorState } from "../hooks/useClaudeCodeConnector";
import { useClaudeCodeConnector } from "../hooks/useClaudeCodeConnector";
import { useNow } from "../hooks/useNow";
import type { ConnectorHealth } from "../lib/connectors";
import { formatRelative } from "../lib/format";
import { AgentIcon } from "./AgentBadge";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "./ui/card";
import { Switch } from "./ui/switch";

const HEALTH_BADGE: Record<
  ConnectorHealth,
  { label: string; tone: "neutral" | "accent" | "success" | "warning" | "error" }
> = {
  off: { label: "Off", tone: "neutral" },
  waiting: { label: "Waiting", tone: "accent" },
  healthy: { label: "Connected", tone: "success" },
  degraded: { label: "Degraded", tone: "warning" },
  error: { label: "Needs attention", tone: "error" },
};

/** Claude Code integration: on/off, repair and health. */
export function ClaudeCodeConnectorCard() {
  const { state, setEnabled } = useClaudeCodeConnector();
  return <ClaudeCodeConnectorView state={state} onSetEnabled={setEnabled} />;
}

export function ClaudeCodeConnectorView({
  state,
  onSetEnabled,
}: {
  state: ConnectorState;
  onSetEnabled: (enabled: boolean) => void;
}) {
  const labelId = useId();
  const now = useNow();
  const connector = state.status === "ready" ? state.connector : null;
  const badge = connector ? HEALTH_BADGE[connector.health] : null;

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center gap-3">
          <AgentIcon agent="claude_code" />
          <div>
            <CardTitle id={labelId}>Claude Code</CardTitle>
            <CardDescription>Lifecycle hooks in your Claude Code user settings</CardDescription>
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
          <p role="alert" className="text-sm text-red-300">
            Could not check the integration: {state.message}
          </p>
        )}
        {state.status === "ready" && connector && (
          <>
            <div className="flex items-center justify-between gap-6">
              <p className="text-sm">{connector.detail}</p>
              <Switch
                aria-labelledby={labelId}
                checked={connector.enabled}
                disabled={state.busy || (connector.health === "error" && !connector.enabled)}
                onCheckedChange={onSetEnabled}
              />
            </div>
            {connector.installState === "needs_repair" && (
              <div>
                <Button size="sm" disabled={state.busy} onClick={() => onSetEnabled(true)}>
                  Repair hooks
                </Button>
              </div>
            )}
            {state.actionError && (
              <p
                role="alert"
                className="rounded-lg border border-error/25 bg-error/[0.06] px-3 py-2 text-sm text-red-300"
              >
                {state.actionError}
              </p>
            )}
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs">
              <dt className="text-muted">Last event</dt>
              <dd>
                {connector.lastEventAtMs
                  ? formatRelative(connector.lastEventAtMs, now)
                  : "None yet"}
              </dd>
              <dt className="text-muted">Buffered</dt>
              <dd>{connector.bufferedEvents}</dd>
              <dt className="text-muted">Settings file</dt>
              <dd className="truncate font-mono" title={connector.settingsPath}>
                {connector.settingsPath}
              </dd>
            </dl>
            <p className="text-xs text-muted">
              Monarch adds its own hook entries and never changes or removes yours. It only
              observes: it cannot approve, deny or block anything, and prompts, file contents and
              tool output are never stored.
            </p>
          </>
        )}
      </CardContent>
    </Card>
  );
}
