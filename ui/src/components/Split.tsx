import { useRef, useState, type ReactNode } from "react";

/** Two panes with a draggable divider. The ratio is remembered per `id`. */
export function Split(props: { id: string; vertical?: boolean; initial?: number; min?: number; children: [ReactNode, ReactNode] }) {
  const storageKey = `split:${props.id}`;
  const [ratio, setRatio] = useState(() => {
    try {
      const v = Number(localStorage.getItem(storageKey));
      if (v > 0 && v < 1) return v;
    } catch {
      /* storage unavailable */
    }
    return props.initial ?? 0.5;
  });
  const box = useRef<HTMLDivElement>(null);
  const min = props.min ?? 0.15;

  const startDrag = (e: React.PointerEvent) => {
    e.preventDefault();
    const rect = box.current!.getBoundingClientRect();
    const move = (ev: PointerEvent) => {
      const r = props.vertical ? (ev.clientY - rect.top) / rect.height : (ev.clientX - rect.left) / rect.width;
      setRatio(Math.min(1 - min, Math.max(min, r)));
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.classList.remove("dragging");
      setRatio((r) => {
        try {
          localStorage.setItem(storageKey, String(r));
        } catch {
          /* ignore */
        }
        return r;
      });
    };
    document.body.classList.add("dragging");
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };

  const first = `${ratio * 100}%`;
  return (
    <div ref={box} className={`split ${props.vertical ? "vertical" : "horizontal"}`}>
      <div className="split-pane" style={props.vertical ? { height: first } : { width: first }}>
        {props.children[0]}
      </div>
      <div className="split-handle" onPointerDown={startDrag} onDoubleClick={() => setRatio(props.initial ?? 0.5)} />
      <div className="split-pane grow">{props.children[1]}</div>
    </div>
  );
}
