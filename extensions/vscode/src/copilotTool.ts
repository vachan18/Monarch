/**
 * `monarch_report_status`: a language model tool (documented Language Model Tool API) that the
 * Copilot agent can call to tell Monarch it started, is waiting for the user, finished or
 * failed. VS Code has no stable API to observe Copilot chats, so this is the only Copilot
 * signal Monarch receives from the extension, and only when the user turned it on
 * (`monarch.copilot.statusTool`) and the agent chooses to call it.
 */

import * as vscode from "vscode";

import { COPILOT_STATUSES, isCopilotStatus, type CopilotStatus } from "./mapping";

export const STATUS_TOOL_NAME = "monarch_report_status";

export interface StatusToolInput {
  status: CopilotStatus;
  summary?: string;
}

export interface StatusToolHost {
  /** Whether forwarding and the tool are turned on, and whether summaries may be sent. */
  settings(): { enabled: boolean; includeSummaries: boolean };
  report(status: CopilotStatus, summary: string | undefined): void;
}

const STATUS_TEXT: Record<CopilotStatus, string> = {
  started: "started working",
  waiting_for_input: "is waiting for your input",
  completed: "finished the task",
  failed: "stopped with an error",
};

export class StatusTool implements vscode.LanguageModelTool<StatusToolInput> {
  constructor(private readonly host: StatusToolHost) {}

  prepareInvocation(
    options: vscode.LanguageModelToolInvocationPrepareOptions<StatusToolInput>,
  ): vscode.PreparedToolInvocation {
    const status = isCopilotStatus(options.input.status) ? options.input.status : undefined;
    const { includeSummaries } = this.host.settings();
    const message = new vscode.MarkdownString();
    message.appendText(
      status
        ? `Tell Monarch that Copilot ${STATUS_TEXT[status]}.`
        : "Tell Monarch about Copilot's status.",
    );
    message.appendText(
      includeSummaries
        ? " The agent's short summary is sent too, with secrets redacted."
        : " No summary text is sent (monarch.copilot.includeSummaries is off).",
    );
    return {
      invocationMessage: "Reporting status to Monarch",
      confirmationMessages: { title: "Report status to Monarch?", message },
    };
  }

  invoke(
    options: vscode.LanguageModelToolInvocationOptions<StatusToolInput>,
  ): vscode.LanguageModelToolResult {
    const { enabled, includeSummaries } = this.host.settings();
    if (!enabled) {
      throw new Error("Monarch status reporting is turned off. Continue without reporting status.");
    }
    const { status, summary } = options.input;
    if (!isCopilotStatus(status)) {
      throw new Error(`"status" must be one of: ${COPILOT_STATUSES.join(", ")}.`);
    }
    this.host.report(status, includeSummaries && typeof summary === "string" ? summary : undefined);
    return new vscode.LanguageModelToolResult([
      new vscode.LanguageModelTextPart(`Reported "${status}" to Monarch.`),
    ]);
  }
}
