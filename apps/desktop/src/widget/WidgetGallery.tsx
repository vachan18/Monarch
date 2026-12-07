import type { ReactNode } from "react";
import { useData, type DataState } from "../data/DataProvider";
import { useNow } from "../hooks/useNow";
import { deriveWidgetModel, type WidgetModel } from "./model";
import { WidgetView } from "./WidgetView";

const noop = () => {};
/** Window sizes from `src-tauri/src/windows.rs` (logical px). */
const EXPANDED_HEIGHT = 380;

/**
 * Renders the widget's three visual states at their real window sizes, from the current
 * activity data, so they can be reviewed from Settings.
 */
export function WidgetGallery() {
  const { state } = useData();
  const nowMs = useNow();
  const model = deriveWidgetModel(state, nowMs);
  // Show "attention" and "working" variants even when only one applies right now.
  const calm: WidgetModel =
    model.mode === "attention" && model.attention
      ? deriveWidgetModel(withoutAttention(state), nowMs)
      : model;

  return (
    <div className="flex flex-wrap gap-5">
      <Frame label="Compact" height={64}>
        <WidgetView
          expanded={false}
          model={calm}
          nowMs={nowMs}
          error={null}
          onToggleExpanded={noop}
          onHide={noop}
          onOpenDashboard={noop}
          onOpenSession={noop}
        />
      </Frame>
      <Frame label="Expanded" height={EXPANDED_HEIGHT}>
        <WidgetView
          expanded
          model={calm}
          nowMs={nowMs}
          error={null}
          onToggleExpanded={noop}
          onHide={noop}
          onOpenDashboard={noop}
          onOpenSession={noop}
        />
      </Frame>
      {model.mode === "attention" && (
        <Frame label="Attention required" height={EXPANDED_HEIGHT}>
          <WidgetView
            expanded
            model={model}
            nowMs={nowMs}
            error={null}
            onToggleExpanded={noop}
            onHide={noop}
            onOpenDashboard={noop}
            onOpenSession={noop}
          />
        </Frame>
      )}
    </div>
  );
}

function withoutAttention(state: DataState): DataState {
  if (state.status !== "ready") return state;
  return {
    ...state,
    snapshot: {
      ...state.snapshot,
      sessions: state.snapshot.sessions.filter((s) => s.status !== "waiting"),
    },
  };
}

function Frame({
  label,
  height,
  children,
}: {
  label: string;
  height: number;
  children: ReactNode;
}) {
  return (
    <figure className="flex flex-col gap-2">
      <figcaption className="text-xs font-medium text-muted">{label}</figcaption>
      {/* `inert` keeps preview buttons out of the tab order; they are not real controls. */}
      <div inert className="w-[320px] max-w-full" style={{ height }}>
        {children}
      </div>
    </figure>
  );
}
