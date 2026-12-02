import * as vscode from "vscode";

import type { HealthState, QueueStatus } from "./queue";

const PRESENTATION: Record<HealthState | "off", { icon: string; label: string }> = {
  connected: { icon: "$(broadcast)", label: "Connected" },
  waiting: { icon: "$(clock)", label: "Waiting for Monarch" },
  disconnected: { icon: "$(debug-disconnect)", label: "Disconnected" },
  error: { icon: "$(warning)", label: "Needs attention" },
  off: { icon: "$(circle-slash)", label: "Off" },
};

/** Connector health in the status bar; click for actions. */
export class StatusBar implements vscode.Disposable {
  private readonly item: vscode.StatusBarItem;

  constructor(command: string) {
    this.item = vscode.window.createStatusBarItem(
      "monarch.status",
      vscode.StatusBarAlignment.Right,
      100,
    );
    this.item.name = "Monarch Connector";
    this.item.command = command;
    this.item.show();
  }

  render(status: QueueStatus, enabled: boolean): void {
    const state = enabled ? status.health : "off";
    const { icon, label } = PRESENTATION[state];
    this.item.text = `${icon} Monarch`;
    this.item.backgroundColor =
      state === "error" ? new vscode.ThemeColor("statusBarItem.warningBackground") : undefined;

    const lines = [`**Monarch Connector:** ${label}`];
    if (state === "off") {
      lines.push("Event forwarding is turned off (`monarch.enabled`).");
    } else {
      if (status.reason && state !== "connected") lines.push(escape(status.reason));
      if (status.pending > 0) lines.push(`${status.pending} event(s) waiting to be delivered`);
      lines.push(`${status.delivered} event(s) delivered this session`);
      if (status.lastDeliveredAtMs !== undefined) {
        lines.push(`Last delivery: ${new Date(status.lastDeliveredAtMs).toLocaleTimeString()}`);
      }
      if (status.rejected > 0) lines.push(`${status.rejected} event(s) rejected by Monarch`);
      if (status.dropped > 0) lines.push(`${status.dropped} event(s) dropped (queue full)`);
    }
    lines.push("", "Click for options");
    this.item.tooltip = new vscode.MarkdownString(lines.join("\n\n"));
    this.item.accessibilityInformation = { label: `Monarch Connector: ${label}` };
  }

  dispose(): void {
    this.item.dispose();
  }
}

function escape(text: string): string {
  return text.replace(/[\\`*_{}[\]()#+\-.!<>|]/g, "\\$&");
}
