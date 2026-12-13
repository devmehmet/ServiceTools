// Test case conditions: the visual editor or the same conditions as Hurl-style text,
// plus copy/paste of the text between cases.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { copyText, withIds } from "../api";
import { formatConditions, parseConditions, type LangError } from "../assertLang";
import { useStore } from "../store";
import type { Assertion, AssertionResult, GroupAssertion } from "../types";
import { XmlEditor } from "./XmlEditor";

const MODE_KEY = "servicetools.conditionsMode";
type Mode = "visual" | "text";

const json = (a: Assertion) => JSON.stringify(a, (k, v) => (k === "_id" ? undefined : v));

export function ConditionsPanel(props: {
  value: GroupAssertion;
  onChange: (v: GroupAssertion) => void;
  result?: AssertionResult;
  dark: boolean;
  fontSize: number;
  /** The visual editor, shown in "visual" mode. */
  visual: ReactNode;
}) {
  const { t } = useTranslation();
  const [mode, setModeState] = useState<Mode>(() => (localStorage.getItem(MODE_KEY) === "text" ? "text" : "visual"));
  /** Text to put in the editor instead of the formatted conditions (a paste with errors). */
  const [pending, setPending] = useState<string | null>(null);
  const setMode = (m: Mode) => {
    localStorage.setItem(MODE_KEY, m);
    setModeState(m);
  };

  const copy = async () => {
    await copyText(formatConditions(props.value));
    useStore.getState().toast("success", t("tests.lang.copied"));
  };
  const paste = async () => {
    const text = await navigator.clipboard.readText().catch(() => "");
    if (!text.trim()) return;
    const r = parseConditions(text);
    if (r.value) {
      props.onChange(withIds(r.value) as GroupAssertion);
      useStore.getState().toast("success", t("tests.lang.pasted", { count: countConditions(r.value) }));
    } else {
      // Show the pasted text with its errors so it can be fixed.
      setPending(text);
      setMode("text");
    }
  };

  return (
    <div className="conditions-panel">
      <div className="conditions-bar">
        <div className="segmented">
          <button className={mode === "visual" ? "active" : ""} onClick={() => setMode("visual")}>
            {t("tests.lang.visual")}
          </button>
          <button className={mode === "text" ? "active" : ""} onClick={() => setMode("text")} title={t("tests.lang.textHint")}>
            {t("tests.lang.text")}
          </button>
        </div>
        <div className="spacer" />
        <button className="small" onClick={copy} title={t("tests.lang.copyHint")}>
          {t("tests.lang.copy")}
        </button>
        <button className="small" onClick={paste} title={t("tests.lang.pasteHint")}>
          {t("tests.lang.paste")}
        </button>
      </div>
      {mode === "visual" ? (
        props.visual
      ) : (
        <ConditionsText
          value={props.value}
          onChange={props.onChange}
          result={props.result}
          dark={props.dark}
          fontSize={props.fontSize}
          initial={pending}
          onInitialUsed={() => setPending(null)}
        />
      )}
    </div>
  );
}

function countConditions(a: Assertion): number {
  return a.type === "all" || a.type === "any" ? a.items.reduce((n, i) => n + countConditions(i), 0) : 1;
}

function ConditionsText(props: {
  value: GroupAssertion;
  onChange: (v: GroupAssertion) => void;
  result?: AssertionResult;
  dark: boolean;
  fontSize: number;
  initial: string | null;
  onInitialUsed: () => void;
}) {
  const { t } = useTranslation();
  const [text, setText] = useState(() => formatConditions(props.value));
  const [errors, setErrors] = useState<LangError[]>([]);
  /** The conditions the current text stands for; outside changes (e.g. "+" from the response) re-format. */
  const shown = useRef(json(props.value));

  const edit = (next: string) => {
    setText(next);
    const r = parseConditions(next);
    setErrors(r.errors);
    if (r.value && json(r.value) !== shown.current) {
      shown.current = json(r.value);
      props.onChange(withIds(r.value) as GroupAssertion);
    }
  };

  useEffect(() => {
    if (props.initial != null) {
      edit(props.initial);
      props.onInitialUsed();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.initial]);

  useEffect(() => {
    const now = json(props.value);
    if (now !== shown.current) {
      shown.current = now;
      setText(formatConditions(props.value));
      setErrors([]);
    }
  }, [props.value]);

  const results = props.result?.children ?? [];
  const items = props.value.type === "any" ? [props.value] : props.value.items;
  const itemResults = props.value.type === "any" ? (props.result ? [props.result] : []) : results;

  return (
    <div className="conditions-text">
      <div className="conditions-editor">
        <XmlEditor value={text} onChange={edit} dark={props.dark} fontSize={props.fontSize} language="text" />
      </div>
      {errors.length > 0 ? (
        <ul className="lang-errors">
          {errors.map((e, i) => (
            <li key={i}>
              <b>{t("tests.lang.line", { n: e.line })}</b> {t(`tests.lang.err.${e.key}`, e.params ?? {})}
            </li>
          ))}
          <li className="hint">{t("tests.lang.notApplied")}</li>
        </ul>
      ) : (
        props.result &&
        items.length > 0 && (
          <ul className="lang-results">
            {items.map((a, i) => {
              const r = itemResults[i];
              const first = formatConditions({ type: "all", items: [a] }).split("\n")[0];
              return (
                <li key={i} className={r ? (r.passed ? "pass" : "fail") : "none"} title={r?.message ?? ""}>
                  <span className="mark">{r ? (r.passed ? "✓" : "✗") : "•"}</span>
                  <code>{a.type === "all" || a.type === "any" ? `${a.type} { … }` : first}</code>
                  {r?.actual != null && <span className="hint">← {r.actual}</span>}
                  {r && !r.passed && r.message && <span className="hint">{r.message}</span>}
                </li>
              );
            })}
          </ul>
        )
      )}
      <details className="lang-help">
        <summary>{t("tests.lang.syntax")}</summary>
        <pre>{SYNTAX}</pre>
        <p className="hint">{t("tests.lang.syntaxNote")}</p>
      </details>
    </div>
  );
}

const SYNTAX = `status == 200
xpath "//Fault" not exists
duration < 1000
xpath "GetCustomerResponse/Customer/Id" == "\${customerId}"
xpath "//Email" exists
header "Content-Type" contains "xml"
body not contains "Exception"
any {
  xpath "//Code" == "00"
  xpath "//Code" == "01"
}

==  !=  <  <=  >  >=  contains  not contains
matches "regex"  startsWith  endsWith  exists  not exists
# comment`;
