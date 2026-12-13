// IDEA New UI style main menu: a ☰ button in the title bar; it, or pressing Alt on its own,
// unfolds the menu titles in place. Hovering another title while a menu is open switches to it.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { closeMenu, openMenuAt, useMenuOwner, type MenuItem } from "./ContextMenu";
import { MenuIcon } from "./icons";

export interface MainMenu {
  id: string;
  label: string;
  items: MenuItem[];
}

const OWNER = "menubar:";

export function MenuBar({ menus }: { menus: MainMenu[] }) {
  const { t } = useTranslation();
  const [shown, setShown] = useState(false);
  const owner = useMenuOwner();
  const bar = useRef<HTMLDivElement>(null);
  /** The menu that was open when this title was pressed: a second click closes it. */
  const pressedOpen = useRef<string | undefined>(undefined);

  const open = (m: MainMenu, el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    const items = m.items.map((it) => (it.action ? { ...it, action: () => (setShown(false), it.action!()) } : it));
    openMenuAt(r.left, r.bottom + 2, items, OWNER + m.id);
  };

  // Alt pressed and released on its own toggles the menu titles (as in IDEA / Windows apps).
  useEffect(() => {
    let alone = false;
    const down = (e: KeyboardEvent) => {
      alone = e.key === "Alt" && !e.ctrlKey && !e.shiftKey && !e.metaKey;
      if (e.key === "Escape" && !owner?.startsWith(OWNER)) setShown(false);
    };
    const up = (e: KeyboardEvent) => {
      if (e.key !== "Alt" || !alone) return;
      alone = false;
      if (document.querySelector(".modal-backdrop")) return;
      e.preventDefault();
      setShown((s) => {
        if (s) closeMenu();
        return !s;
      });
    };
    const press = (e: MouseEvent) => {
      alone = false;
      const el = e.target as HTMLElement;
      if (!el.closest(".menubar, .context-menu")) setShown(false);
    };
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    window.addEventListener("mousedown", press, true);
    const blur = () => (alone = false);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
      window.removeEventListener("mousedown", press, true);
      window.removeEventListener("blur", blur);
    };
  }, [owner]);

  if (!shown) {
    return (
      <div className="menubar">
        <button className="icon" title={`${t("menu.main")} (Alt)`} onClick={() => setShown(true)}>
          <MenuIcon />
        </button>
      </div>
    );
  }
  return (
    <div className="menubar shown" ref={bar}>
      {menus.map((m) => (
        <button
          key={m.id}
          className={owner === OWNER + m.id ? "open" : ""}
          onMouseDown={() => (pressedOpen.current = owner)}
          onClick={(e) => {
            if (pressedOpen.current === OWNER + m.id) return;
            open(m, e.currentTarget);
          }}
          onMouseEnter={(e) => owner?.startsWith(OWNER) && owner !== OWNER + m.id && open(m, e.currentTarget)}
        >
          {m.label}
        </button>
      ))}
    </div>
  );
}
