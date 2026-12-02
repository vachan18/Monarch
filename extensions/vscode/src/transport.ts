/**
 * Finds the Monarch event service and delivers events to it.
 *
 * The desktop app writes `event-service.json` (port and bearer token) into its data directory
 * on every start (docs/EVENT_SCHEMA.md#local-event-service-http-and-websocket). This module
 * only ever connects to `127.0.0.1`, whatever the file says, and bounds every request with
 * timeouts so a hung service cannot stall the extension host.
 */

import { promises as fs } from "node:fs";
import * as http from "node:http";
import * as os from "node:os";
import * as path from "node:path";

/** Tauri app identifier; the data directory is named after it. */
export const APP_IDENTIFIER = "com.monarch.desktop";
export const SERVICE_FILE_NAME = "event-service.json";
const MAX_SERVICE_FILE_BYTES = 4096;
const MAX_RESPONSE_BYTES = 8 * 1024;

/** Where and how to reach the event service. The token is never logged or displayed. */
export interface ServiceInfo {
  readonly port: number;
  readonly token: string;
}

/**
 * Monarch's data directory: `override` (the `monarch.dataDirectory` setting or the
 * `MONARCH_DATA_DIR` environment variable), else the per-user application data folder Tauri
 * uses for the app identifier.
 */
export function monarchDataDir(
  override: string | undefined,
  env: NodeJS.ProcessEnv = process.env,
  platform: NodeJS.Platform = process.platform,
  home: string = os.homedir(),
): string {
  const explicit = override?.trim() || env.MONARCH_DATA_DIR?.trim();
  if (explicit) return explicit;
  if (platform === "win32") {
    return path.win32.join(
      env.APPDATA ?? path.win32.join(home, "AppData", "Roaming"),
      APP_IDENTIFIER,
    );
  }
  if (platform === "darwin") {
    return path.posix.join(home, "Library", "Application Support", APP_IDENTIFIER);
  }
  return path.posix.join(
    env.XDG_DATA_HOME || path.posix.join(home, ".local", "share"),
    APP_IDENTIFIER,
  );
}

export type ServiceLookup =
  | { status: "found"; service: ServiceInfo }
  | { status: "missing" }
  | { status: "unreadable"; reason: string };

/** Reads and validates `event-service.json` from `dataDir`. */
export async function readServiceFile(dataDir: string): Promise<ServiceLookup> {
  let bytes: Buffer;
  try {
    const handle = await fs.open(path.join(dataDir, SERVICE_FILE_NAME), "r");
    try {
      const buffer = Buffer.alloc(MAX_SERVICE_FILE_BYTES);
      const { bytesRead } = await handle.read(buffer, 0, MAX_SERVICE_FILE_BYTES, 0);
      bytes = buffer.subarray(0, bytesRead);
    } finally {
      await handle.close();
    }
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return { status: "missing" };
    return { status: "unreadable", reason: (error as NodeJS.ErrnoException).code ?? "I/O error" };
  }
  return parseServiceFile(bytes.toString("utf8"));
}

export function parseServiceFile(text: string): ServiceLookup {
  let value: unknown;
  try {
    value = JSON.parse(text.replace(/^\uFEFF/, ""));
  } catch {
    return { status: "unreadable", reason: "invalid JSON" };
  }
  const record = (typeof value === "object" && value !== null ? value : {}) as Record<
    string,
    unknown
  >;
  const { port, token } = record;
  const validPort = typeof port === "number" && Number.isInteger(port) && port > 0 && port < 65536;
  const validToken = typeof token === "string" && /^[0-9a-fA-F]{64}$/.test(token);
  if (!validPort || !validToken) return { status: "unreadable", reason: "invalid port or token" };
  return { status: "found", service: { port, token } };
}

export interface Timeouts {
  /** Bounds the wait when nothing listens (Windows retries refused connections). */
  connectMs: number;
  /** Covers the engine's own submit timeout (5 s) plus margin. */
  totalMs: number;
}

export const DEFAULT_TIMEOUTS: Timeouts = { connectMs: 500, totalMs: 7000 };

export type Delivery =
  /** Stored (202) or already stored (200). */
  | { result: "delivered" }
  /** Refused for good (invalid, too large, …). Retrying cannot help. */
  | { result: "rejected"; status: number }
  /** Not stored now; a later attempt can succeed. `unauthorized` means the token is stale. */
  | { result: "retry"; reason: string; unauthorized?: boolean };

export function classifyStatus(status: number): Delivery {
  if (status >= 200 && status < 300) return { result: "delivered" };
  if ([400, 403, 413, 415, 422].includes(status)) return { result: "rejected", status };
  if (status === 401) {
    return { result: "retry", reason: "Monarch did not accept the token", unauthorized: true };
  }
  return { result: "retry", reason: `Monarch answered HTTP ${status}` };
}

/** Posts one serialized event to `POST /v1/events`. Never throws. */
export function postEvent(
  service: ServiceInfo,
  body: string,
  timeouts: Timeouts = DEFAULT_TIMEOUTS,
): Promise<Delivery> {
  return request(service, "POST", "/v1/events", body, timeouts).then(
    (status) => classifyStatus(status),
    (error: Error) => ({ result: "retry", reason: error.message }),
  );
}

/** `GET /v1/health` (no token needed): whether the service answers on `port`. Never throws. */
export function checkHealth(
  service: ServiceInfo,
  timeouts: Timeouts = DEFAULT_TIMEOUTS,
): Promise<boolean> {
  return request(service, "GET", "/v1/health", undefined, timeouts).then(
    (status) => status === 200,
    () => false,
  );
}

function request(
  service: ServiceInfo,
  method: "GET" | "POST",
  route: string,
  body: string | undefined,
  timeouts: Timeouts,
): Promise<number> {
  return new Promise((resolve, reject) => {
    const headers: http.OutgoingHttpHeaders = {
      Host: `127.0.0.1:${service.port}`,
      Connection: "close",
    };
    if (body !== undefined) {
      headers.Authorization = `Bearer ${service.token}`;
      headers["Content-Type"] = "application/json";
      headers["Content-Length"] = Buffer.byteLength(body, "utf8");
    }
    let settled = false;
    const finish = (error: Error | undefined, status?: number) => {
      if (settled) return;
      settled = true;
      clearTimeout(connectTimer);
      clearTimeout(totalTimer);
      if (error) reject(error);
      else resolve(status ?? 0);
    };
    const req = http.request({
      host: "127.0.0.1",
      port: service.port,
      method,
      path: route,
      headers,
      agent: false,
    });
    const connectTimer = setTimeout(() => {
      finish(new Error("Monarch is not running"));
      req.destroy();
    }, timeouts.connectMs);
    const totalTimer = setTimeout(() => {
      finish(new Error("Monarch did not answer in time"));
      req.destroy();
    }, timeouts.totalMs);
    req.on("socket", (socket) => {
      socket.once("connect", () => clearTimeout(connectTimer));
    });
    req.on("response", (res) => {
      let received = 0;
      res.on("data", (chunk: Buffer) => {
        received += chunk.length;
        if (received > MAX_RESPONSE_BYTES) res.destroy();
      });
      res.on("close", () => finish(undefined, res.statusCode));
      res.on("error", () => finish(undefined, res.statusCode));
    });
    req.on("error", (error: NodeJS.ErrnoException) => {
      finish(
        new Error(
          error.code === "ECONNREFUSED"
            ? "Monarch is not running"
            : `connection failed (${error.code ?? "error"})`,
        ),
      );
    });
    req.end(body);
  });
}
