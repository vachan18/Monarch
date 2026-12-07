import { MotionConfig } from "motion/react";
import { useMemo, useState } from "react";
import { useData } from "../data/DataProvider";
import { useDesktopSettings } from "../hooks/useDesktopSettings";
import { useNow } from "../hooks/useNow";
import { deriveWidgetModel } from "./model";
import { WidgetView } from "./WidgetView";

/** Floating widget window. Must be rendered inside a <DataProvider>. */
export function Widget() {
  const { state: settings, run } = useDesktopSettings();
  const { state } = useData();
  const nowMs = useNow();
  const model = useMemo(() => deriveWidgetModel(state, nowMs), [state, nowMs]);
  // In a plain browser (`pnpm dev`) there is no backend, so keep expand state locally.
  const [localExpanded, setLocalExpanded] = useState(false);
  const desktop = settings.status !== "unavailable";
  const expanded = desktop
    ? settings.status === "ready" && settings.settings.widgetExpanded
    : localExpanded;
  const error =
    settings.status === "error"
      ? settings.message
      : settings.status === "ready"
        ? settings.actionError
        : null;

  return (
    <MotionConfig reducedMotion="user">
      <WidgetView
        expanded={expanded}
        model={model}
        nowMs={nowMs}
        error={error}
        onToggleExpanded={() =>
          desktop
            ? run((client) => client.setWidgetExpanded(!expanded))
            : setLocalExpanded(!expanded)
        }
        onHide={() => run((client) => client.setWidgetVisible(false))}
        onOpenDashboard={() => run((client) => client.showDashboard())}
        onOpenSession={(sessionId) => run((client) => client.showDashboard(sessionId))}
      />
    </MotionConfig>
  );
}
