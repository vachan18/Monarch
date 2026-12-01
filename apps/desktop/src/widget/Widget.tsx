import { useDesktopSettings } from "../hooks/useDesktopSettings";
import { WidgetView } from "./WidgetView";

/** Floating widget window. */
export function Widget() {
  const { state, run } = useDesktopSettings();
  const expanded = state.status === "ready" && state.settings.widgetExpanded;
  const error =
    state.status === "error" ? state.message : state.status === "ready" ? state.actionError : null;

  return (
    <WidgetView
      expanded={expanded}
      error={error}
      onToggleExpanded={() => run((client) => client.setWidgetExpanded(!expanded))}
      onHide={() => run((client) => client.setWidgetVisible(false))}
      onOpenDashboard={() => run((client) => client.showDashboard())}
    />
  );
}
