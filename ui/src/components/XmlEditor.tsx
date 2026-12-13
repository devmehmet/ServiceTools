import { useEffect, useRef } from "react";
import { basicSetup } from "codemirror";
import { Decoration, EditorView, MatchDecorator, ViewPlugin, hoverTooltip, keymap, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { Compartment, EditorState } from "@codemirror/state";
import { syntaxTree } from "@codemirror/language";
import type { SyntaxNode } from "@lezer/common";
import { indentWithTab } from "@codemirror/commands";
import { xml } from "@codemirror/lang-xml";
import { editorTheme } from "../editorTheme";
import { open } from "@tauri-apps/plugin-dialog";
import type { ResolvedVariable, VariableSource } from "../types";
import { api, copyText } from "../api";
import { attempt } from "../store";
import i18n from "../i18n";
import { openMenu, type MenuItem } from "./ContextMenu";
import { recordCursor, registerEditor } from "../navigation";

interface Props {
  value: string;
  onChange?: (value: string) => void;
  readOnly?: boolean;
  dark: boolean;
  fontSize: number;
  /** "text" turns off XML highlighting (default "xml"). */
  language?: "xml" | "text";
  /** When given, `${name}` references are highlighted and show their value on hover. */
  variables?: ResolvedVariable[] | null;
  varLabels?: VarLabels;
  /** Extra context-menu actions for the element under the cursor (path relative to soap:Body). */
  pathActions?: PathAction[];
  /** Takes part in back/forward navigation as this editor of this tab. */
  nav?: { tab: string; part: string };
}

export interface VarLabels {
  missing: string;
  sources: Record<VariableSource, string>;
}

export interface PathAction {
  label: string;
  run: (path: string, value: string) => void;
}

/**
 * The element at `pos` as a path below soap:Body (or from the root for plain XML),
 * with its text when it has no child elements.
 */
function elementAt(state: EditorState, pos: number): { path: string; value: string } | null {
  const names: string[] = [];
  let leaf: { from: number; to: number; text: string } | null = null;
  for (let node: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); node; node = node.parent) {
    if (node.name !== "Element") continue;
    const tag = node.getChild("OpenTag") ?? node.getChild("SelfClosingTag");
    const nameNode = tag?.getChild("TagName");
    if (!nameNode) continue;
    const local = state.sliceDoc(nameNode.from, nameNode.to).split(":").pop()!;
    names.unshift(local);
    if (!leaf && tag) {
      const close = node.getChild("CloseTag");
      leaf = { from: tag.to, to: close ? close.from : tag.to, text: "" };
      leaf.text = state.sliceDoc(leaf.from, leaf.to);
    }
  }
  if (!names.length) return null;
  const body = names.findIndex((n) => n === "Body");
  const path = (body >= 0 ? names.slice(body + 1) : names).join("/");
  if (!path) return null;
  const value = leaf && !leaf.text.includes("<") ? leaf.text.trim() : "";
  return { path, value };
}

const VAR_RE = /\$\{([^}]+)\}/g;

function variableExtension(list: ResolvedVariable[], labels: VarLabels) {
  const vars = new Map(list.map((v) => [v.name, v]));
  const matcher = new MatchDecorator({
    regexp: VAR_RE,
    decoration: (m) => Decoration.mark({ class: vars.has(m[1].trim()) ? "cm-var" : "cm-var cm-var-missing" }),
  });
  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = matcher.createDeco(view);
      }
      update(u: ViewUpdate) {
        this.decorations = matcher.updateDeco(u, this.decorations);
      }
    },
    { decorations: (v) => v.decorations },
  );
  const hover = hoverTooltip((view, pos) => {
    const line = view.state.doc.lineAt(pos);
    for (const m of line.text.matchAll(VAR_RE)) {
      const from = line.from + (m.index ?? 0);
      const to = from + m[0].length;
      if (pos < from || pos > to) continue;
      const name = m[1].trim();
      const v = vars.get(name);
      return {
        pos: from,
        end: to,
        above: true,
        create() {
          const dom = document.createElement("div");
          dom.className = "cm-var-tip";
          const title = document.createElement("b");
          title.textContent = name;
          const value = document.createElement("div");
          value.className = v ? "value" : "value missing";
          value.textContent = v ? (v.value === "" ? "\"\"" : v.value) : labels.missing;
          dom.append(title, value);
          if (v) {
            const src = document.createElement("div");
            src.className = "source";
            src.textContent = labels.sources[v.source];
            dom.append(src);
          }
          return { dom };
        },
      };
    }
    return null;
  });
  return [plugin, hover];
}

const base = EditorView.theme({
  "&": { height: "100%" },
  ".cm-scroller": { fontFamily: "var(--mono)" },
  "&.cm-focused": { outline: "none" },
});

export function XmlEditor({ value, onChange, readOnly, dark, fontSize, variables, varLabels, pathActions, language = "xml", nav }: Props) {
  const navRef = useRef(nav);
  navRef.current = nav;
  const varComp = useRef(new Compartment());
  const varExt = () => (variables && varLabels ? variableExtension(variables, varLabels) : []);
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  /** Bumped when the document is replaced from outside (another body is shown). */
  const docGen = useRef(0);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const themeComp = useRef(new Compartment());
  const fontComp = useRef(new Compartment());
  const roComp = useRef(new Compartment());

  useEffect(() => {
    const v = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup,
          keymap.of([indentWithTab]),
          language === "xml" ? xml() : [],
          base,
          EditorView.lineWrapping,
          themeComp.current.of(editorTheme(dark)),
          fontComp.current.of(EditorView.theme({ "&": { fontSize: `${fontSize}px` } })),
          roComp.current.of(EditorState.readOnly.of(!!readOnly)),
          varComp.current.of(varExt()),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onChangeRef.current?.(u.state.doc.toString());
            const n = navRef.current;
            if (n && u.selectionSet && u.transactions.some((tr) => tr.isUserEvent("select") || tr.isUserEvent("input") || tr.isUserEvent("delete"))) {
              recordCursor(n.tab, n.part, u.view);
            }
          }),
        ],
      }),
    });
    view.current = v;
    return () => v.destroy();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const v = view.current;
    if (v && nav) return registerEditor(nav.tab, nav.part, v);
  }, [nav?.tab, nav?.part]);

  // External value changes (regenerate, format, switching tabs) replace the document.
  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) {
      docGen.current++;
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
    }
  }, [value]);

  useEffect(() => {
    view.current?.dispatch({ effects: themeComp.current.reconfigure(editorTheme(dark)) });
  }, [dark]);
  useEffect(() => {
    view.current?.dispatch({ effects: fontComp.current.reconfigure(EditorView.theme({ "&": { fontSize: `${fontSize}px` } })) });
  }, [fontSize]);
  useEffect(() => {
    view.current?.dispatch({
      effects: roComp.current.reconfigure(EditorState.readOnly.of(!!readOnly)),
    });
  }, [readOnly]);

  useEffect(() => {
    view.current?.dispatch({ effects: varComp.current.reconfigure(varExt()) });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [variables, varLabels]);

  /** Pick one file and insert its Base64 at the cursor (replacing the selection, like paste). */
  const insertFileAsBase64 = async (v: EditorView) => {
    const gen = docGen.current;
    await attempt(async () => {
      const file = await open({ title: i18n.t("edit.insertBase64"), multiple: false, directory: false });
      if (typeof file !== "string") return;
      const text = await api.readFileBase64(file);
      // The editor may have been closed or switched to another body meanwhile.
      if (view.current !== v || !v.dom.isConnected || docGen.current !== gen) return;
      v.dispatch(v.state.replaceSelection(text), { userEvent: "input.paste" });
    });
    if (v.dom.isConnected) v.focus();
  };

  const onContextMenu = (e: React.MouseEvent) => {
    const v = view.current;
    if (!v) return;
    const sel = v.state.selection.main;
    const selected = v.state.sliceDoc(sel.from, sel.to);
    const all = v.state.doc.toString();
    const copy = (text: string) => void copyText(text).catch(() => {});
    const items: MenuItem[] = [];
    if (!readOnly) {
      items.push({
        label: i18n.t("edit.cut"),
        shortcut: "Ctrl+X",
        disabled: !selected,
        action: () => {
          copy(selected);
          v.dispatch({ changes: { from: sel.from, to: sel.to, insert: "" } });
        },
      });
    }
    items.push({ label: i18n.t("edit.copy"), shortcut: "Ctrl+C", disabled: !selected, action: () => copy(selected) });
    if (!readOnly) {
      items.push({
        label: i18n.t("edit.paste"),
        shortcut: "Ctrl+V",
        action: () =>
          void navigator.clipboard
            .readText()
            .then((text) => v.dispatch(v.state.replaceSelection(text)))
            .catch(() => v.focus()),
      });
      items.push({ label: i18n.t("edit.insertBase64"), action: () => void insertFileAsBase64(v) });
    }
    items.push(
      { separator: true, label: "" },
      { label: i18n.t("edit.copyAll"), action: () => copy(all) },
      {
        label: i18n.t("edit.selectAll"),
        shortcut: "Ctrl+A",
        action: () => {
          v.focus();
          v.dispatch({ selection: { anchor: 0, head: v.state.doc.length } });
        },
      },
    );
    if (pathActions?.length) {
      const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
      const found = pos == null ? null : elementAt(v.state, pos);
      items.push({ separator: true, label: "" });
      for (const a of pathActions) {
        items.push({
          label: found ? `${a.label}  (${found.path})` : a.label,
          disabled: !found,
          action: () => found && a.run(found.path, found.value),
        });
      }
    }
    openMenu(e, items);
  };

  return <div className="xml-editor" ref={host} onContextMenu={onContextMenu} />;
}
