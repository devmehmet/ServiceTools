// Promise-based modal dialogs (native prompt/confirm are unreliable in webviews).

import { useEffect, useRef, useState, type ReactNode } from "react";
import { create } from "zustand";
import { useTranslation } from "react-i18next";

interface Button {
  id: string;
  label: string;
  kind?: "primary" | "danger";
}

type Modal =
  | { type: "prompt"; title: string; label?: string; value: string; validate?: (v: string) => string | null; resolve: (v: string | null) => void }
  | { type: "choice"; title: string; message: ReactNode; buttons: Button[]; resolve: (v: string) => void }
  | { type: "custom"; render: (close: () => void) => ReactNode; resolve: () => void };

const useModals = create<{ stack: Modal[]; push: (m: Modal) => void; pop: () => void }>((set) => ({
  stack: [],
  push: (m) => set((s) => ({ stack: [...s.stack, m] })),
  pop: () => set((s) => ({ stack: s.stack.slice(0, -1) })),
}));

export function prompt(title: string, value = "", opts: { label?: string; validate?: (v: string) => string | null } = {}) {
  return new Promise<string | null>((resolve) => useModals.getState().push({ type: "prompt", title, value, ...opts, resolve }));
}

export function choice(title: string, message: ReactNode, buttons: Button[]) {
  return new Promise<string>((resolve) => useModals.getState().push({ type: "choice", title, message, buttons, resolve }));
}

export async function confirm(title: string, message: ReactNode, okLabel: string, danger = false) {
  const r = await choice(title, message, [
    { id: "cancel", label: "cancel" },
    { id: "ok", label: okLabel, kind: danger ? "danger" : "primary" },
  ]);
  return r === "ok";
}

/** Show an arbitrary dialog; resolves when it closes. */
export function showDialog(render: (close: () => void) => ReactNode) {
  return new Promise<void>((resolve) => useModals.getState().push({ type: "custom", render, resolve }));
}

export function Dialog(props: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Keep keyboard focus inside the dialog so Escape reaches only the topmost one.
    if (box.current && !box.current.contains(document.activeElement)) box.current.focus();
  }, []);
  return (
    <div
      className="modal-backdrop"
      onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          props.onClose();
        }
      }}
    >
      <div ref={box} tabIndex={-1} className={`modal ${props.wide ? "wide" : ""}`} role="dialog" aria-modal="true">
        <div className="modal-title">{props.title}</div>
        <div className="modal-body">{props.children}</div>
        {props.footer && <div className="modal-footer">{props.footer}</div>}
      </div>
    </div>
  );
}

function PromptModal({ m, close }: { m: Extract<Modal, { type: "prompt" }>; close: () => void }) {
  const { t } = useTranslation();
  const [value, setValue] = useState(m.value);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  const error = m.validate?.(value) ?? null;
  const done = (v: string | null) => {
    m.resolve(v);
    close();
  };
  return (
    <Dialog
      title={m.title}
      onClose={() => done(null)}
      footer={
        <>
          <button onClick={() => done(null)}>{t("cancel")}</button>
          <button className="primary" disabled={!!error || !value.trim()} onClick={() => done(value.trim())}>
            {t("ok")}
          </button>
        </>
      }
    >
      {m.label && <label className="field-label">{m.label}</label>}
      <input
        ref={input}
        className="full"
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !error && value.trim()) done(value.trim());
        }}
      />
      {error && <div className="field-error">{t(error)}</div>}
    </Dialog>
  );
}

export function ModalHost() {
  const { t } = useTranslation();
  const { stack, pop } = useModals();
  return (
    <>
      {stack.map((m, i) => {
        if (m.type === "prompt") return <PromptModal key={i} m={m} close={pop} />;
        if (m.type === "custom")
          return (
            <div key={i}>
              {m.render(() => {
                m.resolve();
                pop();
              })}
            </div>
          );
        const done = (id: string) => {
          m.resolve(id);
          pop();
        };
        return (
          <Dialog
            key={i}
            title={m.title}
            onClose={() => done("cancel")}
            footer={m.buttons.map((b) => (
              <button key={b.id} className={b.kind ?? ""} onClick={() => done(b.id)} autoFocus={b.kind === "primary"}>
                {b.label === "cancel" ? t("cancel") : b.label}
              </button>
            ))}
          >
            <div className="message">{m.message}</div>
          </Dialog>
        );
      })}
    </>
  );
}

const INVALID = /[<>:"/\\|?*\u0000-\u001f]/;
const RESERVED = /^(con|prn|aux|nul|com\d|lpt\d)(\..*)?$/i;

/** Mirrors the backend's file-name validation; returns an i18n key or null. */
export function nameError(v: string): string | null {
  if (!v.trim()) return "errors.nameEmpty";
  if (v !== v.trim() || v.endsWith(".") || INVALID.test(v) || RESERVED.test(v) || v.length > 120) return "errors.nameInvalid";
  return null;
}
