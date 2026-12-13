import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { create } from "zustand";

export interface MenuItem {
  label: string;
  action?: () => void;
  danger?: boolean;
  disabled?: boolean;
  separator?: boolean;
  shortcut?: string;
}

interface OpenMenu {
  x: number;
  y: number;
  items: MenuItem[];
  /** Who opened it (e.g. a menu-bar entry), so it can tell whether its menu is showing. */
  owner?: string;
}

const useMenu = create<{ menu: OpenMenu | null; set: (m: OpenMenu | null) => void }>((set) => ({ menu: null, set: (menu) => set({ menu }) }));

export function openMenu(e: React.MouseEvent, items: MenuItem[]) {
  e.preventDefault();
  e.stopPropagation();
  useMenu.getState().set({ x: e.clientX, y: e.clientY, items });
}

/** Open a menu with its top-left corner at (x, y). */
export function openMenuAt(x: number, y: number, items: MenuItem[], owner?: string) {
  useMenu.getState().set({ x, y, items, owner });
}

export function closeMenu() {
  useMenu.getState().set(null);
}

/** Owner of the menu that is open now (undefined when none or anonymous). */
export const useMenuOwner = () => useMenu((s) => s.menu?.owner);

export function ContextMenuHost() {
  const { menu, set } = useMenu();
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ x: 0, y: 0 });

  useLayoutEffect(() => {
    if (!menu || !ref.current) return;
    const r = ref.current.getBoundingClientRect();
    setPos({
      x: Math.min(menu.x, window.innerWidth - r.width - 4),
      y: Math.min(menu.y, window.innerHeight - r.height - 4),
    });
    ref.current.focus();
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const close = () => set(null);
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("mousedown", close);
    window.addEventListener("blur", close);
    window.addEventListener("keydown", onKey);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", close);
    };
  }, [menu, set]);

  if (!menu) return null;
  return (
    <div ref={ref} tabIndex={-1} className="context-menu" style={{ left: pos.x, top: pos.y }} onMouseDown={(e) => e.stopPropagation()}>
      {menu.items.map((it, i) =>
        it.separator ? (
          <div key={i} className="menu-sep" />
        ) : (
          <button
            key={i}
            className={`menu-item ${it.danger ? "danger" : ""}`}
            disabled={it.disabled}
            onClick={() => {
              set(null);
              it.action?.();
            }}
          >
            <span>{it.label}</span>
            {it.shortcut && <span className="shortcut">{it.shortcut}</span>}
          </button>
        ),
      )}
    </div>
  );
}
