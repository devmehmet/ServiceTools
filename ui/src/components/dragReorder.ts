// Drag-to-reorder with plain pointer events. HTML5 drag and drop is not used because Tauri's
// native file-drop handling swallows those events on Windows.

import { useRef, useState } from "react";

export interface DropTarget {
  key: string;
  after: boolean;
}

interface DragState {
  key: string;
  over: DropTarget | null;
}

/**
 * Items carry `data-drag-key` and `data-drag-group`; an item can only be dropped among items of
 * its own group. `onDrop(key, target)` is called when a drag ends over a valid target.
 */
export function useDragReorder(axis: "x" | "y", onDrop: (key: string, target: DropTarget) => void) {
  const [drag, setDrag] = useState<DragState | null>(null);
  const dropRef = useRef(onDrop);
  dropRef.current = onDrop;

  const start = (key: string, group: string) => (e: React.PointerEvent) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    const x0 = e.clientX;
    const y0 = e.clientY;
    let active = false;
    let over: DropTarget | null = null;

    const move = (ev: PointerEvent) => {
      if (!active) {
        if (Math.abs(ev.clientX - x0) + Math.abs(ev.clientY - y0) < 5) return;
        active = true;
        document.body.classList.add("reordering");
      }
      const el = (document.elementFromPoint(ev.clientX, ev.clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-drag-key]");
      over = null;
      if (el && el.dataset.dragGroup === group && el.dataset.dragKey !== key) {
        const r = el.getBoundingClientRect();
        const after = axis === "x" ? ev.clientX > r.left + r.width / 2 : ev.clientY > r.top + r.height / 2;
        over = { key: el.dataset.dragKey!, after };
      }
      setDrag({ key, over });
    };
    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      document.body.classList.remove("reordering");
      setDrag(null);
      if (!active) return;
      // The click that follows a drag must not open or activate anything.
      const swallow = (ev: MouseEvent) => {
        ev.stopPropagation();
        ev.preventDefault();
      };
      window.addEventListener("click", swallow, true);
      setTimeout(() => window.removeEventListener("click", swallow, true), 0);
      if (over) dropRef.current(key, over);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  };

  /** Props for a draggable item. */
  const item = (key: string, group: string) => ({
    "data-drag-key": key,
    "data-drag-group": group,
    onPointerDown: start(key, group),
  });

  /** Extra class names showing the dragged item and the drop position. */
  const cls = (key: string) => {
    if (!drag) return "";
    if (drag.key === key) return " drag-source";
    if (drag.over?.key === key) return drag.over.after ? " drop-after" : " drop-before";
    return "";
  };

  return { item, cls };
}

/** `list` with `key` moved before/after `target.key`. */
export function reorder(list: string[], key: string, target: DropTarget): string[] {
  const rest = list.filter((k) => k !== key);
  const i = rest.indexOf(target.key);
  if (i < 0) return list;
  rest.splice(target.after ? i + 1 : i, 0, key);
  return rest;
}
