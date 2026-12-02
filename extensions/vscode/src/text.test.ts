import { describe, expect, it } from "vitest";

import { commandName, detail, fileName, REDACTED, Redactor, truncateChars } from "./text";

const redact = (text: string) => new Redactor().redact(text);

describe("Redactor (mirrors monarch-hook-runtime)", () => {
  it("leaves ordinary text alone", () => {
    for (const text of [
      "Run test suite",
      "Editing settings.rs",
      "Key points: none",
      "https://example.com/path?q=1",
      "C:\\projects\\demo\\src\\components\\charts\\StackedBarChart.tsx",
      "author: someone",
      "npm: build",
    ]) {
      expect(redact(text)).toBe(text);
    }
  });

  it("redacts sensitive pairs, bearer credentials and URL user info", () => {
    expect(redact("curl api_key=abc123def456 now")).toBe(`curl api_key=${REDACTED} now`);
    expect(redact("set PASSWORD:hunter22")).toBe(`set PASSWORD:${REDACTED}`);
    expect(redact("--auth-token=xyzzy12345")).toBe(`--auth-token=${REDACTED}`);
    expect(redact("Authorization: Bearer abc.def")).toBe(`Authorization: Bearer ${REDACTED}`);
    expect(redact("clone https://user:pw@github.com/org/repo")).toBe(
      `clone https://${REDACTED}@github.com/org/repo`,
    );
  });

  it("redacts known token formats", () => {
    // Assembled at runtime so secret scanners do not flag the source.
    const jwt = ["eyJ", "hbGciOiJub25lIn0", ".", "eyJ", "zdWIiOiIxIn0", ".", "AAAA"].join("");
    for (const sample of [
      "sk-ant-api03-AAAAAAAAAAAAAAAAAAAA",
      "ghp_AAAAAAAAAAAAAAAAAAAAAAAA",
      "github_pat_11AAAAAAAAAAAAAAAAAA",
      "glpat-AAAAAAAAAAAAAAAAAAAA",
      "xoxb-1234-abcdefgh",
      "AKIAIOSFODNN7EXAMPLE",
      "AIzaSyAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
      jwt,
      "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0",
    ]) {
      expect(redact(`use "${sample}" here`)).toBe(`use "${REDACTED}" here`);
    }
  });

  it("redacts private keys and sensitive environment values", () => {
    expect(redact("write -----BEGIN RSA PRIVATE KEY----- MIIE...")).toBe(`write ${REDACTED}`);
    const redactor = new Redactor([
      ["ANTHROPIC_API_KEY", "plain-looking-value"],
      ["MY_TOKEN", "short"],
      ["PATH", "C:\\Windows\\System32"],
    ]);
    expect(redactor.redact("export plain-looking-value now")).toBe(`export ${REDACTED} now`);
    expect(redactor.redact("short C:\\Windows\\System32")).toBe("short C:\\Windows\\System32");
  });

  it("keeps whitespace layout", () => {
    expect(redact("  a\tb  ")).toBe("  a\tb  ");
    expect(redact("")).toBe("");
  });
});

describe("text helpers", () => {
  it("detail flattens, redacts and bounds", () => {
    const out = detail(`Call API with\ntoken=abcdef123456 ${"x".repeat(500)}`, new Redactor());
    expect(out?.startsWith(`Call API with token=${REDACTED} x`)).toBe(true);
    expect(out?.endsWith("…")).toBe(true);
    expect([...(out ?? "")].length).toBe(120);
    expect(detail(" \n\t ", new Redactor())).toBeUndefined();
    expect(detail(undefined, new Redactor())).toBeUndefined();
    expect(detail("a\u001b[31mred", new Redactor())).toBe("a [31mred");
  });

  it("truncates by characters and bytes", () => {
    expect(truncateChars("héllo", 3)).toBe("hé…");
    const wide = "€".repeat(1000);
    expect(Buffer.byteLength(truncateChars(wide, 1000))).toBeLessThanOrEqual(1024);
  });

  it("fileName", () => {
    expect(fileName("C:\\a\\b.rs")).toBe("b.rs");
    expect(fileName("/a/b/")).toBeUndefined();
  });

  it("commandName keeps only a plain program name", () => {
    const r = new Redactor();
    expect(commandName("npm run build -- --token=abc", r)).toBe("npm");
    expect(commandName('"C:\\Program Files\\nodejs\\node.exe" script.js', r)).toBe("node");
    expect(commandName("'unterminated quote", r)).toBeUndefined();
    expect(commandName("C:\\tools\\cargo.exe test", r)).toBe("cargo");
    expect(commandName("./scripts/deploy.sh prod", r)).toBe("deploy.sh");
    expect(commandName("   ", r)).toBeUndefined();
    expect(commandName("API_KEY=abc123 node x.js", r)).toBeUndefined();
    expect(commandName("ghp_AAAAAAAAAAAAAAAAAAAAAAAA", r)).toBeUndefined();
    expect(commandName("$(curl evil)", r)).toBeUndefined();
  });
});
