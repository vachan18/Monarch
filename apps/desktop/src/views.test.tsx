import { renderToString } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DashboardView } from "./dashboard/DashboardView";
import type { SettingsState } from "./hooks/useDesktopSettings";
import { WidgetView } from "./widget/WidgetView";

const noop = () => {};

const ready: SettingsState = {
  status: "ready",
  actionError: null,
  settings: {
    widgetVisible: true,
    widgetAlwaysOnTop: false,
    widgetExpanded: false,
    notificationsEnabled: true,
    launchOnStartup: false,
  },
};

describe("dashboard", () => {
  it("renders one switch per setting reflecting its value", () => {
    const html = renderToString(<DashboardView state={ready} onChange={noop} />);
    expect(html).toContain("DevPulse AI");
    expect(html.match(/role="switch"/g)).toHaveLength(4);
    expect(html.match(/aria-checked="true"/g)).toHaveLength(2);
    expect(html).toContain("Launch on Windows startup");
  });

  it.each<[SettingsState, string]>([
    [{ status: "loading" }, "Loading settings"],
    [{ status: "unavailable" }, "available in the DevPulse desktop app"],
    [{ status: "error", message: "db locked" }, "db locked"],
    [{ ...ready, actionError: "registry denied" } as SettingsState, "registry denied"],
  ])("renders the %o state", (state, text) => {
    expect(renderToString(<DashboardView state={state} onChange={noop} />)).toContain(text);
  });

  it("does not claim that agents are connected", () => {
    expect(renderToString(<DashboardView state={ready} onChange={noop} />)).toContain(
      "No agents connected",
    );
  });
});

describe("floating widget", () => {
  const render = (expanded: boolean, error: string | null = null) =>
    renderToString(
      <WidgetView
        expanded={expanded}
        error={error}
        onToggleExpanded={noop}
        onHide={noop}
        onOpenDashboard={noop}
      />,
    );

  it("collapsed: shows status, expand and hide controls only", () => {
    const html = render(false);
    expect(html).toContain('aria-label="Expand"');
    expect(html).toContain('aria-label="Hide widget"');
    expect(html).not.toContain("Open dashboard");
  });

  it("expanded: shows the panel and a collapse control", () => {
    const html = render(true);
    expect(html).toContain('aria-label="Collapse"');
    expect(html).toContain("Open dashboard");
  });

  it("is draggable but its buttons are not drag regions", () => {
    const html = render(true);
    expect(html).toContain("data-tauri-drag-region");
    expect(html).not.toMatch(/<button[^>]*data-tauri-drag-region/);
  });

  it("shows errors in place of the status line", () => {
    expect(render(false, "IPC denied")).toContain("IPC denied");
  });
});
