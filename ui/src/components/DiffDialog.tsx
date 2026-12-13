import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { MergeView } from "@codemirror/merge";
import { EditorView } from "@codemirror/view";
import { EditorState } from "@codemirror/state";
import { basicSetup } from "codemirror";
import { xml } from "@codemirror/lang-xml";
import { editorTheme } from "../editorTheme";
import { Dialog, showDialog } from "../dialogs";
import { isDark } from "../theme";
import { useStore } from "../store";

function Diff(props: { title: string; leftLabel: string; left: string; rightLabel: string; right: string; close: () => void }) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const fontSize = useStore((s) => s.settings?.editor_font_size ?? 13);

  useEffect(() => {
    const ext = [
      basicSetup,
      xml(),
      EditorView.lineWrapping,
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      EditorView.theme({ "&": { fontSize: `${fontSize}px` }, ".cm-scroller": { fontFamily: "var(--mono)" } }),
      editorTheme(isDark()),
    ];
    const view = new MergeView({
      a: { doc: props.left, extensions: ext },
      b: { doc: props.right, extensions: ext },
      parent: host.current!,
      collapseUnchanged: { margin: 3, minSize: 6 },
    });
    return () => view.destroy();
  }, [props.left, props.right, fontSize]);

  const same = props.left === props.right;
  return (
    <Dialog title={props.title} onClose={props.close} wide footer={<button className="primary" onClick={props.close}>{t("ok")}</button>}>
      <div className="diff-labels">
        <span>{props.leftLabel}</span>
        <span>{props.rightLabel}</span>
      </div>
      {same && <p className="hint">{t("variant.identical")}</p>}
      <div className="diff-host" ref={host} />
    </Dialog>
  );
}

export function showDiff(title: string, leftLabel: string, left: string, rightLabel: string, right: string) {
  return showDialog((close) => <Diff title={title} leftLabel={leftLabel} left={left} rightLabel={rightLabel} right={right} close={close} />);
}
