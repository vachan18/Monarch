/**
 * Bounded, redacted single-line text for event summaries.
 *
 * A TypeScript port of `crates/monarch-hook-runtime/src/redact.rs` and `text.rs`, so every
 * connector hides the same secrets. Redaction is deliberately aggressive: a hidden commit hash
 * is a better failure than a leaked key.
 */

export const REDACTED = "[REDACTED]";

/** Summaries are short labels for the timeline and widget. */
export const MAX_SUMMARY_CHARS = 160;
/** Free-text parts inside a summary (a task name, a terminal name) are shorter still. */
export const MAX_DETAIL_CHARS = 120;
/** Schema limit for `summary`, in UTF-8 bytes. */
const MAX_SUMMARY_BYTES = 1024;

const SENSITIVE_ENV_NAME_PARTS = [
  "KEY",
  "TOKEN",
  "SECRET",
  "PASSWORD",
  "PASSWD",
  "CREDENTIAL",
  "AUTH",
  "PRIVATE",
  "COOKIE",
];
const MIN_ENV_SECRET_LEN = 8;

const SENSITIVE_KEY_PARTS = [
  "password",
  "passwd",
  "pwd",
  "secret",
  "token",
  "apikey",
  "api_key",
  "api-key",
  "access_key",
  "auth",
  "credential",
  "private_key",
];

const TOKEN_PREFIXES: ReadonlyArray<readonly [string, number]> = [
  ["sk-", 20],
  ["sk_live_", 16],
  ["sk_test_", 16],
  ["rk_live_", 16],
  ["ghp_", 20],
  ["gho_", 20],
  ["ghu_", 20],
  ["ghs_", 20],
  ["ghr_", 20],
  ["github_pat_", 20],
  ["glpat-", 20],
  ["xoxb-", 15],
  ["xoxp-", 15],
  ["AIza", 30],
];
const MIN_OPAQUE_TOKEN_LEN = 32;

/** Redacts secrets from short texts. Holds the sensitive environment values to look for. */
export class Redactor {
  /** Longest first, so a value containing another is replaced whole. */
  private readonly envSecrets: readonly string[];

  constructor(vars: Iterable<readonly [string, string | undefined]> = []) {
    const secrets = new Set<string>();
    for (const [name, value] of vars) {
      const upper = name.toUpperCase();
      if (
        value !== undefined &&
        value.length >= MIN_ENV_SECRET_LEN &&
        SENSITIVE_ENV_NAME_PARTS.some((part) => upper.includes(part))
      ) {
        secrets.add(value);
      }
    }
    this.envSecrets = [...secrets].sort((a, b) => b.length - a.length);
  }

  /** Collects sensitive values from the extension host's environment. */
  static fromProcessEnv(): Redactor {
    return new Redactor(Object.entries(process.env));
  }

  redact(text: string): string {
    const pem = text.indexOf("-----BEGIN");
    let out = pem >= 0 ? `${text.slice(0, pem)}${REDACTED}` : text;
    for (const secret of this.envSecrets) {
      if (out.includes(secret)) out = out.split(secret).join(REDACTED);
    }
    return redactTokens(out);
  }
}

function redactTokens(text: string): string {
  let redactNext = false;
  // Split keeps the whitespace runs at odd indexes, so the layout survives.
  return text
    .split(/(\s+)/)
    .map((part, index) => {
      if (index % 2 === 1 || part === "") return part;
      if (redactNext) {
        redactNext = false;
        return REDACTED;
      }
      const bare = trimPunctuation(part).toLowerCase();
      if (bare === "bearer" || bare === "basic") {
        redactNext = true;
        return part;
      }
      return redactToken(part);
    })
    .join("");
}

function trimPunctuation(token: string): string {
  return token.replace(/^["'`,;()[\]]+|["'`,;()[\]]+$/g, "");
}

function redactToken(token: string): string {
  const separator = token.search(/[=:]/);
  if (separator >= 0) {
    const key = trimPunctuation(token.slice(0, separator)).toLowerCase();
    const value = token.slice(separator + 1);
    if (!value.startsWith("//") && value !== "" && isSensitiveKey(key)) {
      return `${token.slice(0, separator + 1)}${REDACTED}`;
    }
  }
  const url = redactUrlUserinfo(token);
  if (url !== undefined) return url;
  const bare = trimPunctuation(token);
  if (bare !== "" && (isKnownToken(bare) || isJwt(bare) || isOpaqueToken(bare))) {
    return token.split(bare).join(REDACTED);
  }
  return token;
}

function isSensitiveKey(key: string): boolean {
  return (
    key.length > 0 &&
    key.length <= 64 &&
    /^[a-z0-9_.-]+$/.test(key) &&
    SENSITIVE_KEY_PARTS.some((part) => key.includes(part))
  );
}

function redactUrlUserinfo(token: string): string | undefined {
  const schemeAt = token.indexOf("://");
  if (schemeAt < 0) return undefined;
  const start = schemeAt + 3;
  const rest = token.slice(start);
  const authorityLength = rest.search(/[/?#]/);
  const authority = authorityLength < 0 ? rest : rest.slice(0, authorityLength);
  const at = authority.lastIndexOf("@");
  if (at < 0) return undefined;
  return `${token.slice(0, start)}${REDACTED}${token.slice(start + at)}`;
}

function isKnownToken(token: string): boolean {
  const prefixed = TOKEN_PREFIXES.some(
    ([prefix, minLength]) => token.startsWith(prefix) && token.length >= minLength,
  );
  const aws = token.length === 20 && /^(AKIA|ASIA)[A-Z0-9]{16}$/.test(token);
  return prefixed || aws;
}

function isJwt(token: string): boolean {
  return token.startsWith("eyJ") && token.split(".").length === 3 && token.length >= 20;
}

function isOpaqueToken(token: string): boolean {
  return (
    token.length >= MIN_OPAQUE_TOKEN_LEN &&
    /^[A-Za-z0-9_\-+=]+$/.test(token) &&
    /[0-9]/.test(token) &&
    /[A-Za-z]/.test(token)
  );
}

function utf8Length(text: string): number {
  return Buffer.byteLength(text, "utf8");
}

/** Truncates to `max` characters (and the schema's byte limit), ending with `…`. */
export function truncateChars(text: string, max: number): string {
  const chars = [...text];
  if (chars.length <= max && utf8Length(text) <= MAX_SUMMARY_BYTES) return text;
  let out = "";
  for (const char of chars.slice(0, Math.max(0, max - 1))) {
    if (utf8Length(out + char + "…") > MAX_SUMMARY_BYTES) break;
    out += char;
  }
  return `${out}…`;
}

/** Redacted, single-line free text of at most {@link MAX_DETAIL_CHARS}; `undefined` if empty. */
export function detail(text: string | undefined, redactor: Redactor): string | undefined {
  if (text === undefined) return undefined;
  // Control characters (newlines, escape sequences) never reach a summary.
  // eslint-disable-next-line no-control-regex
  const flat = text.replace(/[\u0000-\u001f\u007f-\u009f]/g, " ").trim();
  const collapsed = redactor.redact(flat).split(/\s+/).filter(Boolean).join(" ");
  return collapsed === "" ? undefined : truncateChars(collapsed, MAX_DETAIL_CHARS);
}

/** The last component of a Windows or Unix path. */
export function fileName(path: string): string | undefined {
  const name = path.split(/[\\/]/).pop()?.trim();
  return name === undefined || name === "" ? undefined : name;
}

/**
 * The program a command line starts (`npm`, `cargo`, `git`), or `undefined` when the first word
 * is not a plain program name. Arguments are never kept: they are where secrets appear.
 */
export function commandName(commandLine: string, redactor: Redactor): string | undefined {
  const line = commandLine.trim();
  // A quoted program path may contain spaces: `"C:\Program Files\nodejs\node.exe" x.js`.
  const quoted = /^(["'])(.*?)\1/.exec(line);
  const first = quoted ? quoted[2] : line.split(/\s+/)[0];
  if (first === undefined || first === "") return undefined;
  const name = fileName(first)?.replace(/\.(exe|cmd|bat|ps1)$/i, "");
  if (name === undefined || name.length > 40 || !/^[A-Za-z0-9][A-Za-z0-9._+-]*$/.test(name)) {
    return undefined;
  }
  // A single word can still be a pasted token.
  return redactor.redact(name) === name ? name : undefined;
}
