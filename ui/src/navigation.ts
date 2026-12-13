// IDE-style back/forward navigation across tabs and editor positions.
// Mouse back/forward buttons (e.g. MX Master thumb buttons), Ctrl+Alt+Left/Right
// and the BrowserBack/BrowserForward keys walk the history.
import { EditorSelection } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { favoriteTarget, useStore } from "./store";
import { useSuites } from "./suiteStore";

interface Place {
  tab: string;
  /** Editor inside the tab (e.g. "body"); null = the tab itself. */
  part: string | null;
  pos: number;
  line: number;
}

/** Cursor moves closer than this many lines update the current place instead of adding one. */
const NEAR_LINES = 10;
const MAX_PLACES = 100;

let places: Place[] = [];
let index = -1;
let navigating = false;
/** Last known place per tab, used when a tab is activated. */
const lastInTab = new Map<string, Place>();
const editors = new Map<string, EditorView>();

const editorId = (tab: string, part: string) => `${tab}\u0001${part}`;

/** Make an editor reachable by navigation; returns the unregister function. */
export function registerEditor(tab: string, part: string, view: EditorView): () => void {
  const id = editorId(tab, part);
  editors.set(id, view);
  return () => {
    if (editors.get(id) === view) editors.delete(id);
  };
}

function near(a: Place, b: Place): boolean {
  return a.tab === b.tab && (a.part === null || a.part === b.part) && Math.abs(a.line - b.line) < NEAR_LINES;
}

function record(p: Place) {
  if (navigating) return;
  lastInTab.set(p.tab, p);
  const cur = places[index];
  if (cur && near(cur, p)) {
    places[index] = p;
    return;
  }
  places = [...places.slice(0, index + 1), p].slice(-MAX_PLACES);
  index = places.length - 1;
}

/** The user moved the cursor in a registered editor. */
export function recordCursor(tab: string, part: string, view: EditorView) {
  const pos = view.state.selection.main.head;
  record({ tab, part, pos, line: view.state.doc.lineAt(pos).number });
}

function recordTab(tab: string) {
  record(lastInTab.get(tab) ?? { tab, part: null, pos: 0, line: 1 });
}

/** Bring a place on screen; false if its tab no longer exists. */
function show(p: Place): boolean {
  const s = useStore.getState();
  const open = s.tabs.some((t) => t.key === p.tab) || useSuites.getState().tabs.some((t) => t.key === p.tab);
  navigating = true;
  try {
    if (open) s.activate(p.tab);
    else {
      const target = favoriteTarget(s.project, p.tab);
      if (!target) return false;
      if (target.kind === "request") s.openTab(target.ref);
      else useSuites.getState().open(target.name);
    }
  } finally {
    navigating = false;
  }
  if (p.part === null) return true;
  const part = p.part;
  // Wait for the tab panel to become visible before scrolling inside it.
  requestAnimationFrame(() => {
    const view = editors.get(editorId(p.tab, part));
    if (!view || !view.dom.isConnected) return;
    const pos = Math.min(p.pos, view.state.doc.length);
    view.dispatch({ selection: EditorSelection.cursor(pos), effects: EditorView.scrollIntoView(pos, { y: "center" }) });
    view.focus();
  });
  return true;
}

function go(step: -1 | 1) {
  let i = index + step;
  while (i >= 0 && i < places.length) {
    if (show(places[i])) {
      index = i;
      return;
    }
    // Drop places whose tab is gone for good.
    places.splice(i, 1);
    if (step < 0) {
      index--;
      i--;
    }
  }
}

export const goBack = () => go(-1);
export const goForward = () => go(1);

/** Forget the history (another project was opened). */
function reset() {
  places = [];
  index = -1;
  lastInTab.clear();
}

/** Install the listeners once at startup. */
export function installNavigation() {
  useStore.subscribe((s, prev) => {
    if (s.project?.dir !== prev.project?.dir) reset();
    if (s.activeKey && s.activeKey !== prev.activeKey) recordTab(s.activeKey);
  });

  const isNavButton = (e: MouseEvent) => e.button === 3 || e.button === 4;
  // Swallow the press so the webview does not try its own history navigation.
  window.addEventListener("mousedown", (e) => isNavButton(e) && e.preventDefault(), true);
  window.addEventListener("auxclick", (e) => isNavButton(e) && e.preventDefault(), true);
  window.addEventListener(
    "mouseup",
    (e) => {
      if (!isNavButton(e) || document.querySelector(".modal-backdrop")) return;
      e.preventDefault();
      if (e.button === 3) goBack();
      else goForward();
    },
    true,
  );
  window.addEventListener(
    "keydown",
    (e) => {
      if (document.querySelector(".modal-backdrop")) return;
      const back = e.key === "BrowserBack" || (e.ctrlKey && e.altKey && !e.shiftKey && e.key === "ArrowLeft");
      const fwd = e.key === "BrowserForward" || (e.ctrlKey && e.altKey && !e.shiftKey && e.key === "ArrowRight");
      if (!back && !fwd) return;
      e.preventDefault();
      e.stopPropagation();
      if (back) goBack();
      else goForward();
    },
    true,
  );
}
