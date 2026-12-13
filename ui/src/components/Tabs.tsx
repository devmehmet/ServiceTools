import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { isDirty, useStore } from "../store";
import { isSuiteDirty, useSuites } from "../suiteStore";
import { openMenu, type MenuItem } from "./ContextMenu";
import { reorder, useDragReorder } from "./dragReorder";
import { closeTabWithPrompt, cloneRequest, renameRequest } from "../actions";
import { RequestTab } from "./RequestTab";
import { SuiteEditor } from "./SuiteEditor";

/** The active tab key, falling back to the last open tab if it no longer exists. */
export function useActiveKey(): string | null {
  const tabs = useStore((s) => s.tabs);
  const suites = useSuites((s) => s.tabs);
  const activeKey = useStore((s) => s.activeKey);
  if (tabs.some((t) => t.key === activeKey) || suites.some((t) => t.key === activeKey)) return activeKey;
  return suites[suites.length - 1]?.key ?? tabs[tabs.length - 1]?.key ?? null;
}

/** Open tab keys in display order: pinned first, each group in the user's order. */
export function orderTabKeys(open: string[], order: string[], pinned: string[]): string[] {
  const rank = new Map(order.map((k, i) => [k, i]));
  const sorted = open
    .map((k, i) => ({ k, r: rank.get(k) ?? order.length + i }))
    .sort((a, b) => a.r - b.r)
    .map((x) => x.k);
  const pin = new Set(pinned);
  return [...sorted.filter((k) => pin.has(k)), ...sorted.filter((k) => !pin.has(k))];
}

/** Current tab keys in display order (outside React). */
export function tabKeysInOrder(): string[] {
  const s = useStore.getState();
  const open = [...s.tabs.map((x) => x.key), ...useSuites.getState().tabs.map((x) => x.key)];
  return orderTabKeys(open, s.tabOrder, s.pinnedTabs);
}

/** Close every tab except `keep` and pinned tabs. */
async function closeMany(keep: string | null) {
  const pinned = useStore.getState().pinnedTabs;
  for (const k of tabKeysInOrder()) if (k !== keep && !pinned.includes(k)) await closeTabWithPrompt(k);
}

/** Pin or unpin a tab; either way it lands at the boundary between pinned and other tabs. */
export function togglePinTab(key: string) {
  const s = useStore.getState();
  const keys = tabKeysInOrder();
  const lastPinned = keys.filter((k) => k !== key && s.pinnedTabs.includes(k)).pop();
  s.togglePinTab(key);
  s.setTabOrder(lastPinned ? reorder(keys, key, { key: lastPinned, after: true }) : [key, ...keys.filter((k) => k !== key)]);
}

interface TabItem {
  key: string;
  op: string;
  name: string;
  title: string;
  dirty: boolean;
  busy: boolean;
  suite: boolean;
  extraMenu: MenuItem[];
}

export function TabBar() {
  const { t } = useTranslation();
  const tabs = useStore((s) => s.tabs);
  const suites = useSuites((s) => s.tabs);
  const tabOrder = useStore((s) => s.tabOrder);
  const pinnedTabs = useStore((s) => s.pinnedTabs);
  const activeKey = useActiveKey();
  const activate = useStore((s) => s.activate);
  const bar = useRef<HTMLDivElement>(null);
  const [overflow, setOverflow] = useState(false);

  const byKey = new Map<string, TabItem>();
  for (const tab of tabs) {
    byKey.set(tab.key, {
      key: tab.key,
      op: tab.operation,
      name: tab.name,
      title: `${tab.service} › ${tab.operation} › ${tab.name}`,
      dirty: isDirty(tab),
      busy: !!tab.sendingId,
      suite: false,
      extraMenu: [
        { label: t("request.clone"), action: () => cloneRequest(tab) },
        { label: t("request.rename"), action: () => renameRequest(tab) },
      ],
    });
  }
  for (const tab of suites) {
    byKey.set(tab.key, { key: tab.key, op: "🧪", name: tab.suite, title: tab.suite, dirty: isSuiteDirty(tab), busy: !!tab.runId, suite: true, extraMenu: [] });
  }
  const keys = orderTabKeys([...byKey.keys()], tabOrder, pinnedTabs);
  const items = keys.map((k) => byKey.get(k)!);
  const isPinned = (key: string) => pinnedTabs.includes(key);

  const drag = useDragReorder("x", (key, target) => useStore.getState().setTabOrder(reorder(tabKeysInOrder(), key, target)));

  // Vertical wheel scrolls the bar sideways; native listener because React's wheel handler is passive.
  useEffect(() => {
    const el = bar.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    };
    const ro = new ResizeObserver(() => setOverflow(el.scrollWidth > el.clientWidth + 1));
    ro.observe(el);
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      ro.disconnect();
      el.removeEventListener("wheel", onWheel);
    };
  }, []);

  // Re-measure when tabs change and keep the active tab in view.
  const signature = keys.join("|");
  useEffect(() => {
    const el = bar.current;
    if (!el) return;
    setOverflow(el.scrollWidth > el.clientWidth + 1);
    el.querySelector<HTMLElement>(".tab.active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [signature, activeKey]);

  const allTabsMenu = (e: React.MouseEvent) =>
    openMenu(e, [
      ...items.map((it) => ({
        label: `${it.key === activeKey ? "✓ " : "   "}${isPinned(it.key) ? "📌 " : ""}${it.suite ? "🧪 " : ""}${it.name}${it.dirty ? " ●" : ""}`,
        shortcut: it.suite ? undefined : it.op,
        action: () => activate(it.key),
      })),
      { separator: true, label: "" },
      { label: t("tabs.closeAll"), action: () => closeMany(null) },
    ]);

  const tabMenu = (e: React.MouseEvent, it: TabItem) =>
    openMenu(e, [
      { label: isPinned(it.key) ? t("pin.unpinTab") : t("pin.pinTab"), action: () => togglePinTab(it.key) },
      { separator: true, label: "" },
      { label: t("tabs.close"), action: () => closeTabWithPrompt(it.key) },
      { label: t("tabs.closeOthers"), action: () => closeMany(it.key) },
      { label: t("tabs.closeAll"), action: () => closeMany(null) },
      ...(it.extraMenu.length ? [{ separator: true, label: "" }, ...it.extraMenu] : []),
    ]);

  return (
    <div className="tabbar-wrap">
      <div className="tabbar" role="tablist" ref={bar}>
        {items.map((it) => {
          const pinned = isPinned(it.key);
          return (
            <div
              key={it.key}
              role="tab"
              aria-selected={it.key === activeKey}
              className={`tab ${it.suite ? "suite" : ""} ${pinned ? "pinned" : ""} ${it.key === activeKey ? "active" : ""}${drag.cls(it.key)}`}
              title={it.title}
              {...drag.item(it.key, pinned ? "pinned" : "tabs")}
              onMouseDown={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  if (!pinned) void closeTabWithPrompt(it.key);
                } else if (e.button === 0) activate(it.key);
              }}
              onContextMenu={(e) => tabMenu(e, it)}
            >
              <span className="tab-op">{it.op}</span>
              <span className="tab-name">{it.name}</span>
              {it.busy && <span className="spinner" />}
              {pinned ? (
                <button
                  className={`tab-close pin ${it.dirty ? "dirty" : ""}`}
                  title={t("pin.unpinTab")}
                  onMouseDown={(e) => e.stopPropagation()}
                  onClick={() => togglePinTab(it.key)}
                >
                  <span className="dot">●</span>
                  <span className="x">📌</span>
                </button>
              ) : (
                <button
                  className={`tab-close ${it.dirty ? "dirty" : ""}`}
                  title={t("tabs.close")}
                  onMouseDown={(e) => e.stopPropagation()}
                  onClick={() => closeTabWithPrompt(it.key)}
                >
                  <span className="dot">●</span>
                  <span className="x">✕</span>
                </button>
              )}
            </div>
          );
        })}
      </div>
      {overflow && (
        <button className="tab-list-btn" title={t("tabs.all")} onClick={allTabsMenu}>
          ▾
        </button>
      )}
    </div>
  );
}


/** All open tabs stay mounted (hidden) so editor undo history and scroll survive switching. */
export function TabPanels() {
  const { t } = useTranslation();
  const tabs = useStore((s) => s.tabs);
  const suites = useSuites((s) => s.tabs);
  const activeKey = useActiveKey();
  const closed = useStore((s) => s.closed);
  if (!tabs.length && !suites.length) {
    return (
      <div className="empty-panel">
        <p>{t("tabs.empty")}</p>
        {closed.length > 0 && <p className="hint">{t("tabs.reopenHint")}</p>}
      </div>
    );
  }
  return (
    <>
      {tabs.map((tab) => (
        <div key={tab.key} className="tab-panel" style={{ display: tab.key === activeKey ? "flex" : "none" }}>
          <RequestTab tab={tab} />
        </div>
      ))}
      {suites.map((tab) => (
        <div key={tab.key} className="tab-panel" style={{ display: tab.key === activeKey ? "flex" : "none" }}>
          <SuiteEditor tab={tab} />
        </div>
      ))}
    </>
  );
}
