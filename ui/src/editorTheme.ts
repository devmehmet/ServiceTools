// Editor colors after IntelliJ IDEA's default schemes (New UI "Light" and "Dark").
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

interface Palette {
  bg: string;
  fg: string;
  gutter: string;
  lineNumber: string;
  activeLine: string;
  activeLineNumber: string;
  selection: string;
  cursor: string;
  matchBg: string;
  bracketBg: string;
  tag: string;
  attrName: string;
  attrValue: string;
  comment: string;
  entity: string;
  meta: string;
  panel: string;
  border: string;
  tooltip: string;
}

const light: Palette = {
  bg: "#FFFFFF",
  fg: "#080808",
  gutter: "#FFFFFF",
  lineNumber: "#AEB3C2",
  activeLine: "#F5F8FE",
  activeLineNumber: "#767A8A",
  selection: "#A6D2FF",
  cursor: "#000000",
  matchBg: "#F2DF8E",
  bracketBg: "#93D9D9",
  tag: "#0033B3",
  attrName: "#174AD4",
  attrValue: "#067D17",
  comment: "#8C8C8C",
  entity: "#0037A6",
  meta: "#9E880D",
  panel: "#F7F8FA",
  border: "#EBECF0",
  tooltip: "#FFFFFF",
};

const dark: Palette = {
  bg: "#1E1F22",
  fg: "#BCBEC4",
  gutter: "#1E1F22",
  lineNumber: "#4B5059",
  activeLine: "#26282E",
  activeLineNumber: "#A1A3AB",
  selection: "#214283",
  cursor: "#CED0D6",
  matchBg: "#32593D",
  bracketBg: "#43454A",
  tag: "#D5B778",
  attrName: "#BABABA",
  attrValue: "#6AAB73",
  comment: "#7A7E85",
  entity: "#CF8E6D",
  meta: "#B3AE60",
  panel: "#2B2D30",
  border: "#393B40",
  tooltip: "#2B2D30",
};

function build(p: Palette, isDark: boolean) {
  const theme = EditorView.theme(
    {
      "&": { color: p.fg, backgroundColor: p.bg },
      ".cm-content": { caretColor: p.cursor },
      ".cm-cursor, .cm-dropCursor": { borderLeftColor: p.cursor },
      "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": {
        backgroundColor: p.selection,
      },
      ".cm-activeLine": { backgroundColor: p.activeLine },
      ".cm-gutters": { backgroundColor: p.gutter, color: p.lineNumber, border: "none" },
      ".cm-activeLineGutter": { backgroundColor: p.activeLine, color: p.activeLineNumber },
      ".cm-foldPlaceholder": { backgroundColor: p.bracketBg, border: "none", color: p.fg },
      ".cm-searchMatch": { backgroundColor: p.matchBg },
      ".cm-searchMatch.cm-searchMatch-selected": { backgroundColor: p.selection },
      ".cm-selectionMatch": { backgroundColor: p.bracketBg },
      "&.cm-focused .cm-matchingBracket, &.cm-focused .cm-nonmatchingBracket": { backgroundColor: p.bracketBg, outline: "none" },
      ".cm-panels": { backgroundColor: p.panel, color: p.fg },
      ".cm-panels.cm-panels-top": { borderBottom: `1px solid ${p.border}` },
      ".cm-panels.cm-panels-bottom": { borderTop: `1px solid ${p.border}` },
      ".cm-tooltip": { backgroundColor: p.tooltip, border: `1px solid ${p.border}`, borderRadius: "4px" },
      ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: p.selection, color: p.fg },
    },
    { dark: isDark },
  );
  const highlight = HighlightStyle.define([
    { tag: [t.tagName, t.angleBracket], color: p.tag },
    { tag: t.attributeName, color: p.attrName },
    { tag: t.attributeValue, color: p.attrValue },
    { tag: [t.string, t.special(t.string)], color: p.attrValue },
    { tag: t.comment, color: p.comment, fontStyle: "italic" },
    { tag: t.character, color: p.entity },
    { tag: [t.processingInstruction, t.documentMeta], color: p.meta },
    { tag: t.invalid, color: isDark ? "#F75464" : "#E55765" },
  ]);
  return [theme, syntaxHighlighting(highlight)];
}

export const ideaLight = build(light, false);
export const ideaDark = build(dark, true);

export const editorTheme = (isDark: boolean) => (isDark ? ideaDark : ideaLight);
