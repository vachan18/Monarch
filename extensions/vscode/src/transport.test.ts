import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import * as http from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { afterEach, describe, expect, it } from "vitest";

import {
  checkHealth,
  classifyStatus,
  monarchDataDir,
  parseServiceFile,
  postEvent,
  readServiceFile,
} from "./transport";

const TOKEN = "ab".repeat(32);

interface Received {
  method: string | undefined;
  url: string | undefined;
  headers: http.IncomingHttpHeaders;
  body: string;
}

const servers: http.Server[] = [];
afterEach(async () => {
  await Promise.all(servers.splice(0).map((s) => new Promise((r) => s.close(r))));
});

async function server(
  handler: (req: Received, res: http.ServerResponse) => void,
): Promise<{ port: number; received: Received[] }> {
  const received: Received[] = [];
  const srv = http.createServer((req, res) => {
    let body = "";
    req.on("data", (c: Buffer) => (body += c.toString()));
    req.on("end", () => {
      const entry = { method: req.method, url: req.url, headers: req.headers, body };
      received.push(entry);
      handler(entry, res);
    });
  });
  servers.push(srv);
  await new Promise<void>((r) => srv.listen(0, "127.0.0.1", r));
  return { port: (srv.address() as AddressInfo).port, received };
}

/** A port with nothing listening. */
async function closedPort(): Promise<number> {
  const srv = http.createServer();
  await new Promise<void>((r) => srv.listen(0, "127.0.0.1", r));
  const { port } = srv.address() as AddressInfo;
  await new Promise((r) => srv.close(r));
  return port;
}

describe("postEvent", () => {
  it("posts with the bearer token and loopback Host header", async () => {
    const { port, received } = await server((_req, res) => {
      res.writeHead(202, { "Content-Type": "application/json" });
      res.end('{"status":"accepted","seq":1}');
    });
    const delivery = await postEvent({ port, token: TOKEN }, '{"a":1}');
    expect(delivery).toEqual({ result: "delivered" });
    const [req] = received;
    expect(req?.method).toBe("POST");
    expect(req?.url).toBe("/v1/events");
    expect(req?.headers.authorization).toBe(`Bearer ${TOKEN}`);
    expect(req?.headers.host).toBe(`127.0.0.1:${port}`);
    expect(req?.headers["content-type"]).toBe("application/json");
    expect(req?.body).toBe('{"a":1}');
  });

  it("asks to retry when Monarch is not running", async () => {
    const delivery = await postEvent({ port: await closedPort(), token: TOKEN }, "{}");
    expect(delivery).toMatchObject({ result: "retry" });
  });

  it("gives up on a hung service after the total timeout", async () => {
    const { port } = await server(() => {
      /* never answers */
    });
    const started = Date.now();
    const delivery = await postEvent({ port, token: TOKEN }, "{}", {
      connectMs: 500,
      totalMs: 300,
    });
    expect(delivery).toEqual({ result: "retry", reason: "Monarch did not answer in time" });
    expect(Date.now() - started).toBeLessThan(2000);
  });

  it("classifies statuses like the hook runtime", () => {
    expect(classifyStatus(200)).toEqual({ result: "delivered" });
    expect(classifyStatus(202)).toEqual({ result: "delivered" });
    for (const s of [400, 403, 413, 415, 422]) {
      expect(classifyStatus(s)).toEqual({ result: "rejected", status: s });
    }
    expect(classifyStatus(401)).toMatchObject({ result: "retry", unauthorized: true });
    expect(classifyStatus(503)).toMatchObject({ result: "retry" });
    expect(classifyStatus(500)).toMatchObject({ result: "retry" });
  });
});

describe("checkHealth", () => {
  it("is true only when /v1/health answers 200, without sending the token", async () => {
    const { port, received } = await server((_req, res) => {
      res.writeHead(200);
      res.end('{"status":"ok","schemaVersion":2}');
    });
    expect(await checkHealth({ port, token: TOKEN })).toBe(true);
    expect(received[0]?.url).toBe("/v1/health");
    expect(received[0]?.headers.authorization).toBeUndefined();
    expect(await checkHealth({ port: await closedPort(), token: TOKEN })).toBe(false);
  });
});

describe("service file", () => {
  const dirs: string[] = [];
  afterEach(() => dirs.splice(0).forEach((d) => rmSync(d, { recursive: true, force: true })));

  it("reads a valid file and reports missing or invalid ones", async () => {
    const dir = mkdtempSync(join(tmpdir(), "monarch-vsc-"));
    dirs.push(dir);
    expect(await readServiceFile(dir)).toEqual({ status: "missing" });
    writeFileSync(
      join(dir, "event-service.json"),
      `\uFEFF${JSON.stringify({ version: 1, schemaVersion: 2, host: "127.0.0.1", port: 47821, token: TOKEN })}`,
    );
    expect(await readServiceFile(dir)).toEqual({
      status: "found",
      service: { port: 47821, token: TOKEN },
    });
    expect(parseServiceFile("{")).toMatchObject({ status: "unreadable" });
    expect(parseServiceFile('{"port":1,"token":"short"}')).toMatchObject({ status: "unreadable" });
    expect(parseServiceFile(`{"port":70000,"token":"${TOKEN}"}`)).toMatchObject({
      status: "unreadable",
    });
    expect(parseServiceFile("null")).toMatchObject({ status: "unreadable" });
  });

  it("locates the data directory per platform", () => {
    expect(
      monarchDataDir(
        undefined,
        { APPDATA: "C:\\Users\\me\\AppData\\Roaming" },
        "win32",
        "C:\\Users\\me",
      ),
    ).toBe("C:\\Users\\me\\AppData\\Roaming\\com.monarch.desktop");
    expect(monarchDataDir(undefined, {}, "darwin", "/Users/me")).toBe(
      "/Users/me/Library/Application Support/com.monarch.desktop",
    );
    expect(monarchDataDir(undefined, {}, "linux", "/home/me")).toBe(
      "/home/me/.local/share/com.monarch.desktop",
    );
    expect(monarchDataDir(undefined, { XDG_DATA_HOME: "/x" }, "linux", "/home/me")).toBe(
      "/x/com.monarch.desktop",
    );
    expect(monarchDataDir("  ", { MONARCH_DATA_DIR: "/env" }, "linux", "/h")).toBe("/env");
    expect(monarchDataDir("/setting", { MONARCH_DATA_DIR: "/env" }, "linux", "/h")).toBe(
      "/setting",
    );
  });
});
