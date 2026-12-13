import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, testApi, withIds } from "../api";
import { applyRefreshedProject } from "../actions";
import { confirm } from "../dialogs";
import { showDiff } from "./DiffDialog";
import { attempt, findRequest, isDirty, useStore } from "../store";
import { isSuiteDirty, newCase, useSuites, type SuiteTab } from "../suiteStore";
import { openMenu, type MenuItem } from "./ContextMenu";
import { XmlEditor } from "./XmlEditor";
import { ConditionsPanel } from "./ConditionsPanel";
import { ExtractEditor, newExtractor } from "./ExtractEditor";
import { Split } from "./Split";
import { isDark, onThemeChange } from "../theme";
import type { Assertion, AssertionResult, CaseResult, GroupAssertion, Op, TestCase } from "../types";

type Leaf = Exclude<Assertion, GroupAssertion>;
type LeafType = Leaf["type"];

const OPS: Record<LeafType, Op[]> = {
  status: ["eq", "ne", "lt", "le", "gt", "ge"],
  element: ["eq", "ne", "contains", "not-contains", "matches", "exists", "not-exists", "lt", "le", "gt", "ge"],
  fault: [],
  time: ["lt", "le", "gt", "ge"],
  body: ["contains", "not-contains", "matches", "eq"],
  header: ["eq", "ne", "contains", "not-contains", "matches", "exists", "not-exists"],
};

const NO_VALUE: Op[] = ["exists", "not-exists"];

function template(type: LeafType | "all" | "any"): Assertion {
  switch (type) {
    case "status":
      return withIds({ type, op: "eq", value: "200" });
    case "element":
      return withIds({ type, path: "", op: "eq", value: "" });
    case "fault":
      return withIds({ type, expected: false });
    case "time":
      return withIds({ type, op: "lt", ms: 1000 });
    case "body":
      return withIds({ type, op: "contains", value: "" });
    case "header":
      return withIds({ type, name: "", op: "eq", value: "" });
    default:
      return withIds({ type, items: [] });
  }
}

const isGroup = (a: Assertion): a is GroupAssertion => a.type === "all" || a.type === "any";

function useDark() {
  const [dark, setDark] = useState(isDark());
  useEffect(() => {
    const off = onThemeChange(() => setDark(isDark()));
    return () => {
      off();
    };
  }, []);
  return dark;
}

function ResultBadge({ result }: { result?: AssertionResult }) {
  const { t } = useTranslation();
  if (!result) return <span className="cond-result none" />;
  return (
    <span className={`cond-result ${result.passed ? "pass" : "fail"}`} title={result.message ?? ""}>
      {result.passed ? "✓" : "✗"}
      {result.actual != null && (
        <span className="actual">
          {t("tests.actual")}: <code>{result.actual.length > 60 ? `${result.actual.slice(0, 60)}…` : result.actual}</code>
        </span>
      )}
      {result.message && !result.actual && <span className="actual">{result.message}</span>}
    </span>
  );
}

/** One condition: [type] [subject] [operator] [value]  ✓ actual  ⋮ */
function ConditionRow(props: {
  node: Leaf;
  result?: AssertionResult;
  suggestions: string[];
  listId: string;
  onChange: (n: Assertion) => void;
  menu: (e: React.MouseEvent) => void;
  onRemove: () => void;
}) {
  const { t } = useTranslation();
  const { node, onChange } = props;
  const pathRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    // New element conditions start with an empty path: focus it.
    if (node.type === "element" && !node.path) pathRef.current?.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const opSelect = (op: Op) => (
    <select className="cond-op" value={op} onChange={(e) => onChange({ ...node, op: e.target.value as Op } as Leaf)}>
      {OPS[node.type].map((o) => (
        <option key={o} value={o}>
          {t(`tests.op.${o}`)}
        </option>
      ))}
    </select>
  );

  let fields;
  switch (node.type) {
    case "status":
      fields = (
        <>
          {opSelect(node.op)}
          <input className="cond-value narrow" list="status-codes" value={node.value} onChange={(e) => onChange({ ...node, value: e.target.value })} />
        </>
      );
      break;
    case "element":
      fields = (
        <>
          <input
            ref={pathRef}
            className="cond-subject mono"
            list={props.listId}
            placeholder="AddResponse/AddResult"
            title={t("tests.pathHint")}
            value={node.path}
            onChange={(e) => onChange({ ...node, path: e.target.value })}
          />
          {opSelect(node.op)}
          {!NO_VALUE.includes(node.op) && (
            <input className="cond-value" placeholder={t("tests.value")} value={node.value} onChange={(e) => onChange({ ...node, value: e.target.value })} />
          )}
        </>
      );
      break;
    case "fault":
      fields = (
        <select value={node.expected ? "yes" : "no"} onChange={(e) => onChange({ ...node, expected: e.target.value === "yes" })}>
          <option value="no">{t("tests.faultNo")}</option>
          <option value="yes">{t("tests.faultYes")}</option>
        </select>
      );
      break;
    case "time":
      fields = (
        <>
          {opSelect(node.op)}
          <input
            className="cond-value narrow"
            type="number"
            min={0}
            value={node.ms}
            onChange={(e) => onChange({ ...node, ms: Math.max(0, Number(e.target.value) || 0) })}
          />
          <span className="hint">ms</span>
        </>
      );
      break;
    case "body":
      fields = (
        <>
          {opSelect(node.op)}
          <input className="cond-value wide" placeholder={t("tests.text")} value={node.value} onChange={(e) => onChange({ ...node, value: e.target.value })} />
        </>
      );
      break;
    case "header":
      fields = (
        <>
          <input className="cond-subject" placeholder="Content-Type" value={node.name} onChange={(e) => onChange({ ...node, name: e.target.value })} />
          {opSelect(node.op)}
          {!NO_VALUE.includes(node.op) && (
            <input className="cond-value" placeholder={t("tests.value")} value={node.value} onChange={(e) => onChange({ ...node, value: e.target.value })} />
          )}
        </>
      );
      break;
  }

  return (
    <div className={`cond-row ${props.result ? (props.result.passed ? "pass" : "fail") : ""}`}>
      <span className="cond-type">{t(`tests.type.${node.type}`)}</span>
      <div className="cond-fields">{fields}</div>
      <ResultBadge result={props.result} />
      <button className="icon" title={t("tests.more")} onClick={props.menu}>
        ⋮
      </button>
      <button className="icon" title={t("remove")} onClick={props.onRemove}>
        ✕
      </button>
    </div>
  );
}

/** A group of conditions combined with AND (all) or OR (any). Groups can nest. */
function ConditionGroup(props: {
  node: GroupAssertion;
  result?: AssertionResult;
  depth: number;
  suggestions: string[];
  listId: string;
  onChange: (n: GroupAssertion) => void;
  onRemove?: () => void;
  onUnwrap?: () => void;
}) {
  const { t } = useTranslation();
  const { node, onChange } = props;
  const and = node.type === "all";
  const setItem = (i: number, n: Assertion) => onChange({ ...node, items: node.items.map((x, j) => (j === i ? n : x)) });
  const removeItem = (i: number) => onChange({ ...node, items: node.items.filter((_, j) => j !== i) });
  const insert = (i: number, n: Assertion) => onChange({ ...node, items: [...node.items.slice(0, i), n, ...node.items.slice(i)] });
  const move = (i: number, d: number) => {
    const items = [...node.items];
    const j = i + d;
    if (j < 0 || j >= items.length) return;
    [items[i], items[j]] = [items[j], items[i]];
    onChange({ ...node, items });
  };

  const itemMenu = (e: React.MouseEvent, i: number) => {
    const item = node.items[i];
    const items: MenuItem[] = [
      { label: t("tests.duplicate"), action: () => insert(i + 1, withIds(JSON.parse(JSON.stringify(item, (k, v) => (k === "_id" ? undefined : v))))) },
      { label: t("tests.wrap"), action: () => setItem(i, withIds({ type: and ? "any" : "all", items: [item] })) },
      { separator: true, label: "" },
      { label: t("tests.moveUp"), disabled: i === 0, action: () => move(i, -1) },
      { label: t("tests.moveDown"), disabled: i === node.items.length - 1, action: () => move(i, 1) },
    ];
    openMenu(e, items);
  };

  const addMenu = (e: React.MouseEvent) =>
    openMenu(e, [
      { label: t("tests.tpl.status"), action: () => insert(node.items.length, template("status")) },
      { label: t("tests.tpl.element"), action: () => insert(node.items.length, template("element")) },
      { label: t("tests.tpl.fault"), action: () => insert(node.items.length, template("fault")) },
      { label: t("tests.tpl.time"), action: () => insert(node.items.length, template("time")) },
      { label: t("tests.tpl.body"), action: () => insert(node.items.length, template("body")) },
      { label: t("tests.tpl.header"), action: () => insert(node.items.length, template("header")) },
    ]);

  return (
    <div className={`cond-group depth-${Math.min(props.depth, 3)} ${props.result ? (props.result.passed ? "pass" : "fail") : ""}`}>
      <div className="cond-group-head">
        <span>{props.depth === 0 ? t("tests.passWhen") : t("tests.groupWhen")}</span>
        <div className="segmented" role="radiogroup">
          <button className={and ? "active" : ""} onClick={() => onChange({ ...node, type: "all" })} title={t("tests.andHint")}>
            {t("tests.and")}
          </button>
          <button className={!and ? "active" : ""} onClick={() => onChange({ ...node, type: "any" })} title={t("tests.orHint")}>
            {t("tests.or")}
          </button>
        </div>
        <span>{and ? t("tests.allTrue") : t("tests.anyTrue")}</span>
        {props.depth > 0 && <ResultBadge result={props.result} />}
        <span className="grow" />
        {props.onUnwrap && node.items.length === 1 && (
          <button className="small" onClick={props.onUnwrap} title={t("tests.unwrapHint")}>
            {t("tests.unwrap")}
          </button>
        )}
        {props.onRemove && (
          <button className="icon" title={t("tests.removeGroup")} onClick={props.onRemove}>
            ✕
          </button>
        )}
      </div>

      {node.items.length === 0 && <p className="hint cond-empty">{props.depth === 0 ? t("tests.noConditions") : t("tests.emptyGroup")}</p>}

      {node.items.map((item, i) => (
        <div key={item._id ?? i}>
          {i > 0 && <div className={`connector ${and ? "and" : "or"}`}>{and ? t("tests.and") : t("tests.or")}</div>}
          {isGroup(item) ? (
            <ConditionGroup
              node={item}
              result={props.result?.children[i]}
              depth={props.depth + 1}
              suggestions={props.suggestions}
              listId={props.listId}
              onChange={(n) => setItem(i, n)}
              onRemove={() => removeItem(i)}
              onUnwrap={() => setItem(i, item.items[0])}
            />
          ) : (
            <ConditionRow
              node={item}
              result={props.result?.children[i]}
              suggestions={props.suggestions}
              listId={props.listId}
              onChange={(n) => setItem(i, n)}
              onRemove={() => removeItem(i)}
              menu={(e) => itemMenu(e, i)}
            />
          )}
        </div>
      ))}

      <div className="cond-actions">
        <button className="small" onClick={addMenu}>
          + {t("tests.addCondition")} ▾
        </button>
        <button className="small" onClick={() => insert(node.items.length, template(and ? "any" : "all"))} title={t("tests.addGroupHint")}>
          + {and ? t("tests.addOrGroup") : t("tests.addAndGroup")}
        </button>
      </div>
    </div>
  );
}

/** Leaf element paths and their values in a SOAP response, for "add as condition". */
function responseValues(xml: string): { path: string; value: string }[] {
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  if (doc.getElementsByTagName("parsererror").length) return [];
  const body = Array.from(doc.documentElement.children).find((c) => c.localName === "Body");
  if (!body) return [];
  const out: { path: string; value: string }[] = [];
  const walk = (el: Element, prefix: string) => {
    for (const c of Array.from(el.children)) {
      const path = prefix ? `${prefix}/${c.localName}` : c.localName;
      if (c.children.length === 0) {
        if (!out.some((o) => o.path === path)) out.push({ path, value: (c.textContent ?? "").trim() });
      } else walk(c, path);
      if (out.length >= 200) return;
    }
  };
  walk(body, "");
  return out;
}

function CaseResponse({
  result,
  onAdd,
  onExtract,
}: {
  result: CaseResult;
  onAdd: (path: string, value: string) => void;
  onExtract: (path: string) => void;
}) {
  const { t } = useTranslation();
  const dark = useDark();
  const fontSize = useStore((s) => s.settings?.editor_font_size ?? 13);
  const values = useMemo(() => responseValues(result.response_body), [result.response_body]);
  return (
    <Split id="case-response" initial={0.45}>
      <div className="scroll">
        <p className="hint">{t("tests.pickHint")}</p>
        <table className="readonly-table pick-table">
          <tbody>
            {values.map((v) => (
              <tr key={v.path}>
                <th className="mono">{v.path}</th>
                <td className="mono">{v.value}</td>
                <td className="action">
                  <button className="small" title={t("tests.addAsCondition")} onClick={() => onAdd(v.path, v.value)}>
                    + =
                  </button>
                  <button className="small" title={t("extract.assign")} onClick={() => onExtract(v.path)}>
                    → $
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <XmlEditor
        value={result.response_body}
        readOnly
        dark={dark}
        fontSize={fontSize}
        pathActions={[
          { label: t("tests.addAsCondition"), run: (p, v) => onAdd(p, v) },
          { label: t("extract.assign"), run: (p) => onExtract(p) },
        ]}
      />
    </Split>
  );
}

/** The case has its own body and the request changed since it was copied. */
export function isSourceChanged(project: import("../types").Project, c: TestCase): boolean {
  if (c.body == null || c.copied_from == null) return false;
  const r = findRequest(project, { service: c.service, operation: c.operation, name: c.request });
  return !!r && r.body !== c.copied_from;
}

/** Reference (use the request live) vs. a suite-specific copy of its body. */
function CaseBody({ c, setCase }: { c: TestCase; setCase: (patch: Partial<TestCase>) => void }) {
  const { t } = useTranslation();
  const dark = useDark();
  const fontSize = useStore((s) => s.settings?.editor_font_size ?? 13);
  const project = useStore((s) => s.project)!;
  const request = findRequest(project, { service: c.service, operation: c.operation, name: c.request });
  if (!request) return null;
  const custom = c.body != null;
  const sourceChanged = custom && c.copied_from != null && c.copied_from !== request.body;
  const ref = `${c.operation} › ${c.request}`;

  const customize = () => setCase({ body: request.body, copied_from: request.body });
  const backToReference = async () => {
    if (c.body !== request.body && !(await confirm(t("tests.custom.backTitle"), t("tests.custom.backConfirm", { ref }), t("tests.custom.back"), true))) return;
    setCase({ body: null, copied_from: null });
  };
  const writeBack = async () => {
    const tab = useStore.getState().tabs.find((x) => x.service === c.service && x.operation === c.operation && x.name === c.request);
    if (tab && isDirty(tab)) {
      useStore.getState().toast("error", t("tests.custom.requestDirty", { ref }));
      return;
    }
    if (!(await confirm(t("tests.custom.writeBackTitle"), t("tests.custom.writeBackConfirm", { ref }), t("tests.custom.writeBack")))) return;
    const p = await attempt(() => api.saveRequest(c.service, c.operation, { ...request, body: c.body! }));
    if (!p) return;
    applyRefreshedProject(p);
    // The copy and the request are identical now.
    setCase({ copied_from: c.body });
    useStore.getState().toast("success", t("tests.custom.writtenBack", { ref }));
  };

  return (
    <details className={`case-body ${custom ? "custom" : ""}`} open={custom}>
      <summary>
        {t("tests.custom.title")}
        <span className={`mode-badge ${custom ? "custom" : ""}`}>{custom ? `✎ ${t("tests.custom.customBadge")}` : t("tests.custom.referenceBadge")}</span>
        {sourceChanged && <span className="mode-badge warn">⚠ {t("tests.custom.sourceChangedBadge")}</span>}
      </summary>
      {!custom ? (
        <div className="row spread">
          <p className="hint">{t("tests.custom.referenceHint", { ref })}</p>
          <button onClick={customize}>✎ {t("tests.custom.customize")}</button>
        </div>
      ) : (
        <>
          <p className="hint">{t("tests.custom.customHint")}</p>
          {sourceChanged && (
            <div className="banner warn row wrap">
              <span>{t("tests.custom.sourceChanged", { ref })}</span>
              <button
                className="small"
                onClick={() => showDiff(t("tests.custom.sourceDiffTitle"), t("tests.custom.copiedVersion"), c.copied_from!, t("tests.custom.requestNow"), request.body)}
              >
                {t("tests.custom.showSourceChange")}
              </button>
              <button className="small" onClick={() => setCase({ copied_from: request.body })} title={t("tests.custom.acknowledgeHint")}>
                {t("tests.custom.acknowledge")}
              </button>
            </div>
          )}
          <div className="case-body-editor">
            <XmlEditor value={c.body!} onChange={(body) => setCase({ body })} dark={dark} fontSize={fontSize} />
          </div>
          <div className="row wrap">
            <button className="small" onClick={() => showDiff(t("tests.custom.diffTitle"), t("tests.custom.testCopy"), c.body!, ref, request.body)}>
              {t("tests.custom.compare")}
            </button>
            <button className="small" onClick={writeBack} disabled={c.body === request.body}>
              ⤒ {t("tests.custom.writeBack")}
            </button>
            <button className="small danger" onClick={backToReference}>
              ↩ {t("tests.custom.back")}
            </button>
          </div>
        </>
      )}
    </details>
  );
}

function CaseDetail({ tab, index }: { tab: SuiteTab; index: number }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const update = useSuites((s) => s.update);
  const run = useSuites((s) => s.run);
  const c = tab.draft.cases[index];
  const last = tab.results[index];
  const [live, setLive] = useState<AssertionResult | null>(null);
  const dark = useDark();
  const fontSize = useStore((s) => s.settings?.editor_font_size ?? 13);
  const [suggestions, setSuggestions] = useState<string[]>([]);
  const listId = `paths-${tab.key}-${index}`;

  const setCase = (patch: Partial<TestCase>) =>
    update(tab.key, (s) => ({ ...s, cases: s.cases.map((x, i) => (i === index ? { ...x, ...patch } : x)) }));

  const service = project.services.find((s) => s.name === c.service);
  const operation = service?.operation_list.find((o) => o.name === c.operation);
  const requestExists = !!operation?.requests.some((r) => r.name === c.request);

  // Suggestions: the operation's expected response (WSDL) + the last actual response.
  useEffect(() => {
    let alive = true;
    if (!c.service || !c.operation) return;
    testApi
      .responsePaths(c.service, c.operation)
      .then((p) => alive && setSuggestions(p))
      .catch(() => alive && setSuggestions([]));
    return () => {
      alive = false;
    };
  }, [c.service, c.operation]);
  const allSuggestions = useMemo(() => {
    const fromResponse = last ? responseValues(last.response_body).map((v) => v.path) : [];
    return [...new Set([...suggestions, ...fromResponse])];
  }, [suggestions, last]);

  // Live feedback: re-check edited conditions against the last response without re-sending.
  useEffect(() => {
    setLive(null);
    if (!last || last.skipped) return;
    let alive = true;
    const timer = setTimeout(() => {
      testApi
        .evaluate(c.assert, last, c)
        .then((r) => alive && setLive(r))
        .catch(() => {});
    }, 250);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [c.assert, last]);
  const result = live ?? last?.assertion;

  const addFromResponse = (path: string, value: string) =>
    setCase({ assert: { ...c.assert, items: [...c.assert.items, withIds({ type: "element", path, op: "eq", value })] } });
  const extractFromResponse = (path: string) => setCase({ extract: [...c.extract, newExtractor(path)] });

  return (
    <div className="case-detail">
      <div className="case-form">
        <div className="grid2">
          <label>{t("tests.caseName")}</label>
          <div className="row">
            <input className="grow" value={c.name} onChange={(e) => setCase({ name: e.target.value })} />
            <label className="check">
              <input type="checkbox" checked={c.disabled} onChange={(e) => setCase({ disabled: e.target.checked })} />
              {t("tests.disabled")}
            </label>
          </div>
          <label>{t("tests.request")}</label>
          <div className="row wrap">
            <select
              value={c.service}
              onChange={(e) => {
                const s = project.services.find((x) => x.name === e.target.value);
                const o = s?.operation_list[0];
                setCase({ service: e.target.value, operation: o?.name ?? "", request: o?.requests[0]?.name ?? "" });
              }}
            >
              {!service && <option value={c.service}>{c.service || "—"}</option>}
              {project.services.map((s) => (
                <option key={s.name}>{s.name}</option>
              ))}
            </select>
            <span>›</span>
            <select
              value={c.operation}
              onChange={(e) => {
                const o = service?.operation_list.find((x) => x.name === e.target.value);
                setCase({ operation: e.target.value, request: o?.requests[0]?.name ?? "" });
              }}
            >
              {!operation && <option value={c.operation}>{c.operation || "—"}</option>}
              {service?.operation_list.map((o) => (
                <option key={o.name}>{o.name}</option>
              ))}
            </select>
            <span>›</span>
            <select value={c.request} onChange={(e) => setCase({ request: e.target.value })}>
              {!requestExists && <option value={c.request}>{c.request || "—"}</option>}
              {operation?.requests.map((r) => (
                <option key={r.name}>{r.name}</option>
              ))}
            </select>
            <button
              className="link"
              disabled={!requestExists}
              onClick={() => useStore.getState().openTab({ service: c.service, operation: c.operation, name: c.request })}
            >
              {t("tests.openRequest")}
            </button>
          </div>
          {!requestExists && (
            <>
              <span />
              <div className="field-error">{t("tests.requestMissing")}</div>
            </>
          )}
          <label>{t("env.label")}</label>
          <select value={c.environment ?? ""} onChange={(e) => setCase({ environment: e.target.value || null })}>
            <option value="">{t("tests.suiteEnv")}</option>
            {project.file.environments.map((e) => (
              <option key={e.name}>{e.name}</option>
            ))}
          </select>
        </div>
      </div>

      {requestExists && <CaseBody c={c} setCase={setCase} />}

      <datalist id={listId}>
        {allSuggestions.map((p) => (
          <option key={p} value={p} />
        ))}
      </datalist>

      <ConditionsPanel
        value={c.assert}
        onChange={(assert) => setCase({ assert })}
        result={result}
        dark={dark}
        fontSize={fontSize}
        visual={
          <ConditionGroup
            node={c.assert}
            result={result}
            depth={0}
            suggestions={allSuggestions}
            listId={listId}
            onChange={(assert) => setCase({ assert })}
          />
        }
      />
      {live && <p className="hint">{t("tests.liveNote")}</p>}

      <details className="case-extract" open={c.extract.length > 0}>
        <summary>
          {t("extract.title")}
          {c.extract.length > 0 && <span className="count">{c.extract.filter((e) => !e.disabled).length}</span>}
        </summary>
        <ExtractEditor
          value={c.extract}
          onChange={(extract) => setCase({ extract })}
          preview={last && !last.skipped && !last.error ? { status: last.status, headers: last.response_headers, body: last.response_body } : null}
          lastResults={last?.extracted}
        />
        <p className="hint">{t("extract.chainHint")}</p>
      </details>

      <div className="case-run row">
        <button className="primary" disabled={!!tab.runId || !requestExists} onClick={() => run(tab.key, [index])}>
          ▶ {t("tests.runCase")}
        </button>
        {last && (
          <span className={`status ${last.skipped ? "warn" : last.passed ? "ok" : "error"}`}>
            {last.skipped ? t("tests.skipped") : last.passed ? t("tests.passed") : t("tests.failed")}
            {!last.skipped && ` · HTTP ${last.status || "—"} · ${last.elapsed_ms} ms`}
            {last.environment ? ` · ${last.environment}` : ""}
          </span>
        )}
        {last?.error && <span className="field-error">{last.error}</span>}
      </div>

      {last && !last.skipped && last.response_body && (
        <details className="case-response" open>
          <summary>{t("tests.lastResponse")}</summary>
          <div className="case-response-body">
            <CaseResponse result={last} onAdd={addFromResponse} onExtract={extractFromResponse} />
          </div>
        </details>
      )}
    </div>
  );
}

function caseIcon(tab: SuiteTab, i: number) {
  const r = tab.results[i];
  if (tab.runId && !r) return <span className="case-icon running" />;
  if (!r) return <span className="case-icon none">•</span>;
  if (r.skipped) return <span className="case-icon skip">⊘</span>;
  return r.passed ? <span className="case-icon pass">✓</span> : <span className="case-icon fail">✗</span>;
}

export function SuiteEditor({ tab }: { tab: SuiteTab }) {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const globalEnv = useStore((s) => s.environment);
  const { update, patch, save, run, cancel } = useSuites();
  const cases = tab.draft.cases;
  const selected = Math.min(tab.selected, cases.length - 1);

  const addCase = () => {
    const s = project.services[0];
    const o = s?.operation_list[0];
    const c = newCase(t("tests.newCaseName", { n: cases.length + 1 }), s?.name ?? "", o?.name ?? "", o?.requests[0]?.name ?? "");
    update(tab.key, (x) => ({ ...x, cases: [...x.cases, c] }));
    patch(tab.key, { selected: cases.length });
  };

  const caseMenu = (e: React.MouseEvent, i: number) =>
    openMenu(e, [
      { label: t("tests.runCase"), disabled: !!tab.runId, action: () => run(tab.key, [i]) },
      {
        label: t("tests.duplicate"),
        action: () => {
          const copy = JSON.parse(JSON.stringify(cases[i], (k, v) => (k === "_id" ? undefined : v)));
          copy.name = `${copy.name} (copy)`;
          copy.assert = withIds(copy.assert);
          update(tab.key, (x) => ({ ...x, cases: [...x.cases.slice(0, i + 1), copy, ...x.cases.slice(i + 1)] }));
          patch(tab.key, { selected: i + 1, results: {} });
        },
      },
      { separator: true, label: "" },
      {
        label: t("tests.moveUp"),
        disabled: i === 0,
        action: () => {
          update(tab.key, (x) => {
            const c = [...x.cases];
            [c[i - 1], c[i]] = [c[i], c[i - 1]];
            return { ...x, cases: c };
          });
          patch(tab.key, { selected: i - 1, results: {} });
        },
      },
      {
        label: t("tests.moveDown"),
        disabled: i === cases.length - 1,
        action: () => {
          update(tab.key, (x) => {
            const c = [...x.cases];
            [c[i + 1], c[i]] = [c[i], c[i + 1]];
            return { ...x, cases: c };
          });
          patch(tab.key, { selected: i + 1, results: {} });
        },
      },
      { separator: true, label: "" },
      {
        label: t("delete"),
        danger: true,
        action: () => {
          update(tab.key, (x) => ({ ...x, cases: x.cases.filter((_, j) => j !== i) }));
          patch(tab.key, { selected: Math.max(0, i - 1), results: {} });
        },
      },
    ]);

  const env = tab.environment === undefined ? globalEnv : tab.environment;
  const done = Object.values(tab.results);
  const running = !!tab.runId;

  return (
    <div className="suite-editor">
      <div className="request-bar">
        <span className="suite-title">🧪 {tab.suite}</span>
        <label className="env-select">
          <span>{t("env.label")}</span>
          <select value={env ?? ""} onChange={(e) => patch(tab.key, { environment: e.target.value || null })}>
            <option value="">{t("env.none")}</option>
            {project.file.environments.map((e) => (
              <option key={e.name}>{e.name}</option>
            ))}
          </select>
        </label>
        {cases.some((c) => c.environment) && (
          <span className="hint" title={t("tests.envPinned")}>
            {t("tests.pinnedCount", { count: cases.filter((c) => c.environment).length })}
          </span>
        )}
        <span className="grow" />
        {(running || tab.lastRun) && (
          <span className="suite-summary">
            <span className="pass">✓ {done.filter((r) => r.passed).length}</span>
            <span className="fail">✗ {done.filter((r) => !r.passed && !r.skipped).length}</span>
            {done.some((r) => r.skipped) && <span className="skip">⊘ {done.filter((r) => r.skipped).length}</span>}
            {!running && tab.lastRun && <span className="hint">{tab.lastRun.ms} ms</span>}
          </span>
        )}
        {running ? (
          <button className="danger" onClick={() => cancel(tab.key)}>
            ■ {t("tests.stop")}
          </button>
        ) : (
          <button className="primary" disabled={!cases.length} onClick={() => run(tab.key)}>
            ▶ {t("tests.runAll")}
          </button>
        )}
        <button onClick={() => save(tab.key)} disabled={!isSuiteDirty(tab)} title="Ctrl+S">
          {t("save")}
        </button>
      </div>
      <datalist id="status-codes">
        {["200", "201", "202", "204", "400", "401", "403", "404", "500", "503"].map((c) => (
          <option key={c} value={c} />
        ))}
      </datalist>
      <Split id="suite" initial={0.25} min={0.15}>
        <div className="case-list">
          {cases.map((c, i) => (
            <div
              key={i}
              className={`case-item ${i === selected ? "active" : ""} ${c.disabled ? "disabled" : ""}`}
              onClick={() => patch(tab.key, { selected: i })}
              onContextMenu={(e) => caseMenu(e, i)}
              title={`${c.service} › ${c.operation} › ${c.request}`}
            >
              {caseIcon(tab, i)}
              <span className="label">{c.name || "—"}</span>
              {c.body != null && (
                <span className="case-badge custom" title={t("tests.custom.customBadgeHint")}>
                  ✎
                </span>
              )}
              {isSourceChanged(project, c) && (
                <span className="case-badge warn" title={t("tests.custom.sourceChangedBadge")}>
                  ⚠
                </span>
              )}
              {/* Which environment this case runs in: pinned (📌) or the suite's. */}
              <span className={`case-env ${c.environment ? "pinned" : ""}`} title={c.environment ? t("tests.envPinned") : t("tests.envSuite")}>
                {c.environment ? `📌 ${c.environment}` : (env ?? t("env.none"))}
              </span>
              <button
                className="icon"
                title={t("tests.runCase")}
                disabled={running}
                onClick={(e) => {
                  e.stopPropagation();
                  void run(tab.key, [i]);
                }}
              >
                ▶
              </button>
            </div>
          ))}
          <button className="link add-case" onClick={addCase} disabled={!project.services.length}>
            + {t("tests.addCase")}
          </button>
          {!cases.length && <p className="hint padded">{t("tests.noCases")}</p>}
        </div>
        <div className="scroll">
          {cases.length > 0 ? <CaseDetail key={`${tab.key}-${selected}`} tab={tab} index={selected} /> : <div className="empty-hint">{t("tests.selectCase")}</div>}
        </div>
      </Split>
    </div>
  );
}
