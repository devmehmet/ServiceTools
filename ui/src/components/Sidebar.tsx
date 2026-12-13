import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { favoriteTarget, refKey, useStore, isDirty, type FavoriteTarget } from "../store";
import { reorder, useDragReorder } from "./dragReorder";
import { openMenu } from "./ContextMenu";
import * as A from "../actions";
import { showServiceSettings } from "./ServiceSettings";
import { suiteKey, useSuites } from "../suiteStore";
import { isSourceChanged } from "./SuiteEditor";
import type { RequestRef } from "../types";
import { CollapseAllIcon, ExpandAllIcon, LocateIcon } from "./icons";

const mod = navigator.platform.toLowerCase().includes("mac") ? "⌘" : "Ctrl+";

export function Sidebar() {
  const { t } = useTranslation();
  const project = useStore((s) => s.project)!;
  const expanded = useStore((s) => s.expanded);
  const toggle = useStore((s) => s.toggleExpanded);
  const openTab = useStore((s) => s.openTab);
  const activeKey = useStore((s) => s.activeKey);
  const tabs = useStore((s) => s.tabs);
  const [filter, setFilter] = useState("");
  const favorites = useStore((s) => s.favorites);
  const toggleFavorite = useStore((s) => s.toggleFavorite);
  const setExpanded = useStore((s) => s.setExpanded);
  const treeRef = useRef<HTMLDivElement>(null);
  const [locateTick, setLocateTick] = useState(0);

  const f = filter.trim().toLowerCase();
  const visible = useMemo(() => {
    return project.services
      .map((s) => ({
        service: s,
        ops: s.operation_list
          .map((o) => ({
            op: o,
            requests: o.requests.filter(
              (r) => !f || r.name.toLowerCase().includes(f) || o.name.toLowerCase().includes(f) || s.name.toLowerCase().includes(f),
            ),
          }))
          .filter((x) => !f || x.requests.length > 0 || x.op.name.toLowerCase().includes(f) || x.op.name.toLowerCase().includes(f)),
      }))
      .filter((x) => !f || x.ops.length > 0 || x.service.name.toLowerCase().includes(f));
  }, [project, f]);

  /** Every tree key of a service (itself and its operations), all set to `value`. */
  const serviceKeys = (name: string, value: boolean) => {
    const patch: Record<string, boolean> = { [`s:${name}`]: value };
    for (const o of project.services.find((x) => x.name === name)?.operation_list ?? []) patch[`o:${name}/${o.name}`] = value;
    return patch;
  };
  const setAll = (value: boolean) => {
    const patch: Record<string, boolean> = { tests: value, favorites: value };
    for (const s of project.services) Object.assign(patch, serviceKeys(s.name, value));
    for (const s of project.test_suites) patch[`t:${s.name}`] = value;
    setExpanded(patch);
  };

  /** Like IntelliJ's "Select Opened File": reveal the active tab's node in the tree. */
  const locate = () => {
    const key = useStore.getState().activeKey;
    const req = tabs.find((x) => x.key === key);
    const suite = useSuites.getState().tabs.find((x) => x.key === key);
    if (req) setExpanded({ [`s:${req.service}`]: true, [`o:${req.service}/${req.operation}`]: true });
    else if (suite) setExpanded({ tests: true });
    else return;
    setFilter("");
    setLocateTick((n) => n + 1);
  };
  // Runs after the expanded nodes have rendered.
  useEffect(() => {
    if (!locateTick) return;
    const el = treeRef.current?.querySelector<HTMLElement>(".node.request.active, .node.suite.active");
    el?.scrollIntoView({ block: "nearest" });
    el?.focus({ preventScroll: true });
  }, [locateTick]);

  const dirtyKeys = new Set(tabs.filter(isDirty).map((x) => x.key));

  const requestMenu = (e: React.MouseEvent, ref: RequestRef) =>
    openMenu(e, [
      { label: t("open"), action: () => openTab(ref) },
      { label: favorites.includes(refKey(ref)) ? t("fav.remove") : t("fav.add"), action: () => toggleFavorite(refKey(ref)) },
      { label: t("request.clone"), action: () => A.cloneRequest(ref), shortcut: `${mod}D` },
      { label: t("request.rename"), action: () => A.renameRequest(ref), shortcut: "F2" },
      { label: t("tests.addToSuite"), action: () => A.addRequestToSuite(ref) },
      { separator: true, label: "" },
      { label: t("delete"), action: () => A.deleteRequest(ref), danger: true },
    ]);

  const opMenu = (e: React.MouseEvent, service: string, operation: string) =>
    openMenu(e, [{ label: t("request.new"), action: () => A.newRequest(service, operation) }]);

  const serviceMenu = (e: React.MouseEvent, service: string, hasWsdl: boolean) =>
    openMenu(e, [
      { label: t("service.settings"), action: () => showServiceSettings(service) },
      { label: t("wsdl.refresh"), action: () => A.refreshWsdl(service), disabled: !hasWsdl },
      { separator: true, label: "" },
      { label: t("tree.expand"), action: () => setExpanded(serviceKeys(service, true)) },
      { label: t("tree.collapse"), action: () => setExpanded(serviceKeys(service, false)) },
      { separator: true, label: "" },
      { label: t("service.remove"), action: () => A.removeService(service), danger: true },
    ]);

  return (
    <div className="sidebar">
      <div className="sidebar-search">
        <input placeholder={t("filter")} value={filter} onChange={(e) => setFilter(e.target.value)} />
        <button className="icon" title={t("tree.locate")} onClick={locate} disabled={!activeKey}>
          <LocateIcon />
        </button>
        <button className="icon" title={t("tree.expandAll")} onClick={() => setAll(true)}>
          <ExpandAllIcon />
        </button>
        <button className="icon" title={t("tree.collapseAll")} onClick={() => setAll(false)}>
          <CollapseAllIcon />
        </button>
      </div>
      <div className="tree" role="tree" ref={treeRef}>
        {!f && <FavoritesSection />}
        {visible.length === 0 && <div className="empty-hint">{project.services.length ? t("noMatches") : t("noServices")}</div>}
        {visible.map(({ service: s, ops }) => {
          const sk = `s:${s.name}`;
          const sOpen = !!f || !!expanded[sk];
          return (
            <div key={s.name} role="treeitem" aria-expanded={sOpen}>
              <div
                className="node service"
                onClick={() => toggle(sk)}
                onDoubleClick={() => showServiceSettings(s.name)}
                onContextMenu={(e) => serviceMenu(e, s.name, !!s.definition)}
                title={`${s.namespace}\nSOAP ${s.soap_version}\n${s.endpoints.join("\n")}`}
              >
                <span className="twisty">{sOpen ? "▾" : "▸"}</span>
                <span className="badge">{s.soap_version}</span>
                <span className="label">{s.name}</span>
              </div>
              {sOpen &&
                ops.map(({ op, requests }) => {
                  const ok = `o:${s.name}/${op.name}`;
                  const oOpen = !!f || !!expanded[ok];
                  return (
                    <div key={op.name} role="treeitem" aria-expanded={oOpen}>
                      <div
                        className="node operation"
                        onClick={() => toggle(ok)}
                        onContextMenu={(e) => opMenu(e, s.name, op.name)}
                        title={op.soap_action}
                      >
                        <span className="twisty">{oOpen ? "▾" : "▸"}</span>
                        <span className="op-icon">ƒ</span>
                        <span className="label">{op.name}</span>
                        <button
                          className="icon add"
                          title={t("request.new")}
                          onClick={(e) => {
                            e.stopPropagation();
                            A.newRequest(s.name, op.name);
                          }}
                        >
                          +
                        </button>
                      </div>
                      {oOpen &&
                        requests.map((r) => {
                          const ref = { service: s.name, operation: op.name, name: r.name };
                          const key = refKey(ref);
                          return (
                            <div
                              key={r.name}
                              role="treeitem"
                              tabIndex={0}
                              className={`node request ${key === activeKey ? "active" : ""}`}
                              onClick={() => openTab(ref)}
                              onContextMenu={(e) => requestMenu(e, ref)}
                              onKeyDown={(e) => {
                                if (e.key === "Enter") openTab(ref);
                                if (e.key === "F2") A.renameRequest(ref);
                                if (e.key === "Delete") A.deleteRequest(ref);
                              }}
                            >
                              <span className="req-icon">✉</span>
                              <span className="label">{r.name}</span>
                              {Object.keys(r.env_bodies).length > 0 && (
                                <span className="env-badge" title={t("variant.treeHint", { envs: Object.keys(r.env_bodies).join(", ") })}>
                                  {Object.keys(r.env_bodies).join("·")}
                                </span>
                              )}
                              {dirtyKeys.has(key) && <span className="dirty-dot">●</span>}
                            </div>
                          );
                        })}
                    </div>
                  );
                })}
            </div>
          );
        })}
        <TestSuitesSection filter={f} />
      </div>
    </div>
  );
}

function TestSuitesSection({ filter }: { filter: string }) {
  const project = useStore((s) => s.project);
  const { t } = useTranslation();
  const suites = useStore((s) => s.project?.test_suites ?? []);
  const expanded = useStore((s) => s.expanded);
  const toggle = useStore((s) => s.toggleExpanded);
  const activeKey = useStore((s) => s.activeKey);
  const openSuites = useSuites((s) => s.tabs);
  const favorites = useStore((s) => s.favorites);
  const open = !!filter || expanded.tests !== false;
  const visible = suites.filter((s) => !filter || s.name.toLowerCase().includes(filter) || s.cases.some((c) => c.name.toLowerCase().includes(filter)));

  const suiteMenu = (e: React.MouseEvent, name: string) =>
    openMenu(e, [
      { label: t("open"), action: () => useSuites.getState().open(name) },
      { label: t("tests.runAll"), action: () => A.runSuite(name) },
      {
        label: favorites.includes(suiteKey(name)) ? t("fav.remove") : t("fav.add"),
        action: () => useStore.getState().toggleFavorite(suiteKey(name)),
      },
      { separator: true, label: "" },
      { label: t("tests.renameSuite"), action: () => A.renameSuite(name) },
      { label: t("tests.deleteSuite"), danger: true, action: () => A.deleteSuite(name) },
    ]);

  return (
    <div className="tests-section" role="treeitem" aria-expanded={open}>
      <div
        className="node section-head"
        onClick={() => toggle("tests", !open)}
        onContextMenu={(e) => openMenu(e, [{ label: t("tests.newSuite"), action: () => A.newSuite() }])}
      >
        <span className="twisty">{open ? "▾" : "▸"}</span>
        <span className="label">{t("tests.suites")}</span>
        <button
          className="icon add"
          title={t("tests.newSuite")}
          onClick={(e) => {
            e.stopPropagation();
            void A.newSuite();
          }}
        >
          +
        </button>
      </div>
      {open && visible.length === 0 && !filter && <div className="empty-hint small">{t("tests.noSuites")}</div>}
      {open &&
        visible.map((s) => {
          const key = suiteKey(s.name);
          const sk = `t:${s.name}`;
          const sOpen = !!filter || !!expanded[sk];
          const tab = openSuites.find((x) => x.key === key);
          return (
            <div key={s.name} role="treeitem" aria-expanded={sOpen}>
              <div
                tabIndex={0}
                className={`node suite ${key === activeKey ? "active" : ""}`}
                onClick={() => useSuites.getState().open(s.name)}
                onDoubleClick={() => toggle(sk)}
                onContextMenu={(e) => suiteMenu(e, s.name)}
              >
                <span
                  className="twisty"
                  onClick={(e) => {
                    e.stopPropagation();
                    toggle(sk);
                  }}
                >
                  {sOpen ? "▾" : "▸"}
                </span>
                <span className="suite-icon">🧪</span>
                <span className="label">{s.name}</span>
                {tab?.runId && <span className="spinner" />}
                <span className="hint">{s.cases.length}</span>
              </div>
              {sOpen &&
                s.cases.map((c, i) => {
                  const r = tab?.results[i];
                  return (
                    <div key={i} className={`node case ${c.disabled ? "disabled" : ""}`} onClick={() => useSuites.getState().open(s.name, i)}>
                      <span className={`case-icon ${r ? (r.skipped ? "skip" : r.passed ? "pass" : "fail") : "none"}`}>
                        {r ? (r.skipped ? "⊘" : r.passed ? "✓" : "✗") : "•"}
                      </span>
                      <span className="label">{c.name}</span>
                      {c.body != null && (
                        <span className="case-badge custom" title={t("tests.custom.customBadgeHint")}>
                          ✎
                        </span>
                      )}
                      {project && isSourceChanged(project, c) && (
                        <span className="case-badge warn" title={t("tests.custom.sourceChangedBadge")}>
                          ⚠
                        </span>
                      )}
                    </div>
                  );
                })}
            </div>
          );
        })}
    </div>
  );
}

/** Favorite requests and suites at the top of the tree, in the user's order (drag to reorder). */
function FavoritesSection() {
  const { t } = useTranslation();
  const project = useStore((s) => s.project);
  const favorites = useStore((s) => s.favorites);
  const expanded = useStore((s) => s.expanded);
  const toggle = useStore((s) => s.toggleExpanded);
  const activeKey = useStore((s) => s.activeKey);
  const tabs = useStore((s) => s.tabs);
  const drag = useDragReorder("y", (key, target) => {
    const s = useStore.getState();
    s.setFavorites(reorder(s.favorites, key, target));
  });

  const items = favorites.flatMap((key) => {
    const target = favoriteTarget(project, key);
    return target ? [{ key, target }] : [];
  });
  if (!items.length) return null;
  const open = expanded.favorites !== false;
  const dirtyKeys = new Set(tabs.filter(isDirty).map((x) => x.key));

  const move = (key: string, delta: number) => {
    const keys = items.map((x) => x.key);
    const i = keys.indexOf(key);
    const j = i + delta;
    if (j < 0 || j >= keys.length) return;
    const s = useStore.getState();
    s.setFavorites(reorder(s.favorites, key, { key: keys[j], after: delta > 0 }));
  };
  const openItem = (target: FavoriteTarget) =>
    target.kind === "request" ? useStore.getState().openTab(target.ref) : useSuites.getState().open(target.name);

  return (
    <div className="favorites-section" role="treeitem" aria-expanded={open}>
      <div className="node section-head" onClick={() => toggle("favorites", !open)}>
        <span className="twisty">{open ? "▾" : "▸"}</span>
        <span className="label">⭐ {t("fav.section")}</span>
      </div>
      {open &&
        items.map(({ key, target }, i) => (
          <div
            key={key}
            role="treeitem"
            tabIndex={0}
            className={`node favorite-item ${key === activeKey ? "active" : ""}${drag.cls(key)}`}
            title={target.kind === "request" ? `${target.ref.service} › ${target.ref.operation} › ${target.ref.name}` : target.name}
            {...drag.item(key, "favorites")}
            onClick={() => openItem(target)}
            onKeyDown={(e) => e.key === "Enter" && openItem(target)}
            onContextMenu={(e) =>
              openMenu(e, [
                { label: t("open"), action: () => openItem(target) },
                { label: t("fav.moveUp"), disabled: i === 0, action: () => move(key, -1) },
                { label: t("fav.moveDown"), disabled: i === items.length - 1, action: () => move(key, 1) },
                { separator: true, label: "" },
                { label: t("fav.remove"), action: () => useStore.getState().toggleFavorite(key) },
              ])
            }
          >
            {target.kind === "request" ? (
              <>
                <span className="req-icon">✉</span>
                <span className="label">{target.ref.name}</span>
                <span className="hint favorite-path">{target.ref.operation}</span>
                {dirtyKeys.has(key) && <span className="dirty-dot">●</span>}
              </>
            ) : (
              <>
                <span className="suite-icon">🧪</span>
                <span className="label">{target.name}</span>
              </>
            )}
          </div>
        ))}
    </div>
  );
}
