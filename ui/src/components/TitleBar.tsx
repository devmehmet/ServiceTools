// Our own title bar (the window has no system decorations), like IntelliJ IDEA's main toolbar:
// empty space drags the window, double-click maximizes, window buttons on the right.
import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";

function AppIcon() {
  return (
    <svg className="titlebar-icon" viewBox="0 0 1024 1024" aria-hidden data-tauri-drag-region>
      <rect width="1024" height="1024" rx="228" fill="#1E4FD8" />
      <g fill="none" strokeLinecap="round" strokeLinejoin="round" strokeWidth="84">
        <path d="M278 404 H738 M644 310 L740 404 L644 498" stroke="#FF8A3D" />
        <path d="M746 620 H286 M380 526 L284 620 L380 714" stroke="#FFFFFF" />
      </g>
    </svg>
  );
}

function WindowControls() {
  const { t } = useTranslation();
  const win = getCurrentWindow();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const sync = () => void win.isMaximized().then((m) => !disposed && setMaximized(m));
    sync();
    void win.onResized(sync).then((u) => {
      if (disposed) u();
      else unlisten = u;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [win]);

  return (
    <div className="window-controls">
      <button title={t("window.minimize")} onClick={() => void win.minimize()}>
        <svg viewBox="0 0 10 10" aria-hidden>
          <path d="M0 5h10" />
        </svg>
      </button>
      <button title={maximized ? t("window.restore") : t("window.maximize")} onClick={() => void win.toggleMaximize()}>
        {maximized ? (
          <svg viewBox="0 0 10 10" aria-hidden>
            <path d="M2.5 0.5h7v7M0.5 2.5h7v7h-7z" />
          </svg>
        ) : (
          <svg viewBox="0 0 10 10" aria-hidden>
            <path d="M0.5 0.5h9v9h-9z" />
          </svg>
        )}
      </button>
      {/* Goes through onCloseRequested, so the unsaved-changes guard still runs. */}
      <button className="close" title={t("window.close")} onClick={() => void win.close()}>
        <svg viewBox="0 0 10 10" aria-hidden>
          <path d="M0 0l10 10M10 0L0 10" />
        </svg>
      </button>
    </div>
  );
}

/** Children are the toolbar items (with their own spacer); put `data-tauri-drag-region` on spacers so they drag too. */
export function TitleBar({ children, menu }: { children?: ReactNode; menu?: ReactNode }) {
  return (
    <div className="titlebar" data-tauri-drag-region>
      <AppIcon />
      {menu}
      {children ?? (
        <>
          <span className="titlebar-title" data-tauri-drag-region>
            ServiceTools
          </span>
          <div className="spacer" data-tauri-drag-region />
        </>
      )}
      <WindowControls />
    </div>
  );
}
