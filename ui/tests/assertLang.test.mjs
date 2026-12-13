// Tests for src/assertLang.ts (test conditions as Hurl-style text). Run: npm test (in ui/).
// Bundles the module with esbuild (comes with Vite), so no test framework is needed.
import { build } from "esbuild";
import { fileURLToPath } from "node:url";

const out = await build({
  entryPoints: [fileURLToPath(new URL("../src/assertLang.ts", import.meta.url))],
  bundle: true,
  format: "esm",
  write: false,
  logLevel: "error",
});
const { formatConditions: f, parseConditions: p } = await import(
  "data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64")
);

let fails = 0;
const eq = (a, b, m) => { const A = JSON.stringify(a), B = JSON.stringify(b); if (A !== B) { fails++; console.error("FAIL", m, "\n got ", A, "\n want", B); } };
const strip = (x) => JSON.parse(JSON.stringify(x, (k, v) => (k === "_id" ? undefined : v)));

// Round trip of every condition type, nested groups, tricky strings
const model = { type: "all", items: [
  { type: "status", op: "eq", value: "200" },
  { type: "status", op: "lt", value: "4xx" },
  { type: "fault", expected: false },
  { type: "time", op: "lt", ms: 1000 },
  { type: "element", path: "GetCustomerResponse/Customer/Id", op: "eq", value: "${customerId}" },
  { type: "element", path: "//Email", op: "exists", value: "" },
  { type: "element", path: "Items/Item[2]", op: "not-exists", value: "" },
  { type: "element", path: "//Name", op: "matches", value: "^A.*\\d+$" },
  { type: "element", path: "//Q", op: "eq", value: 'say "hi"\\ok\nline2\t#x' },
  { type: "element", path: "//Empty", op: "eq", value: "" },
  { type: "header", name: "Content-Type", op: "contains", value: "xml" },
  { type: "body", op: "not-contains", value: "Exception" },
  { type: "any", items: [
    { type: "element", path: "//Code", op: "eq", value: "00" },
    { type: "all", items: [ { type: "element", path: "//Code", op: "ne", value: "01" }, { type: "fault", expected: true } ] },
  ]},
]};
const text = f(model);

const back = p(text);
eq(back.errors, [], "roundtrip errors");
eq(back.value, model, "roundtrip");
// top-level any
const anyTop = { type: "any", items: [ { type: "status", op: "eq", value: "200" }, { type: "status", op: "eq", value: "201" } ] };
eq(p(f(anyTop)).value, anyTop, "top any");
eq(f({ type: "all", items: [] }), "", "empty");
eq(p("").value, { type: "all", items: [] }, "empty parse");

// Pasted Hurl
const hurl = `HTTP 200
[Asserts]
header "Content-Type" contains "text/xml"
xpath "string(//AddResult)" == "36"   # comment
xpath "//soap:Fault" not exists
duration < 2000
body startsWith "<?xml"
xpath "//Token" == "{{token}}"
xpath "//N" == 5
status != 500
body matches /a\\/b/
`;
const h = p(hurl);
eq(h.errors, [], "hurl errors");
eq(h.value.items, [
  { type: "status", op: "eq", value: "200" },
  { type: "header", name: "Content-Type", op: "contains", value: "text/xml" },
  { type: "element", path: "//AddResult", op: "eq", value: "36" },
  { type: "fault", expected: false },
  { type: "time", op: "lt", ms: 2000 },
  { type: "body", op: "matches", value: "^<\\?xml" },
  { type: "element", path: "//Token", op: "eq", value: "${token}" },
  { type: "element", path: "//N", op: "eq", value: "5" },
  { type: "status", op: "ne", value: "500" },
  { type: "body", op: "matches", value: "a/b" },
], "hurl");

// Errors with line numbers
const bad = p(`status == 200
jsonpath "$.x" == 1
xpath //x == "a"
status === 2
body contains
duration < abc
any {
  status == 200
xpath "x" == hello
body not matches "x"
}
}
status == 200 extra`);
eq(bad.value, null, "bad value null");
eq(bad.errors.map((e) => [e.line, e.key]), [[2,"unsupportedQuery"],[3,"needQuoted"],[4,"unknownPredicate"],[5,"missingValue"],[6,"needNumber"],[9,"quoteValue"],[10,"cannotNegate"],[12,"unexpectedClose"],[13,"trailing"]], "errors");
eq(p("any {\n status == 1").errors.map((e) => [e.line, e.key]), [[1, "unclosedGroup"]], "unclosed");
eq(p('body == "abc').errors.map((e) => e.key), ["unclosedString"], "unclosed string");
console.log(fails ? `${fails} FAILED` : "ALL PASSED");
if (fails) process.exit(1);
