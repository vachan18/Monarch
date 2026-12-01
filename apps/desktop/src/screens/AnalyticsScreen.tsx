import { AGENT_KINDS } from "@devpulse/event-schema";
import { ChartColumn, CheckCircle2, Clock, Layers, Timer } from "lucide-react";
import { useState } from "react";
import type { ScreenProps } from "../app/AppShell";
import { BarList } from "../components/charts/BarList";
import { StackedBarChart } from "../components/charts/StackedBarChart";
import { PageHeader } from "../components/PageHeader";
import { EmptyState } from "../components/StateViews";
import { StatCard } from "../components/StatCard";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { AGENT_META } from "../domain/agents";
import { minutesByAgent, successRate, toolUsage, totalMinutes } from "../domain/selectors";
import { formatMinutes } from "../lib/format";

type Range = "7" | "14";

const AGENT_BAR = {
  claude_code: "bg-agent-claude",
  antigravity: "bg-agent-antigravity",
  vscode: "bg-agent-vscode",
} as const;

export function AnalyticsScreen({ snapshot }: ScreenProps) {
  const [range, setRange] = useState<Range>("7");
  const days = snapshot.daily.slice(-Number(range));

  if (!snapshot.daily.length) {
    return (
      <>
        <PageHeader title="Analytics" description="Trends across your coding agents" />
        <Card>
          <EmptyState
            icon={ChartColumn}
            title="No analytics yet"
            description="Analytics are calculated from session events. Check back after a few sessions."
          />
        </Card>
      </>
    );
  }

  const minutes = days.reduce((sum, day) => sum + totalMinutes(day), 0);
  const sessions = days.reduce((sum, day) => sum + day.sessions, 0);
  const rate = successRate(snapshot.sessions);
  const byAgent = minutesByAgent(days);
  const tools = toolUsage(snapshot.events);

  return (
    <>
      <PageHeader
        title="Analytics"
        description="Active time is measured from session events, not estimated"
        actions={
          <Segmented
            label="Date range"
            value={range}
            onChange={setRange}
            options={[
              { value: "7", label: "7 days" },
              { value: "14", label: "14 days" },
            ]}
          />
        }
      />

      <section aria-label="Summary" className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        <StatCard
          label="Active time"
          value={formatMinutes(minutes)}
          icon={Clock}
          hint={`Last ${range} days`}
        />
        <StatCard
          label="Sessions"
          value={sessions}
          icon={Layers}
          hint={`${(sessions / days.length).toFixed(1)} per day`}
        />
        <StatCard
          label="Avg. session"
          value={sessions ? formatMinutes(minutes / sessions) : "—"}
          icon={Timer}
          hint="Active time per session"
        />
        <StatCard
          label="Completion rate"
          value={rate === null ? "—" : `${Math.round(rate * 100)}%`}
          icon={CheckCircle2}
          hint="Finished without errors"
        />
      </section>

      <Card>
        <CardHeader>
          <div>
            <CardTitle>Active time by agent</CardTitle>
            <CardDescription>Minutes per day with at least one running session</CardDescription>
          </div>
        </CardHeader>
        <CardContent>
          <StackedBarChart
            days={days}
            label={`Active minutes per day, last ${range} days`}
            height={240}
          />
        </CardContent>
      </Card>

      <div className="grid gap-4 xl:grid-cols-2">
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Time per agent</CardTitle>
              <CardDescription>Total active time, last {range} days</CardDescription>
            </div>
          </CardHeader>
          <CardContent>
            <BarList
              label="Active time per agent"
              formatValue={formatMinutes}
              items={AGENT_KINDS.map((agent) => ({
                key: agent,
                label: AGENT_META[agent].short,
                value: byAgent[agent],
                barClass: AGENT_BAR[agent],
              })).sort((a, b) => b.value - a.value)}
            />
          </CardContent>
        </Card>
        <Card>
          <CardHeader>
            <div>
              <CardTitle>Most used tools</CardTitle>
              <CardDescription>Tool calls reported by agents</CardDescription>
            </div>
          </CardHeader>
          <CardContent>
            {tools.length ? (
              <BarList
                label="Tool calls per tool"
                monoLabels
                items={tools.map((t) => ({ key: t.tool, label: t.tool, value: t.count }))}
              />
            ) : (
              <EmptyState title="No tool calls yet" />
            )}
          </CardContent>
        </Card>
      </div>
    </>
  );
}
