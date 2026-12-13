// Request/response "screenshot" for sharing: drawn on a canvas instead of capturing
// the screen, so the whole XML is included, colors are the same in any theme, and text is sharp.
// PNG: lossless, small for flat colors, and pastes straight into issue trackers and chats.
import { getVersion } from "@tauri-apps/api/app";
import { writeImage } from "@tauri-apps/plugin-clipboard-manager";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import i18n from "./i18n";
import { api, errorText } from "./api";
import { bodyOf, editedVariant, useStore, type Tab } from "./store";

export type ShotLayout = "both" | "request" | "response";

const C = {
  bg: "#ffffff",
  header: "#f7f8fa",
  border: "#ebecf0",
  fg: "#080808",
  muted: "#6c707e",
  lineNo: "#aeb3c2",
  accent: "#3574f0",
  ok: "#208a3c",
  error: "#db3b4b",
  tag: "#0033b3",
  attr: "#174ad4",
  value: "#067d17",
  comment: "#8c8c8c",
  meta: "#9e880d",
};

const UI = '"Inter Variable", Inter, "Segoe UI", system-ui, sans-serif';
const MONO = '"JetBrains Mono Variable", "JetBrains Mono", Consolas, "DejaVu Sans Mono", monospace';
const PAD = 16;
const LINE = 17;
const CODE_FONT = `12px ${MONO}`;
/** Longer columns are cut, so a huge response does not make an unusable image. */
const MAX_ROWS = 600;

interface Seg {
  text: string;
  color: string;
}

/** Split XML (or any text) into colored segments, IDEA Light colors. */
function tokenize(src: string): Seg[] {
  const out: Seg[] = [];
  const push = (text: string, color: string) => text && out.push({ text, color });
  let i = 0;
  const until = (end: string, from: number) => {
    const j = src.indexOf(end, from);
    return j < 0 ? src.length : j + end.length;
  };
  while (i < src.length) {
    if (src.startsWith("<!--", i)) {
      const j = until("-->", i + 4);
      push(src.slice(i, j), C.comment);
      i = j;
    } else if (src.startsWith("<![CDATA[", i)) {
      const j = until("]]>", i + 9);
      push(src.slice(i, j), C.fg);
      i = j;
    } else if (src.startsWith("<?", i) || src.startsWith("<!", i)) {
      const j = until(">", i + 2);
      push(src.slice(i, j), C.meta);
      i = j;
    } else if (src[i] === "<" && /[A-Za-z_/]/.test(src[i + 1] ?? "")) {
      const name = /^<\/?[^\s/>]*/.exec(src.slice(i))![0];
      push(name, C.tag);
      i += name.length;
      while (i < src.length) {
        const rest = src.slice(i);
        let m: RegExpExecArray | null;
        if ((m = /^\/?>/.exec(rest))) {
          push(m[0], C.tag);
          i += m[0].length;
          break;
        } else if ((m = /^\s+/.exec(rest))) push(m[0], C.fg);
        else if ((m = /^"[^"]*"?|^'[^']*'?/.exec(rest))) push(m[0], C.value);
        else if ((m = /^=/.exec(rest))) push(m[0], C.fg);
        else if ((m = /^[^\s=/>"']+/.exec(rest))) push(m[0], C.attr);
        else {
          m = /^[\s\S]/.exec(rest)!;
          push(m[0], C.fg);
        }
        i += m[0].length;
      }
    } else {
      const j = src.indexOf("<", i + 1);
      const end = j < 0 ? src.length : j;
      push(src.slice(i, end), C.fg);
      i = end;
    }
  }
  return out;
}

interface Row {
  /** Source line number, only on the first visual row of a line. */
  no?: number;
  segs: Seg[];
  note?: string;
}

/** Visual rows: lines wrapped at `cols` characters, cut after MAX_ROWS. */
function layoutRows(text: string, cols: number): Row[] {
  const lines: Seg[][] = [[]];
  for (const seg of tokenize(text.replace(/\t/g, "    ").replace(/\r\n?/g, "\n"))) {
    seg.text.split("\n").forEach((part, k) => {
      if (k > 0) lines.push([]);
      if (part) lines[lines.length - 1].push({ text: part, color: seg.color });
    });
  }
  while (lines.length > 1 && lines[lines.length - 1].every((s) => !s.text.trim())) lines.pop();
  const rows: Row[] = [];
  for (let n = 0; n < lines.length; n++) {
    if (rows.length >= MAX_ROWS) {
      rows.push({ segs: [], note: i18n.t("shot.moreLines", { count: lines.length - n }) });
      break;
    }
    let row: Row = { no: n + 1, segs: [] };
    let used = 0;
    for (const seg of lines[n]) {
      let text = seg.text;
      while (used + text.length > cols) {
        const take = cols - used;
        if (take > 0) row.segs.push({ text: text.slice(0, take), color: seg.color });
        rows.push(row);
        row = { segs: [] };
        used = 0;
        text = text.slice(take);
      }
      if (text) row.segs.push({ text, color: seg.color });
      used += text.length;
    }
    rows.push(row);
  }
  return rows;
}

function stamp(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  const off = -d.getTimezoneOffset();
  const tz = `UTC${off >= 0 ? "+" : "-"}${p(Math.floor(Math.abs(off) / 60))}:${p(Math.abs(off) % 60)}`;
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())} (${tz})`;
}

function fileStamp(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}

function formatSize(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** Hide `<…:Password>` contents, as the traffic log file does (images get shared). */
export function maskPasswords(xml: string): string {
  return xml.replace(/(<(?:[\w.-]+:)?Password\b(?:[^>]*[^/>])?>)([\s\S]*?)(<\/(?:[\w.-]+:)?Password\s*>)/g, "$1***$3");
}

async function pretty(xml: string): Promise<string> {
  try {
    return await api.prettyXml(xml);
  } catch {
    return xml;
  }
}

interface Column {
  caption: string;
  rows: Row[];
  cols: number;
}

/** Draw the image; returns PNG bytes. */
async function render(tab: Tab, layout: ShotLayout): Promise<Uint8Array> {
  const t = i18n.t.bind(i18n);
  const s = useStore.getState();
  const env = s.environment;
  const r = tab.response;
  const both = layout === "both" && !!r;
  const wantRequest = layout !== "response" || !r;
  const wantResponse = layout !== "request" && !!r;

  const texts: { caption: string; text: string }[] = [];
  if (wantRequest) {
    const raw = r ? r.request_body : bodyOf(tab.draft, editedVariant(tab, env));
    texts.push({ caption: t("shot.request"), text: await pretty(raw) });
  }
  if (wantResponse && r) {
    const text = r.error ?? (r.cancelled ? t("response.cancelled") : (r.pretty ?? r.body));
    texts.push({ caption: t("shot.response"), text });
  }
  const maxCols = both ? 110 : 150;
  const columns: Column[] = texts.map(({ caption, text }) => {
    const longest = Math.max(...text.split("\n").map((l) => l.replace(/\t/g, "    ").length));
    const cols = Math.max(40, Math.min(maxCols, longest));
    return { caption, rows: layoutRows(maskPasswords(text), cols), cols };
  });

  let url = r?.url ?? tab.draft.settings.endpoint ?? "";
  if (!url) url = await api.effectiveEndpoint(tab.service, env, tab.draft).catch(() => "");
  // Service and operation as the WSDL names them, not the user's own request name.
  const title = `${tab.service} › ${tab.operation}`;
  const when = tab.sentAt && r ? `${t("shot.sent")}: ${stamp(new Date(tab.sentAt))}` : `${t("shot.captured")}: ${stamp(new Date())}`;
  const meta = when;
  let status: { text: string; color: string } | null = null;
  if (r) {
    if (r.error) status = { text: t("response.failed"), color: C.error };
    else if (r.cancelled) status = { text: t("response.cancelled"), color: C.muted };
    else {
      const bad = r.soap_fault || r.status >= 400;
      status = {
        text: `HTTP ${r.status} ${r.status_text}${r.soap_fault ? " · SOAP Fault" : ""}   ${r.elapsed_ms} ms   ${formatSize(r.size)}`,
        color: bad ? C.error : C.ok,
      };
    }
  }
  const version = await getVersion().catch(() => "");

  await Promise.all([document.fonts.load(CODE_FONT), document.fonts.load(`600 15px ${UI}`), document.fonts.load(`12px ${UI}`)]);
  const probe = document.createElement("canvas").getContext("2d")!;
  probe.font = CODE_FONT;
  const charW = probe.measureText("M").width;
  const colWidth = (c: Column) => {
    const digits = String(c.rows.reduce((m, row) => Math.max(m, row.no ?? 0), 0)).length;
    return { gutter: digits * charW + 14, width: PAD + digits * charW + 14 + c.cols * charW + PAD };
  };
  probe.font = `600 15px ${UI}`;
  const titleW = probe.measureText(title).width;
  probe.font = `600 12px ${UI}`;
  const statusW = status ? probe.measureText(status.text).width + 20 : 0;
  probe.font = `12px ${UI}`;
  const metaW = probe.measureText(meta).width;
  probe.font = `11px ${MONO}`;
  const urlW = probe.measureText(`POST ${url}`).width;

  const contentW = columns.reduce((w, c) => w + colWidth(c).width, 0) + (columns.length - 1);
  const width = Math.ceil(Math.max(contentW, PAD * 2 + Math.max(titleW + 24 + statusW, metaW, urlW), 480));
  const headerH = PAD + 20 + 6 + 16 + 4 + 16 + PAD - 4;
  const captionH = 28;
  const bodyRows = Math.max(...columns.map((c) => c.rows.length));
  const footerH = 24;
  const height = headerH + captionH + bodyRows * LINE + PAD + footerH;

  // Match the screen's pixel density (sharp on HiDPI, no oversized images at 100%).
  const scale = Math.min(2, Math.max(1, window.devicePixelRatio || 1));
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(width * scale);
  canvas.height = Math.ceil(height * scale);
  const g = canvas.getContext("2d")!;
  g.scale(scale, scale);
  g.textBaseline = "middle";

  g.fillStyle = C.bg;
  g.fillRect(0, 0, width, height);

  // Header: title + status, time/environment, endpoint.
  g.fillStyle = C.header;
  g.fillRect(0, 0, width, headerH);
  g.fillStyle = C.accent;
  g.fillRect(0, 0, 3, headerH);
  let y = PAD + 10;
  g.font = `600 15px ${UI}`;
  g.fillStyle = C.fg;
  g.fillText(title, PAD, y);
  if (status) {
    g.font = `600 12px ${UI}`;
    const x = width - PAD - statusW;
    g.fillStyle = status.color;
    g.globalAlpha = 0.12;
    g.beginPath();
    g.roundRect(x, y - 11, statusW, 22, 11);
    g.fill();
    g.globalAlpha = 1;
    g.fillText(status.text, x + 10, y);
  }
  y += 10 + 6 + 8;
  g.font = `12px ${UI}`;
  g.fillStyle = C.muted;
  g.fillText(meta, PAD, y);
  y += 8 + 4 + 8;
  g.font = `11px ${MONO}`;
  g.fillStyle = C.accent;
  g.fillText("POST", PAD, y);
  g.fillStyle = C.fg;
  g.fillText(url, PAD + probe.measureText("POST ").width, y);
  g.fillStyle = C.border;
  g.fillRect(0, headerH - 1, width, 1);

  // Columns.
  let x = 0;
  columns.forEach((c, idx) => {
    const { gutter, width: w } = colWidth(c);
    const colW = idx === columns.length - 1 ? width - x : w;
    let cy = headerH + captionH / 2 + 2;
    g.font = `600 11px ${UI}`;
    g.fillStyle = C.muted;
    g.fillText(c.caption.toUpperCase(), x + PAD, cy);
    cy = headerH + captionH + LINE / 2;
    g.font = CODE_FONT;
    for (const row of c.rows) {
      if (row.note) {
        g.font = `italic 11px ${UI}`;
        g.fillStyle = C.muted;
        g.fillText(row.note, x + PAD + gutter, cy);
        g.font = CODE_FONT;
      } else {
        if (row.no) {
          g.fillStyle = C.lineNo;
          g.textAlign = "right";
          g.fillText(String(row.no), x + PAD + gutter - 14, cy);
          g.textAlign = "left";
        }
        let cx = x + PAD + gutter;
        for (const seg of row.segs) {
          g.fillStyle = seg.color;
          g.fillText(seg.text, cx, cy);
          cx += seg.text.length * charW;
        }
      }
      cy += LINE;
    }
    if (idx < columns.length - 1) {
      g.fillStyle = C.border;
      g.fillRect(x + colW, headerH, 1, height - headerH - footerH);
    }
    x += colW + 1;
  });

  // Footer.
  g.fillStyle = C.border;
  g.fillRect(0, height - footerH, width, 1);
  g.font = `11px ${UI}`;
  g.fillStyle = C.lineNo;
  g.textAlign = "right";
  g.fillText(`ServiceTools${version ? ` ${version}` : ""}`, width - PAD, height - footerH / 2);

  const blob = await new Promise<Blob>((res, rej) => canvas.toBlob((b) => (b ? res(b) : rej(new Error("PNG"))), "image/png"));
  return new Uint8Array(await blob.arrayBuffer());
}

function base64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** Copy the screenshot to the clipboard as an image. */
export async function copyShot(tab: Tab, layout: ShotLayout) {
  const st = useStore.getState();
  try {
    await writeImage(await render(tab, layout));
    st.toast("success", i18n.t("shot.copied"));
  } catch (e) {
    st.toast("error", `${i18n.t("shot.failed")}: ${errorText(e)}`);
  }
}

/** Save the screenshot as a PNG file. */
export async function saveShot(tab: Tab, layout: ShotLayout) {
  const st = useStore.getState();
  const safe = (s: string) => s.replace(/[\\/:*?"<>|\s]+/g, "_");
  const name = `${safe(tab.service)}_${safe(tab.operation)}_${fileStamp(new Date(tab.sentAt ?? Date.now()))}.png`;
  try {
    const file = await save({ title: i18n.t("shot.save"), defaultPath: name, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (!file) return;
    await api.writeFileBase64(file, base64(await render(tab, layout)));
    st.toast("success", i18n.t("shot.saved", { file }), () =>
      void revealItemInDir(file).catch((e) => useStore.getState().toast("error", errorText(e))),
    );
  } catch (e) {
    st.toast("error", `${i18n.t("shot.failed")}: ${errorText(e)}`);
  }
}
