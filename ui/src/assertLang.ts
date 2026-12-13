// Test conditions as text, in Hurl's assert syntax (https://hurl.dev/docs/asserting-response.html):
//
//   status == 200
//   xpath "//Fault" not exists          (SOAP Fault must not be present)
//   duration < 1000
//   xpath "GetCustomerResponse/Customer/Id" == "${customerId}"
//   header "Content-Type" contains "xml"
//   body not contains "Exception"
//   any {                               (extension: OR / AND groups, may nest)
//     xpath "//Code" == "00"
//     xpath "//Code" == "01"
//   }
//
// Differences from Hurl: `any { }` / `all { }` groups; xpath accepts this app's short,
// namespace-agnostic paths; `{{name}}` is read as `${name}`. Hurl's `HTTP 200` line and the
// `[Asserts]` header are accepted so a Hurl asserts section can be pasted as it is.

import type { Assertion, GroupAssertion, Op } from "./types";

export interface LangError {
  line: number;
  /** i18n key under "tests.lang.err". */
  key: string;
  params?: Record<string, string>;
}

// ---------------------------------------------------------------------------------------
// Formatting

const OP_TEXT: Record<Op, string> = {
  eq: "==",
  ne: "!=",
  lt: "<",
  le: "<=",
  gt: ">",
  ge: ">=",
  contains: "contains",
  "not-contains": "not contains",
  matches: "matches",
  exists: "exists",
  "not-exists": "not exists",
};

const FAULT_PATH = "//Fault";

export function quote(s: string): string {
  return `"${s.replace(/\\/g, "\\\\").replace(/"/g, '\\"').replace(/\n/g, "\\n").replace(/\r/g, "\\r").replace(/\t/g, "\\t")}"`;
}

const noValue = (op: Op) => op === "exists" || op === "not-exists";
const predicate = (op: Op, value: string, bare: boolean) =>
  noValue(op) ? OP_TEXT[op] : `${OP_TEXT[op]} ${bare && /^-?\d+$/.test(value) ? value : quote(value)}`;

function line(a: Assertion, indent: string): string[] {
  switch (a.type) {
    case "all":
    case "any":
      return [`${indent}${a.type} {`, ...a.items.flatMap((i) => line(i, indent + "  ")), `${indent}}`];
    case "status":
      return [`${indent}status ${predicate(a.op, a.value, true)}`];
    case "element":
      return [`${indent}xpath ${quote(a.path)} ${predicate(a.op, a.value, false)}`];
    case "fault":
      return [`${indent}xpath ${quote(FAULT_PATH)} ${a.expected ? "exists" : "not exists"}`];
    case "time":
      return [`${indent}duration ${predicate(a.op, String(a.ms), true)}`];
    case "body":
      return [`${indent}body ${predicate(a.op, a.value, false)}`];
    case "header":
      return [`${indent}header ${quote(a.name)} ${predicate(a.op, a.value, false)}`];
  }
}

/** The conditions of a test case as text. A top-level "any" becomes an `any { }` block. */
export function formatConditions(g: GroupAssertion): string {
  const lines = g.type === "any" ? line(g, "") : g.items.flatMap((i) => line(i, ""));
  return lines.length ? lines.join("\n") + "\n" : "";
}

// ---------------------------------------------------------------------------------------
// Parsing

type Token = { kind: "word" | "string" | "regex" | "open" | "close"; text: string };

class LineError extends Error {
  constructor(
    public key: string,
    public params?: Record<string, string>,
  ) {
    super(key);
  }
}

/** Hurl templates `{{name}}` become this app's `${name}`. */
const templ = (s: string) => s.replace(/\{\{\s*([^{}\s]+)\s*\}\}/g, "${$1}");

function tokenize(src: string): Token[] {
  const out: Token[] = [];
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    if (ch === " " || ch === "\t") {
      i++;
    } else if (ch === "#") {
      break;
    } else if (ch === "{" && src[i + 1] !== "{") {
      out.push({ kind: "open", text: "{" });
      i++;
    } else if (ch === "}") {
      out.push({ kind: "close", text: "}" });
      i++;
    } else if (ch === '"') {
      let s = "";
      i++;
      for (;;) {
        if (i >= src.length) throw new LineError("unclosedString");
        const c = src[i];
        if (c === '"') {
          i++;
          break;
        }
        if (c === "\\") {
          const n = src[i + 1];
          const map: Record<string, string> = { n: "\n", r: "\r", t: "\t", '"': '"', "\\": "\\", "#": "#" };
          if (n === "u" && src[i + 2] === "{") {
            const end = src.indexOf("}", i + 3);
            const cp = end > 0 ? parseInt(src.slice(i + 3, end), 16) : NaN;
            if (Number.isNaN(cp)) throw new LineError("badEscape");
            s += String.fromCodePoint(cp);
            i = end + 1;
            continue;
          }
          if (!(n in map)) throw new LineError("badEscape");
          s += map[n];
          i += 2;
          continue;
        }
        s += c;
        i++;
      }
      out.push({ kind: "string", text: s });
    } else if (ch === "/" && out.length > 0 && out[out.length - 1].text === "matches") {
      // Hurl regex literal: /pattern/ with \/ for a slash.
      let s = "";
      i++;
      for (;;) {
        if (i >= src.length) throw new LineError("unclosedRegex");
        const c = src[i];
        if (c === "/") {
          i++;
          break;
        }
        if (c === "\\" && src[i + 1] === "/") {
          s += "/";
          i += 2;
          continue;
        }
        s += c;
        i++;
      }
      out.push({ kind: "regex", text: s });
    } else {
      let j = i;
      // A bare word runs to the next space; `{{x}}` and `${x}` stay inside it.
      while (j < src.length && src[j] !== " " && src[j] !== "\t" && !(src[j] === "{" && src[j + 1] !== "{" && src[j - 1] !== "$" && src[j - 1] !== "{")) j++;
      out.push({ kind: "word", text: src.slice(i, j) });
      i = j;
    }
  }
  return out;
}

const HURL_QUERIES = ["jsonpath", "regex", "variable", "cookie", "bytes", "sha256", "md5", "url", "certificate", "ip", "redirects", "version", "rawbody"];
const COMPARE: Record<string, Op> = { "==": "eq", "!=": "ne", "<": "lt", "<=": "le", ">": "gt", ">=": "ge" };
const NEGATE: Partial<Record<Op, Op>> = { eq: "ne", ne: "eq", lt: "ge", ge: "lt", gt: "le", le: "gt", contains: "not-contains", exists: "not-exists" };
const escapeRegex = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Parses `[not] predicate [value]` from `tokens`; returns op and value. */
function parsePredicate(tokens: Token[], numeric: boolean): { op: Op; value: string } {
  let k = 0;
  const take = () => tokens[k++];
  let negate = false;
  let word = take();
  if (!word) throw new LineError("missingPredicate");
  if (word.kind === "word" && word.text === "not") {
    negate = true;
    word = take();
    if (!word) throw new LineError("missingPredicate");
  }
  if (word.kind !== "word") throw new LineError("missingPredicate");
  let op: Op;
  // startsWith / endsWith have no own condition type: they become a regex.
  let transform: ((v: string) => string) | null = null;
  const name = word.text;
  if (name in COMPARE) op = COMPARE[name];
  else if (name === "contains" || name === "includes") op = "contains";
  else if (name === "matches") op = "matches";
  else if (name === "exists") op = "exists";
  else if (name === "startsWith") {
    op = "matches";
    transform = (v) => `^${escapeRegex(v)}`;
  } else if (name === "endsWith") {
    op = "matches";
    transform = (v) => `${escapeRegex(v)}$`;
  } else throw new LineError("unknownPredicate", { name });
  if (negate) {
    const n = NEGATE[op];
    if (!n || transform) throw new LineError("cannotNegate", { name });
    op = n;
  }
  let value = "";
  if (!noValue(op)) {
    const v = take();
    if (!v || v.kind === "open" || v.kind === "close") throw new LineError("missingValue", { name });
    if (numeric && v.kind === "word" && !/^(\d+|\$\{[^}]+\}|\{\{[^}]+\}\})$/.test(v.text)) throw new LineError("needNumber", { value: v.text });
    if (v.kind === "word" && !/^(-?\d+(\.\d+)?|true|false|null|\$\{[^}]+\}|\{\{[^}]+\}\})$/.test(v.text)) {
      throw new LineError("quoteValue", { value: v.text });
    }
    value = templ(v.text);
    if (transform) value = transform(value);
    if (numeric && !/^\d+$/.test(value) && !/^\$\{[^}]+\}$/.test(value)) throw new LineError("needNumber", { value });
  }
  if (k < tokens.length) throw new LineError("trailing", { text: tokens.slice(k).map((t) => t.text).join(" ") });
  return { op, value };
}

function parseLine(tokens: Token[]): Assertion {
  const [head, ...rest] = tokens;
  const q = head.text;
  if (head.kind === "word" && /^HTTP(\/[\d.]+)?$/.test(q)) {
    const code = rest[0];
    if (!code) throw new LineError("missingValue", { name: q });
    if (code.text === "*") return { type: "all", items: [] };
    if (!/^\d+$/.test(code.text) || rest.length > 1) throw new LineError("needNumber", { value: code.text });
    return { type: "status", op: "eq", value: code.text };
  }
  if (head.kind !== "word") throw new LineError("unknownQuery", { name: q });
  switch (q) {
    case "status": {
      const { op, value } = parsePredicate(rest, false);
      return { type: "status", op, value };
    }
    case "duration": {
      const { op, value } = parsePredicate(rest, true);
      if (op === "exists" || op === "not-exists" || op === "contains" || op === "not-contains" || op === "matches") throw new LineError("durationOp");
      if (!/^\d+$/.test(value)) throw new LineError("needNumber", { value });
      return { type: "time", op, ms: Number(value) };
    }
    case "body": {
      const { op, value } = parsePredicate(rest, false);
      return { type: "body", op, value };
    }
    case "header":
    case "xpath": {
      const arg = rest[0];
      if (!arg || arg.kind !== "string") throw new LineError("needQuoted", { name: q });
      if (rest[1]?.kind === "word" && rest[1].text === "|") throw new LineError("filters");
      const { op, value } = parsePredicate(rest.slice(1), false);
      if (q === "header") return { type: "header", name: templ(arg.text), op, value };
      // Hurl users often write string(//x); the app compares the element's text anyway.
      let path = templ(arg.text.trim());
      const wrapped = path.match(/^(?:string|normalize-space)\((.*)\)$/);
      if (wrapped) path = wrapped[1].trim();
      if (/^(\/\/)?([\w-]+:)?Fault$/.test(path) && (op === "exists" || op === "not-exists")) return { type: "fault", expected: op === "exists" };
      return { type: "element", path, op, value };
    }
    default:
      if (HURL_QUERIES.includes(q)) throw new LineError("unsupportedQuery", { name: q });
      throw new LineError("unknownQuery", { name: q });
  }
}

/**
 * Parses conditions written as text. Returns the conditions when there are no errors.
 * A text that is a single `any { }` block becomes a top-level "any".
 */
export function parseConditions(text: string): { value: GroupAssertion | null; errors: LangError[] } {
  const errors: LangError[] = [];
  const root: GroupAssertion = { type: "all", items: [] };
  const stack: { group: GroupAssertion; line: number }[] = [{ group: root, line: 0 }];
  text.split(/\r?\n/).forEach((raw, idx) => {
    const lineNo = idx + 1;
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith("#") || /^\[(Asserts|Captures|Options|QueryStringParams|FormParams)\]$/i.test(trimmed)) return;
    try {
      const tokens = tokenize(raw);
      if (!tokens.length) return;
      const top = stack[stack.length - 1].group;
      if (tokens[0].kind === "close") {
        if (tokens.length > 1) throw new LineError("trailing", { text: tokens.slice(1).map((t) => t.text).join(" ") });
        if (stack.length === 1) throw new LineError("unexpectedClose");
        stack.pop();
        return;
      }
      if (tokens[0].kind === "word" && (tokens[0].text === "any" || tokens[0].text === "all") && tokens[1]?.kind === "open") {
        if (tokens.length > 2) throw new LineError("trailing", { text: tokens.slice(2).map((t) => t.text).join(" ") });
        const group: GroupAssertion = { type: tokens[0].text as "any" | "all", items: [] };
        top.items.push(group);
        stack.push({ group, line: lineNo });
        return;
      }
      const a = parseLine(tokens);
      // `HTTP *` (any status) adds nothing.
      if (a.type === "all" && a.items.length === 0) return;
      top.items.push(a);
    } catch (e) {
      if (e instanceof LineError) errors.push({ line: lineNo, key: e.key, params: e.params });
      else throw e;
    }
  });
  for (const open of stack.slice(1)) errors.push({ line: open.line, key: "unclosedGroup" });
  if (errors.length) return { value: null, errors };
  const only = root.items.length === 1 ? root.items[0] : null;
  return { value: only && only.type === "any" ? only : root, errors };
}
