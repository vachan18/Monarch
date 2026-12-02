import * as vscode from "vscode";

export const SECTION = "monarch";

/** The `monarch.*` settings (all application-scoped: a workspace cannot change them). */
export interface ConnectorConfig {
  enabled: boolean;
  events: {
    workspace: boolean;
    terminals: boolean;
    terminalCommands: boolean;
    tasks: boolean;
    fileSaves: boolean;
  };
  privacy: {
    includeFileNames: boolean;
    includeCommandNames: boolean;
  };
  copilot: {
    statusTool: boolean;
    includeSummaries: boolean;
  };
  dataDirectory: string;
}

export function readConfig(): ConnectorConfig {
  const c = vscode.workspace.getConfiguration(SECTION);
  const flag = (key: string, fallback: boolean) => c.get<boolean>(key, fallback) === true;
  return {
    enabled: flag("enabled", true),
    events: {
      workspace: flag("events.workspace", true),
      terminals: flag("events.terminals", true),
      terminalCommands: flag("events.terminalCommands", true),
      tasks: flag("events.tasks", true),
      fileSaves: flag("events.fileSaves", true),
    },
    privacy: {
      includeFileNames: flag("privacy.includeFileNames", true),
      includeCommandNames: flag("privacy.includeCommandNames", false),
    },
    copilot: {
      statusTool: flag("copilot.statusTool", false),
      includeSummaries: flag("copilot.includeSummaries", false),
    },
    dataDirectory: c.get<string>("dataDirectory", "") ?? "",
  };
}
