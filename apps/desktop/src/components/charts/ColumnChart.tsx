import { useId, useState, type KeyboardEvent } from "react";
import { cn } from "../../lib/utils";

export interface ColumnSeries {
  key: string;
  label: string;
  /** Background class for the series' segments and legend swatch. */
  className: string;
}

export interface ColumnPoint {
  key: string;
  /** Axis label, e.g. "Mo" or "Dec 2". */
  short: string;
  /** Full label for the tooltip and data table. */
  label: string;
  /** One value per series, in series order. */
  values: readonly number[];
}

/** Axis maximum and step rounded to 1, 2 or 5 × 10ⁿ, with at most four intervals. */
export function niceScale(max: number): { max: number; step: number } {
  if (max <= 0) return { max: 4, step: 1 };
  const raw = max / 4;
  const magnitude = 10 ** Math.floor(Math.log10(raw));
  const step =
    [1, 2, 5, 10].map((m) => m * magnitude).find((s) => s >= raw && Number.isInteger(s)) ??
    Math.ceil(raw);
  const safeStep = Math.max(1, step);
  return { max: Math.ceil(max / safeStep) * safeStep, step: safeStep };
}

interface ColumnChartProps {
  points: readonly ColumnPoint[];
  series: readonly ColumnSeries[];
  /** Accessible name and caption. */
  label: string;
  height?: number;
  formatValue?: (value: number) => string;
}

/**
 * Stacked columns with a recessive grid, direct legend and a tooltip that follows the pointer
 * or keyboard focus (Tab to the plot, arrow keys between columns). A table repeats the data for
 * screen readers. Heights transition when the data changes; nothing animates on its own.
 */
export function ColumnChart({
  points,
  series,
  label,
  height = 200,
  formatValue = (v) => v.toLocaleString(),
}: ColumnChartProps) {
  const [active, setActive] = useState<number | null>(null);
  const tableId = useId();
  const totals = points.map((p) => p.values.reduce((sum, v) => sum + v, 0));
  const scale = niceScale(Math.max(0, ...totals));
  const ticks: number[] = [];
  for (let tick = scale.max; tick >= 0; tick -= scale.step) ticks.push(tick);
  const labelEvery = Math.max(1, Math.ceil(points.length / 10));
  const activePoint = active === null ? undefined : points[active];

  const onKeyDown = (event: KeyboardEvent) => {
    if (!points.length) return;
    const current = active ?? -1;
    if (event.key === "ArrowRight") setActive(Math.min(points.length - 1, current + 1));
    else if (event.key === "ArrowLeft") setActive(Math.max(0, current - 1));
    else if (event.key === "Home") setActive(0);
    else if (event.key === "End") setActive(points.length - 1);
    else if (event.key === "Escape") setActive(null);
    else return;
    event.preventDefault();
  };

  return (
    <figure className="flex flex-col gap-3">
      <figcaption className="sr-only">{label}</figcaption>
      {series.length > 1 && (
        <ul className="flex flex-wrap gap-x-4 gap-y-1" aria-label="Legend">
          {series.map((s) => (
            <li key={s.key} className="inline-flex items-center gap-1.5 text-xs text-muted">
              <span aria-hidden="true" className={cn("size-2 rounded-[2px]", s.className)} />
              {s.label}
            </li>
          ))}
        </ul>
      )}
      <div className="flex gap-3">
        <div
          aria-hidden="true"
          className="relative w-8 shrink-0 text-right text-[10px] text-subtle tabular"
          style={{ height }}
        >
          {ticks.map((tick) => (
            <span
              key={tick}
              className="absolute right-0 -translate-y-1/2"
              style={{ top: `${(1 - tick / scale.max) * 100}%` }}
            >
              {formatValue(tick)}
            </span>
          ))}
        </div>
        <div className="relative min-w-0 flex-1">
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 top-0"
            style={{ height }}
          >
            {ticks.map((tick) => (
              <span
                key={tick}
                className={cn(
                  "absolute inset-x-0 h-px",
                  tick === 0 ? "bg-line-strong" : "bg-line/70",
                )}
                style={{ top: `${(1 - tick / scale.max) * 100}%` }}
              />
            ))}
          </div>
          <div
            role="group"
            aria-label={`${label}. Use left and right arrow keys to inspect values.`}
            aria-describedby={tableId}
            tabIndex={0}
            onKeyDown={onKeyDown}
            onBlur={() => setActive(null)}
            onMouseLeave={() => setActive(null)}
            className={cn(
              "relative flex items-end rounded-sm focus-visible:outline-offset-4",
              points.length > 31 ? "gap-px" : "gap-[5px]",
            )}
            style={{ height }}
          >
            {points.map((point, index) => (
              <div
                key={point.key}
                onMouseEnter={() => setActive(index)}
                className="relative flex h-full min-w-0 flex-1 flex-col items-center justify-end"
              >
                {active === index && (
                  <span
                    aria-hidden="true"
                    className="absolute inset-0 rounded-sm bg-white/[0.03]"
                  />
                )}
                <div
                  className={cn(
                    "relative flex w-full max-w-10 flex-col-reverse gap-px overflow-hidden rounded-t-[3px] transition-[height,opacity] duration-500 ease-snappy",
                    active !== null && active !== index && "opacity-45",
                  )}
                  style={{ height: `${((totals[index] ?? 0) / scale.max) * 100}%` }}
                >
                  {series.map((s, i) => {
                    const value = point.values[i] ?? 0;
                    return value > 0 ? (
                      <span
                        key={s.key}
                        className={cn("w-full shrink-0", s.className)}
                        style={{ flexGrow: value, flexBasis: 0 }}
                      />
                    ) : null;
                  })}
                </div>
              </div>
            ))}
            {activePoint && active !== null && (
              <ChartTooltip
                point={activePoint}
                series={series}
                position={(active + 0.5) / points.length}
                formatValue={formatValue}
              />
            )}
          </div>
          <div
            aria-hidden="true"
            className={cn(
              "mt-2 flex text-[10px] text-subtle",
              points.length > 31 ? "gap-px" : "gap-[5px]",
            )}
          >
            {points.map((point, index) => (
              <span
                key={point.key}
                className="min-w-0 flex-1 overflow-visible text-center whitespace-nowrap"
              >
                {(points.length - 1 - index) % labelEvery === 0 ? point.short : ""}
              </span>
            ))}
          </div>
        </div>
      </div>

      <table id={tableId} className="sr-only">
        <caption>{label}</caption>
        <thead>
          <tr>
            <th scope="col">Date</th>
            {series.map((s) => (
              <th key={s.key} scope="col">
                {s.label}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {points.map((point) => (
            <tr key={point.key}>
              <th scope="row">{point.label}</th>
              {series.map((s, i) => (
                <td key={s.key}>{formatValue(point.values[i] ?? 0)}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}

function ChartTooltip({
  point,
  series,
  position,
  formatValue,
}: {
  point: ColumnPoint;
  series: readonly ColumnSeries[];
  position: number;
  formatValue: (value: number) => string;
}) {
  const translate = position < 0.2 ? "0%" : position > 0.8 ? "-100%" : "-50%";
  const total = point.values.reduce((sum, v) => sum + v, 0);
  return (
    <div
      role="status"
      className="pointer-events-none absolute top-0 z-10 min-w-40 rounded-lg border border-line-strong bg-elevated/95 px-3 py-2 text-xs shadow-xl shadow-black/40 backdrop-blur"
      style={{ left: `${position * 100}%`, transform: `translateX(${translate})` }}
    >
      <p className="font-medium text-fg">{point.label}</p>
      <ul className="mt-1.5 flex flex-col gap-1">
        {series.map((s, i) => (
          <li key={s.key} className="flex items-center gap-2 text-muted">
            <span aria-hidden="true" className={cn("size-2 rounded-[2px]", s.className)} />
            <span className="flex-1">{s.label}</span>
            <span className="text-fg tabular">{formatValue(point.values[i] ?? 0)}</span>
          </li>
        ))}
      </ul>
      {series.length > 1 && (
        <p className="mt-1.5 flex justify-between border-t border-line pt-1.5 text-muted">
          Total <span className="text-fg tabular">{formatValue(total)}</span>
        </p>
      )}
    </div>
  );
}
