import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Dialog, showDialog } from "../dialogs";
import { api, errorText } from "../api";
import { applyRefreshedProject } from "../actions";
import { showDiff } from "./DiffDialog";
import type { OperationChange, RefreshAnalysis, RefreshPrepared, RefreshResult, Request1Action } from "../types";

type Step =
  | { kind: "loading"; message: string }
  | { kind: "error"; message: string }
  | { kind: "map"; prepared: RefreshPrepared; binding: string }
  | { kind: "review"; prepared: RefreshPrepared; analysis: RefreshAnalysis }
  | { kind: "done"; result: RefreshResult };

function Paths({ label, items, cls }: { label: string; items: string[]; cls: string }) {
  if (!items.length) return null;
  return (
    <div className="paths">
      <span className="hint">{label}</span>
      {items.map((p) => (
        <code key={p} className={cls}>
          {p}
        </code>
      ))}
    </div>
  );
}

function OperationCard(props: { op: OperationChange; action: Request1Action; setAction: (a: Request1Action) => void }) {
  const { t } = useTranslation();
  const { op } = props;
  return (
    <div className={`op-card ${op.status}`}>
      <div className="row spread">
        <b>{op.name}</b>
        <span className={`op-status ${op.status}`}>{t(`refresh.status.${op.status}`)}</span>
      </div>
      <Paths label={t("refresh.addedElements")} items={op.added} cls="added" />
      <Paths label={t("refresh.removedElements")} items={op.removed} cls="removed" />

      {op.status === "added" && <p className="hint">{t("refresh.addedOp")}</p>}
      {op.status === "removed" && <p className="hint">{t("refresh.removedOp")}</p>}

      {op.status === "changed" && op.has_request1 && !op.request1_modified && <p className="hint">{t("refresh.request1Auto")}</p>}
      {op.status === "changed" && op.has_request1 && op.request1_modified && (
        <div className="request1-choice">
          <p>{t("refresh.request1Modified")}</p>
          {(["backup", "overwrite", "keep"] as const).map((a) => (
            <label key={a} className="check">
              <input type="radio" name={`r1-${op.name}`} checked={props.action === a} onChange={() => props.setAction(a)} />
              {t(`refresh.action.${a}`)}
            </label>
          ))}
        </div>
      )}

      {op.requests.length > 0 && (
        <div className="impacts">
          <p>{t("refresh.otherRequests")}</p>
          <ul>
            {op.requests.map((r) => (
              <li key={r.name}>
                <b>{r.name}</b>
                <Paths label={t("refresh.missingInRequest")} items={r.missing} cls="added" />
                <Paths label={t("refresh.obsoleteInRequest")} items={r.obsolete} cls="removed" />
              </li>
            ))}
          </ul>
        </div>
      )}

      {op.old_sample && op.new_sample && op.old_sample !== op.new_sample && (
        <button
          className="small"
          onClick={() => showDiff(t("refresh.diffTitle", { op: op.name }), t("refresh.oldSample"), op.old_sample!, t("refresh.newSample"), op.new_sample!)}
        >
          {t("refresh.compareSamples")}
        </button>
      )}
    </div>
  );
}

function RefreshWizard({ service, close }: { service: string; close: () => void }) {
  const { t } = useTranslation();
  const [step, setStep] = useState<Step>({ kind: "loading", message: t("refresh.downloading") });
  const [actions, setActions] = useState<Record<string, Request1Action>>({});
  const [busy, setBusy] = useState(false);
  const [showUnchanged, setShowUnchanged] = useState(false);

  const analyze = async (prepared: RefreshPrepared, binding: string) => {
    setStep({ kind: "loading", message: t("refresh.analyzing") });
    try {
      const analysis = await api.refreshAnalyze(prepared.token, service, binding);
      setStep({ kind: "review", prepared, analysis });
    } catch (e) {
      setStep({ kind: "error", message: errorText(e) });
    }
  };

  useEffect(() => {
    let alive = true;
    api
      .refreshPrepare(service)
      .then((prepared) => {
        if (!alive) return;
        if (prepared.found) void analyze(prepared, prepared.current_binding);
        else setStep({ kind: "map", prepared, binding: prepared.bindings[0] ?? "" });
      })
      .catch((e) => alive && setStep({ kind: "error", message: errorText(e) }));
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [service]);

  const apply = async (finalActions: Record<string, Request1Action>) => {
    if (step.kind !== "review") return;
    setBusy(true);
    try {
      const { project, result } = await api.refreshApply(step.prepared.token, service, step.analysis.binding, finalActions);
      applyRefreshedProject(project);
      setStep({ kind: "done", result });
    } catch (e) {
      setStep({ kind: "error", message: errorText(e) });
    } finally {
      setBusy(false);
    }
  };

  let body;
  let footer;
  switch (step.kind) {
    case "loading":
      body = (
        <p className="row">
          <span className="spinner" /> {step.message}
        </p>
      );
      footer = <button onClick={close}>{t("cancel")}</button>;
      break;
    case "error":
      body = <div className="banner error">{step.message}</div>;
      footer = <button onClick={close}>{t("ok")}</button>;
      break;
    case "map":
      body = (
        <>
          <p>{t("refresh.bindingMissing", { binding: step.prepared.current_binding })}</p>
          {step.prepared.bindings.length === 0 ? (
            <div className="banner error">{t("refresh.noBindings")}</div>
          ) : (
            <div className="grid2">
              <label>{t("refresh.mapTo")}</label>
              <select value={step.binding} onChange={(e) => setStep({ ...step, binding: e.target.value })}>
                {step.prepared.bindings.map((b) => (
                  <option key={b}>{b}</option>
                ))}
              </select>
            </div>
          )}
          <p className="hint">{t("refresh.mapHint")}</p>
        </>
      );
      footer = (
        <>
          <button onClick={close}>{t("cancel")}</button>
          <button className="primary" disabled={!step.binding} onClick={() => analyze(step.prepared, step.binding)}>
            {t("refresh.continue")}
          </button>
        </>
      );
      break;
    case "review": {
      const ops = step.analysis.operations;
      const interesting = ops.filter((o) => o.status !== "unchanged");
      const unchanged = ops.filter((o) => o.status === "unchanged");
      body = (
        <>
          {step.analysis.binding !== step.analysis.old_binding && (
            <p className="banner warn">{t("refresh.mapped", { from: step.analysis.old_binding, to: step.analysis.binding })}</p>
          )}
          <p>{interesting.length ? t("refresh.summary", { changed: interesting.length, total: ops.length }) : t("refresh.noChanges")}</p>
          <div className="op-cards">
            {interesting.map((op) => (
              <OperationCard
                key={op.name}
                op={op}
                action={actions[op.name] ?? "backup"}
                setAction={(a) => setActions({ ...actions, [op.name]: a })}
              />
            ))}
          </div>
          {unchanged.length > 0 && (
            <button className="link" onClick={() => setShowUnchanged(!showUnchanged)}>
              {showUnchanged ? "▾" : "▸"} {t("refresh.unchangedCount", { count: unchanged.length })}
            </button>
          )}
          {showUnchanged && <p className="hint">{unchanged.map((o) => o.name).join(", ")}</p>}
          <p className="hint">{t("refresh.otherRequestsSafe")}</p>
        </>
      );
      footer = (
        <>
          <button onClick={close} disabled={busy}>
            {t("cancel")}
          </button>
          <button
            className="primary"
            disabled={busy}
            onClick={() => {
              // Modified samples default to "backup" unless the user picked otherwise.
              const finalActions: Record<string, Request1Action> = {};
              for (const o of ops) if (o.status === "changed" && o.request1_modified) finalActions[o.name] = actions[o.name] ?? "backup";
              void apply(finalActions);
            }}
          >
            {busy ? t("refresh.applying") : t("refresh.apply")}
          </button>
        </>
      );
      break;
    }
    case "done": {
      const r = step.result;
      const lines = [
        r.overwritten.length && t("refresh.doneOverwritten", { ops: r.overwritten.join(", ") }),
        r.backups.length && t("refresh.doneBackups", { list: r.backups.map(([o, b]) => `${o} › ${b}`).join(", ") }),
        r.kept.length && t("refresh.doneKept", { ops: r.kept.join(", ") }),
        r.added_operations.length && t("refresh.doneAdded", { ops: r.added_operations.join(", ") }),
        r.removed_operations.length && t("refresh.doneRemoved", { ops: r.removed_operations.join(", ") }),
      ].filter(Boolean) as string[];
      body = (
        <>
          <p>{t("wsdl.refreshed")}</p>
          {lines.length > 0 && (
            <ul>
              {lines.map((l) => (
                <li key={l}>{l}</li>
              ))}
            </ul>
          )}
        </>
      );
      footer = (
        <button className="primary" onClick={close}>
          {t("ok")}
        </button>
      );
      break;
    }
  }

  return (
    <Dialog title={`${t("wsdl.refresh")} — ${service}`} onClose={() => !busy && close()} wide footer={footer}>
      {body}
    </Dialog>
  );
}

export function showRefreshDialog(service: string) {
  return showDialog((close) => <RefreshWizard service={service} close={close} />);
}
