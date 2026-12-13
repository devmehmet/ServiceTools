import i18n from "../i18n";
import { copyText } from "../api";
import { openMenu } from "./ContextMenu";

const copy = (text: string) => void copyText(text).catch(() => {});

/** Read-only name/value table with text selection and a copy context menu. */
export function HeaderTable({ rows, scroll = true }: { rows: [string, string][]; scroll?: boolean }) {
  if (!rows.length) return null;
  const t = i18n.t.bind(i18n);
  const all = rows.map(([k, v]) => `${k}: ${v}`).join("\n");
  const menu = (e: React.MouseEvent, row?: [string, string]) => {
    const selection = window.getSelection()?.toString() ?? "";
    openMenu(e, [
      { label: t("edit.copy"), shortcut: "Ctrl+C", disabled: !selection, action: () => copy(selection) },
      ...(row
        ? [
            { separator: true, label: "" },
            { label: t("edit.copyValue"), action: () => copy(row[1]) },
            { label: t("edit.copyName"), action: () => copy(row[0]) },
            { label: t("edit.copyRow"), action: () => copy(`${row[0]}: ${row[1]}`) },
          ]
        : []),
      { separator: true, label: "" },
      { label: t("edit.copyAllHeaders"), action: () => copy(all) },
    ]);
  };
  const table = (
    <table className="readonly-table" onContextMenu={(e) => menu(e)}>
      <tbody>
        {rows.map((row, i) => (
          <tr key={i} onContextMenu={(e) => menu(e, row)}>
            <th>{row[0]}</th>
            <td>{row[1]}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
  return scroll ? <div className="scroll">{table}</div> : table;
}
