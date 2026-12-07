import { AGENT_KINDS } from "@monarch/event-schema";
import { useId, useState, type KeyboardEvent } from "react";
import { AGENT_META } from "../../domain/agents";
import { totalMinutes } from "../../domain/selectors";
import type { AgentKind, DailyActivity } from "../../domain/types";
import { formatDate, formatMinutes, formatWeekday } from "../../lib/format";
import { cn } from "../../lib/utils";

const SEGMENT_BG: Record<AgentKind, string> = {
  claude_code: "bg-agent-claude",
  antigravity: "bg-agent-antigravity",
  vscode: "bg-agent-vscode",
};

/** Round the axis maximum up to a readable step (30-minute increments). */
function niceMax(value: number): number {
  const step = value > 240 ? 60 : 30;
  return Math.max(step, Math.ceil(value / step) * step);
}

interface StackedBarChartProps {
  days: readonly DailyActivity[];
  /** Accessible name / caption of the chart. */
  label: string;
  height?: number;
}

/**
 * Active minutes per day, stacked by agent. Keyboard: Tab to the chart, arrow keys
 * move between days; the tooltip follows focus. A table view is provided for screen readers.
 */
export function StackedBarChart({ days, label, height = 200 }: StackedBarChartProps) {
  const [active, setActive] = useState<number | null>(null);
  const tableId = useId();
  const max = niceMax(Math.max(0, ...days.map(totalMinutes)));
  const ticks = [max, max / 2, 0];
  const activeDay = active === null ? undefined : days[active];

  const onKeyDown = (event: KeyboardEvent) => {
    if (!days.length) return;
    const current = active ?? -1;
    if (event.key === "ArrowRight") setActive(Math.min(days.length - 1, current + 1));
    else if (event.key === "ArrowLeft") setActive(Math.max(0, current <= 0 ? 0 : current - 1));
    else if (event.key === "Home") setActive(0);
    else if (event.key === "End") setActive(days.length - 1);
    else return;
    event.preventDefault();
  };

  return (
    <figure className="flex flex-col gap-3">
      <figcaption className="sr-only">{label}</figcaption>
      <Legend />
      <div className="flex gap-3">
        {/* Y axis */}
        <div
          className="flex flex-col justify-between text-right text-[10px] text-subtle tabular"
          style={{ height }}
          aria-hidden="true"
        >
          {ticks.map((tick) => (
            <span key={tick} className="-translate-y-1/2 first:translate-y-0 last:translate-y-0">
              {formatMinutes(tick)}
            </span>
          ))}
        </div>
        <div className="relative flex-1">
          {/* Recessive grid */}
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 top-0 flex flex-col justify-between"
            style={{ height }}
          >
            {ticks.map((tick) => (
              <span
                key={tick}
                className={cn("h-px w-full", tick === 0 ? "bg-line-strong" : "bg-line")}
              />
            ))}
          </div>
          <div
            role="group"
            aria-label={`${label}. Use left and right arrow keys to inspect days.`}
            aria-describedby={tableId}
            tabIndex={0}
            onKeyDown={onKeyDown}
            onBlur={() => setActive(null)}
            onMouseLeave={() => setActive(null)}
            className="relative flex items-end gap-[6px] rounded-sm focus-visible:outline-offset-4"
            style={{ height }}
          >
            {days.map((day, index) => {
              const total = totalMinutes(day);
              return (
                <div
                  key={day.dayMs}
                  onMouseEnter={() => setActive(index)}
                  className="relative flex h-full flex-1 cursor-default flex-col items-center justify-end"
                >
                  {/* Hit target spans the full column height */}
                  <div
                    className={cn(
                      "flex w-full max-w-11 flex-col-reverse gap-[2px] overflow-hidden rounded-t-[4px] transition-[height,opacity] duration-500 ease-snappy",
                      active !== null && active !== index && "opacity-40",
                    )}
                    style={{ height: `${(total / max) * 100}%` }}
                  >
                    {AGENT_KINDS.map((agent) =>
                      day.minutes[agent] > 0 ? (
                        <span
                          key={agent}
                          className={cn("w-full shrink-0", SEGMENT_BG[agent])}
                          style={{ flexGrow: day.minutes[agent], flexBasis: 0 }}
                        />
                      ) : null,
                    )}
                  </div>
                </div>
              );
            })}
            {activeDay && active !== null && (
              <Tooltip day={activeDay} position={(active + 0.5) / days.length} />
            )}
          </div>
          <div aria-hidden="true" className="mt-2 flex gap-[6px] text-[10px] text-subtle">
            {days.map((day, index) => (
              <span key={day.dayMs} className="flex-1 truncate text-center">
                {days.length <= 7 || index % 2 === days.length % 2
                  ? formatWeekday(day.dayMs).slice(0, 2)
                  : ""}
              </span>
            ))}
          </div>
        </div>
      </div>

      <table id={tableId} className="sr-only">
        <caption>{label}</caption>
        <thead>
          <tr>
            <th scope="col">Day</th>
            {AGENT_KINDS.map((agent) => (
              <th key={agent} scope="col">
                {AGENT_META[agent].label}
              </th>
            ))}
            <th scope="col">Total</th>
          </tr>
        </thead>
        <tbody>
          {days.map((day) => (
            <tr key={day.dayMs}>
              <th scope="row">{formatDate(day.dayMs)}</th>
              {AGENT_KINDS.map((agent) => (
                <td key={agent}>{formatMinutes(day.minutes[agent])}</td>
              ))}
              <td>{formatMinutes(totalMinutes(day))}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}

function Legend() {
  return (
    <ul className="flex flex-wrap gap-x-4 gap-y-1" aria-label="Legend">
      {AGENT_KINDS.map((agent) => (
        <li key={agent} className="inline-flex items-center gap-1.5 text-xs text-muted">
          <span aria-hidden="true" className={cn("size-2 rounded-[2px]", SEGMENT_BG[agent])} />
          {AGENT_META[agent].label}
        </li>
      ))}
    </ul>
  );
}

function Tooltip({ day, position }: { day: DailyActivity; position: number }) {
  // Keep the tooltip inside the plot near the edges.
  const translate = position < 0.2 ? "0%" : position > 0.8 ? "-100%" : "-50%";
  return (
    <div
      role="status"
      className="pointer-events-none absolute top-0 z-10 min-w-40 rounded-lg border border-line-strong bg-elevated/95 px-3 py-2 text-xs shadow-xl shadow-black/40 backdrop-blur"
      style={{ left: `${position * 100}%`, transform: `translateX(${translate})` }}
    >
      <p className="font-medium text-fg">
        {formatWeekday(day.dayMs)}, {formatDate(day.dayMs)}
      </p>
      <ul className="mt-1.5 flex flex-col gap-1">
        {AGENT_KINDS.map((agent) => (
          <li key={agent} className="flex items-center gap-2 text-muted">
            <span aria-hidden="true" className={cn("size-2 rounded-[2px]", SEGMENT_BG[agent])} />
            <span className="flex-1">{AGENT_META[agent].short}</span>
            <span className="text-fg tabular">{formatMinutes(day.minutes[agent])}</span>
          </li>
        ))}
      </ul>
      <p className="mt-1.5 flex justify-between border-t border-line pt-1.5 text-muted">
        Total <span className="text-fg tabular">{formatMinutes(totalMinutes(day))}</span>
      </p>
    </div>
  );
}
