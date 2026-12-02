/**
 * Monarch Connector: forwards VS Code activity to the Monarch desktop app.
 *
 * Every VS Code window is one Monarch session (agent `vscode`). Signals come only from stable,
 * documented VS Code APIs: window/workspace lifecycle, terminals and shell-integration command
 * events, tasks, document saves, and the optional Copilot status tool. See
 * docs/INTEGRATIONS.md#vs-code--github-copilot for the mapping and privacy rules.
 */

import { randomUUID } from "node:crypto";

import * as vscode from "vscode";

import type { AgentEvent } from "./schema";

import { readConfig, SECTION, type ConnectorConfig } from "./config";
import { STATUS_TOOL_NAME, StatusTool } from "./copilotTool";
import { EventMapper, type TaskKind } from "./mapping";
import { claimPending, savePending } from "./pendingStore";
import { DeliveryQueue } from "./queue";
import { StatusBar } from "./statusBar";
import { commandName, Redactor } from "./text";
import {
  checkHealth,
  monarchDataDir,
  postEvent,
  readServiceFile,
  SERVICE_FILE_NAME,
} from "./transport";

/** Saves of the same file closer together than this are reported once (auto-save). */
const SAVE_THROTTLE_MS = 10_000;
const MAX_TRACKED_SAVES = 500;
/** Time allowed on shutdown to deliver the final events before they are saved for later. */
const SHUTDOWN_FLUSH_MS = 1500;
const SAVE_SCHEMES = new Set(["file", "vscode-remote"]);
/** A terminal opened this shortly before a task starts is the task's terminal. */
const TASK_TERMINAL_WINDOW_MS = 1500;

const COMMANDS = {
  showStatus: "monarch.showStatus",
  reconnect: "monarch.reconnect",
  showLog: "monarch.showLog",
} as const;

class Connector implements vscode.Disposable {
  private config: ConnectorConfig = readConfig();
  private readonly log = vscode.window.createOutputChannel("Monarch Connector", { log: true });
  private readonly redactor = Redactor.fromProcessEnv();
  private readonly mapper: EventMapper;
  private readonly queue: DeliveryQueue;
  private readonly statusBar = new StatusBar(COMMANDS.showStatus);
  private readonly disposables: vscode.Disposable[] = [];
  private serviceWatcher: vscode.FileSystemWatcher | undefined;
  /** Whether a `session_started` was sent without a matching `session_ended`. */
  private sessionOpen = false;
  private readonly lastSave = new Map<string, number>();
  private readonly taskExitCodes = new WeakMap<vscode.TaskExecution, number | undefined>();
  private readonly endedTasks = new WeakSet<vscode.TaskExecution>();
  /** Terminals the task system runs tasks in; their commands are reported as tasks. */
  private readonly taskTerminals = new WeakSet<vscode.Terminal>();
  /** Terminal opens held back for {@link TASK_TERMINAL_WINDOW_MS}. */
  private readonly pendingOpens = new Map<
    vscode.Terminal,
    { event: AgentEvent | undefined; openedAt: number; timer: ReturnType<typeof setTimeout> }
  >();
  /** Tasks started and not yet ended. */
  private readonly runningTasks = new Set<vscode.TaskExecution>();
  /** Terminal commands started and not yet ended, with their terminal and label. */
  private readonly runningCommands = new Map<
    vscode.TerminalShellExecution,
    { terminal: vscode.Terminal; command: string | undefined }
  >();

  constructor(private readonly context: vscode.ExtensionContext) {
    const windowId = randomUUID();
    this.mapper = new EventMapper({
      sessionId: `vscode-${windowId}`,
      copilotSessionId: `vscode-copilot-${windowId}`,
      redactor: this.redactor,
    });
    this.queue = new DeliveryQueue({
      locateService: () => readServiceFile(this.dataDir()),
      post: (service, body) => postEvent(service, body),
      checkHealth: (service) => checkHealth(service),
      onStatus: (status) => this.statusBar.render(status, this.config.enabled),
      log: (message) => this.log.warn(message),
    });
    this.statusBar.render(this.queue.snapshot, this.config.enabled);
  }

  start(): void {
    const restored = claimPending(this.context.globalStorageUri.fsPath);
    if (restored.length > 0) {
      this.log.info(`Delivering ${restored.length} event(s) saved by an earlier VS Code window`);
      this.queue.enqueue(restored);
    }
    this.watchServiceFile();
    this.registerCommands();
    this.registerListeners();
    this.disposables.push(
      vscode.lm.registerTool(
        STATUS_TOOL_NAME,
        new StatusTool({
          settings: () => ({
            enabled: this.config.enabled && this.config.copilot.statusTool,
            includeSummaries: this.config.copilot.includeSummaries,
          }),
          report: (status, summary) =>
            this.send([this.mapper.copilotStatus(status, summary, this.defaultWorkspace())]),
        }),
      ),
    );
    if (this.config.enabled) this.openSession();
    void this.queue.probe();
  }

  /** Ends the session and delivers what it can; the rest is saved for the next window. */
  async stop(): Promise<void> {
    this.closeSession();
    await this.queue.flush(Date.now() + SHUTDOWN_FLUSH_MS);
    const remaining = this.queue.drain();
    if (remaining.length > 0) {
      try {
        savePending(this.context.globalStorageUri.fsPath, remaining);
      } catch (error) {
        this.log.error(`Could not save ${remaining.length} undelivered event(s): ${String(error)}`);
      }
    }
    this.dispose();
  }

  dispose(): void {
    for (const pending of this.pendingOpens.values()) clearTimeout(pending.timer);
    this.pendingOpens.clear();
    this.queue.dispose();
    this.serviceWatcher?.dispose();
    for (const disposable of this.disposables.splice(0)) disposable.dispose();
    this.statusBar.dispose();
    this.log.dispose();
  }

  private dataDir(): string {
    return monarchDataDir(this.config.dataDirectory);
  }

  private send(events: AgentEvent[]): void {
    if (!this.config.enabled || events.length === 0) return;
    for (const event of events) this.log.trace(`Queued ${event.kind}`);
    this.queue.enqueue(events);
  }

  private openSession(): void {
    const first = vscode.workspace.workspaceFolders?.[0];
    this.sessionOpen = true;
    this.send([
      this.mapper.windowOpened(first?.uri.fsPath, vscode.workspace.name),
      ...this.idleIfNothingRuns(),
    ]);
  }

  /** Sent even when forwarding was just turned off, so the session does not stay open. */
  private closeSession(): void {
    if (!this.sessionOpen) return;
    this.sessionOpen = false;
    this.queue.enqueue([this.mapper.windowClosed(this.defaultWorkspace())]);
  }

  /** Monarch rewrites the service file on every start: a change means it (re)started. */
  private watchServiceFile(): void {
    this.serviceWatcher?.dispose();
    const pattern = new vscode.RelativePattern(vscode.Uri.file(this.dataDir()), SERVICE_FILE_NAME);
    const watcher = vscode.workspace.createFileSystemWatcher(pattern);
    const probe = () => void this.queue.probe();
    watcher.onDidCreate(probe);
    watcher.onDidChange(probe);
    this.serviceWatcher = watcher;
  }

  private registerCommands(): void {
    this.disposables.push(
      vscode.commands.registerCommand(COMMANDS.showStatus, () => this.showStatusMenu()),
      vscode.commands.registerCommand(COMMANDS.reconnect, () => this.queue.probe()),
      vscode.commands.registerCommand(COMMANDS.showLog, () => this.log.show(true)),
    );
  }

  private async showStatusMenu(): Promise<void> {
    type Item = vscode.QuickPickItem & { run: () => unknown };
    const enabled = this.config.enabled;
    const items: Item[] = [
      { label: "$(refresh) Reconnect now", run: () => this.queue.probe() },
      {
        label: enabled
          ? "$(circle-slash) Turn event forwarding off"
          : "$(play) Turn event forwarding on",
        run: () =>
          vscode.workspace
            .getConfiguration(SECTION)
            .update("enabled", !enabled, vscode.ConfigurationTarget.Global),
      },
      {
        label: "$(settings-gear) Open settings",
        run: () =>
          vscode.commands.executeCommand(
            "workbench.action.openSettings",
            "@ext:monarch.monarch-vscode",
          ),
      },
      { label: "$(output) Show log", run: () => this.log.show(true) },
    ];
    const picked = await vscode.window.showQuickPick(items, { title: "Monarch Connector" });
    await picked?.run();
  }

  private onConfigChanged(): void {
    const previous = this.config;
    this.config = readConfig();
    if (previous.dataDirectory !== this.config.dataDirectory) {
      this.watchServiceFile();
      void this.queue.probe();
    }
    if (previous.enabled && !this.config.enabled) {
      this.closeSession();
    } else if (!previous.enabled && this.config.enabled) {
      this.openSession();
    }
    this.statusBar.render(this.queue.snapshot, this.config.enabled);
  }

  private registerListeners(): void {
    const { workspace, window, tasks } = vscode;
    this.disposables.push(
      workspace.onDidChangeConfiguration((event) => {
        if (event.affectsConfiguration(SECTION)) this.onConfigChanged();
      }),

      workspace.onDidChangeWorkspaceFolders((event) => {
        if (!this.config.events.workspace) return;
        this.send([
          ...event.added.map((f) => this.mapper.folderChanged("added", f.uri.fsPath, f.name)),
          ...event.removed.map((f) => this.mapper.folderChanged("removed", f.uri.fsPath, f.name)),
        ]);
      }),

      // A new terminal is reported only after a short delay: if a task starts meanwhile, the
      // terminal is the task's and is not reported (the task events cover it).
      window.onDidOpenTerminal((terminal) => {
        const event = this.config.events.terminals
          ? this.mapper.terminalChanged("opened", terminal.name, this.terminalWorkspace(terminal))
          : undefined;
        const timer = setTimeout(() => this.releaseOpen(terminal), TASK_TERMINAL_WINDOW_MS);
        this.pendingOpens.set(terminal, { event, openedAt: Date.now(), timer });
      }),
      window.onDidCloseTerminal((terminal) => {
        this.releaseOpen(terminal);
        // A killed terminal may never report the end of its running command.
        let abandoned = false;
        for (const [execution, entry] of this.runningCommands) {
          if (entry.terminal === terminal) {
            this.runningCommands.delete(execution);
            abandoned = true;
          }
        }
        const events: AgentEvent[] = [];
        if (this.config.events.terminals && !this.taskTerminals.has(terminal)) {
          events.push(
            this.mapper.terminalChanged("closed", terminal.name, this.terminalWorkspace(terminal)),
          );
        }
        if (abandoned) events.push(...this.idleIfNothingRuns());
        this.send(events);
      }),

      // Only fire for terminals with shell integration; the command line is read solely to
      // extract the program name, and only when the user allowed it.
      window.onDidStartTerminalShellExecution(({ terminal, execution }) => {
        if (!this.config.events.terminalCommands || this.isTaskTerminal(terminal)) return;
        const command = this.commandLabel(execution);
        this.runningCommands.set(execution, { terminal, command });
        this.send([
          this.mapper.commandStarted(terminal.name, command, this.terminalWorkspace(terminal)),
        ]);
      }),
      window.onDidEndTerminalShellExecution(({ terminal, execution, exitCode }) => {
        const started = this.runningCommands.get(execution);
        this.runningCommands.delete(execution);
        if (!this.config.events.terminalCommands || this.taskTerminals.has(terminal)) return;
        const command = started ? started.command : this.commandLabel(execution);
        this.send([
          this.mapper.commandEnded(
            terminal.name,
            command,
            this.terminalWorkspace(terminal),
            exitCode,
          ),
          ...this.idleIfNothingRuns(),
        ]);
      }),

      tasks.onDidStartTask(({ execution }) => {
        // The task system opens (or reuses) a terminal right before it starts a task.
        const now = Date.now();
        for (const [terminal, pending] of this.pendingOpens) {
          if (now - pending.openedAt <= TASK_TERMINAL_WINDOW_MS) {
            this.taskTerminals.add(terminal);
            this.releaseOpen(terminal);
          }
        }
        if (!this.config.events.tasks) return;
        this.runningTasks.add(execution);
        this.send([this.mapper.taskStarted(execution.task.name, this.taskWorkspace(execution))]);
      }),
      // Fires before onDidEndTask for tasks backed by a process; remembers the exit code.
      tasks.onDidEndTaskProcess(({ execution, exitCode }) => {
        this.taskExitCodes.set(execution, exitCode);
      }),
      tasks.onDidEndTask(({ execution }) => {
        if (!this.config.events.tasks || this.endedTasks.has(execution)) return;
        this.endedTasks.add(execution);
        this.runningTasks.delete(execution);
        this.send([
          ...this.mapper.taskEnded(
            execution.task.name,
            taskKind(execution.task),
            this.taskWorkspace(execution),
            this.taskExitCodes.get(execution),
          ),
          ...this.idleIfNothingRuns(),
        ]);
      }),

      workspace.onDidSaveTextDocument((document) => {
        if (!this.config.events.fileSaves || !SAVE_SCHEMES.has(document.uri.scheme)) return;
        if (this.isThrottledSave(document.uri.toString())) return;
        this.send([
          this.mapper.fileSaved(
            document.uri.fsPath,
            workspace.getWorkspaceFolder(document.uri)?.uri.fsPath ?? this.defaultWorkspace(),
            this.config.privacy.includeFileNames,
          ),
        ]);
      }),
    );
  }

  /** Reports a held terminal open now, unless the terminal turned out to be a task's. */
  private releaseOpen(terminal: vscode.Terminal): void {
    const pending = this.pendingOpens.get(terminal);
    if (!pending) return;
    clearTimeout(pending.timer);
    this.pendingOpens.delete(terminal);
    if (pending.event && !this.taskTerminals.has(terminal)) this.send([pending.event]);
  }

  /**
   * Whether commands in `terminal` belong to a task. A command starting in a terminal opened
   * moments ago while a task runs is the task's own command.
   */
  private isTaskTerminal(terminal: vscode.Terminal): boolean {
    if (this.taskTerminals.has(terminal)) return true;
    const pending = this.pendingOpens.get(terminal);
    if (pending && this.runningTasks.size > 0) {
      this.taskTerminals.add(terminal);
      this.releaseOpen(terminal);
      return true;
    }
    return false;
  }

  /** The idle signal, when no observed task or terminal command is still running. */
  private idleIfNothingRuns(): AgentEvent[] {
    const busy = this.runningTasks.size > 0 || this.runningCommands.size > 0;
    return busy ? [] : [this.mapper.idle(this.defaultWorkspace())];
  }

  private commandLabel(execution: vscode.TerminalShellExecution): string | undefined {
    if (!this.config.privacy.includeCommandNames) return undefined;
    return commandName(execution.commandLine.value, this.redactor);
  }

  private isThrottledSave(key: string): boolean {
    const now = Date.now();
    const last = this.lastSave.get(key);
    if (last !== undefined && now - last < SAVE_THROTTLE_MS) return true;
    this.lastSave.delete(key);
    this.lastSave.set(key, now);
    if (this.lastSave.size > MAX_TRACKED_SAVES) {
      const oldest = this.lastSave.keys().next().value;
      if (oldest !== undefined) this.lastSave.delete(oldest);
    }
    return false;
  }

  private defaultWorkspace(): string | undefined {
    return vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  }

  private terminalWorkspace(terminal: vscode.Terminal): string | undefined {
    const cwd = terminal.shellIntegration?.cwd;
    const folder = cwd ? vscode.workspace.getWorkspaceFolder(cwd) : undefined;
    return folder?.uri.fsPath ?? this.defaultWorkspace();
  }

  private taskWorkspace(execution: vscode.TaskExecution): string | undefined {
    const scope = execution.task.scope;
    return typeof scope === "object" && scope !== null ? scope.uri.fsPath : this.defaultWorkspace();
  }
}

function taskKind(task: vscode.Task): TaskKind {
  const id = task.group?.id;
  if (id === vscode.TaskGroup.Build.id) return "build";
  if (id === vscode.TaskGroup.Test.id) return "test";
  return "other";
}

let connector: Connector | undefined;

export function activate(context: vscode.ExtensionContext): void {
  connector = new Connector(context);
  connector.start();
}

export function deactivate(): Promise<void> | undefined {
  const current = connector;
  connector = undefined;
  return current?.stop();
}
