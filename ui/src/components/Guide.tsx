// In-app user guide. The text lives in src/guide/<lang>.md and is rendered by the small
// Markdown subset below (headings, paragraphs, lists, **bold**, `code`), without innerHTML.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Dialog, showDialog } from "../dialogs";
import tr from "../guide/tr.md?raw";
import en from "../guide/en.md?raw";

type Block =
  | { kind: "h3"; text: string }
  | { kind: "p"; text: string }
  | { kind: "pre"; text: string }
  | { kind: "ul" | "ol"; items: { text: string; sub: string[] }[] };

interface Section {
  id: string;
  title: string;
  blocks: Block[];
  /** Lower-cased plain text, for searching. */
  haystack: string;
}

function parse(md: string): { title: string; sections: Section[] } {
  let title = "";
  const sections: Section[] = [];
  let para: string[] = [];
  let list: Extract<Block, { kind: "ul" | "ol" }> | null = null;
  /** Lines of an open ``` code block. */
  let code: string[] | null = null;
  const cur = () => sections[sections.length - 1];
  const flush = () => {
    if (para.length && cur()) cur().blocks.push({ kind: "p", text: para.join(" ") });
    para = [];
    list = null;
  };
  for (const raw of md.replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trimEnd();
    let m: RegExpMatchArray | null;
    if (code) {
      if (line.trim().startsWith("```")) {
        cur()?.blocks.push({ kind: "pre", text: code.join("\n") });
        code = null;
      } else code.push(raw);
      continue;
    }
    if (line.trim().startsWith("```") && cur()) {
      flush();
      code = [];
      continue;
    }
    if ((m = line.match(/^# (.*)/))) {
      title = m[1];
    } else if ((m = line.match(/^## (.*)/))) {
      flush();
      sections.push({ id: `s${sections.length}`, title: m[1], blocks: [], haystack: "" });
    } else if (!cur()) {
      continue;
    } else if ((m = line.match(/^### (.*)/))) {
      flush();
      cur().blocks.push({ kind: "h3", text: m[1] });
    } else if ((m = line.match(/^ {2,}- (.*)/)) && list) {
      list.items[list.items.length - 1].sub.push(m[1]);
    } else if ((m = line.match(/^(-|\d+\.) (.*)/))) {
      const kind = m[1] === "-" ? "ul" : "ol";
      if (para.length) flush();
      if (!list || list.kind !== kind) {
        list = { kind, items: [] };
        cur().blocks.push(list);
      }
      list.items.push({ text: m[2], sub: [] });
    } else if (!line.trim()) {
      flush();
    } else {
      list = null;
      para.push(line.trim());
    }
  }
  flush();
  for (const s of sections) {
    const text = s.blocks.map((b) => ("items" in b ? b.items.map((i) => [i.text, ...i.sub].join(" ")).join(" ") : b.text));
    s.haystack = [s.title, ...text].join(" ").replace(/[*`]/g, "").toLocaleLowerCase();
  }
  return { title, sections };
}

/** **bold** and `code`. */
function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).map((part, i) =>
    part.startsWith("**") && part.endsWith("**") && part.length > 4 ? (
      <b key={i}>{part.slice(2, -2)}</b>
    ) : part.startsWith("`") && part.endsWith("`") && part.length > 2 ? (
      <code key={i}>{part.slice(1, -1)}</code>
    ) : (
      part
    ),
  );
}

function SectionView({ s }: { s: Section }) {
  return (
    <section id={`guide-${s.id}`}>
      <h2>{s.title}</h2>
      {s.blocks.map((b, i) => {
        if (b.kind === "h3") return <h3 key={i}>{inline(b.text)}</h3>;
        if (b.kind === "p") return <p key={i}>{inline(b.text)}</p>;
        if (b.kind === "pre") return <pre key={i}>{b.text}</pre>;
        const items = b.items.map((it, j) => (
          <li key={j}>
            {inline(it.text)}
            {it.sub.length > 0 && (
              <ul>
                {it.sub.map((x, k) => (
                  <li key={k}>{inline(x)}</li>
                ))}
              </ul>
            )}
          </li>
        ));
        return b.kind === "ol" ? <ol key={i}>{items}</ol> : <ul key={i}>{items}</ul>;
      })}
    </section>
  );
}

const cache: Record<string, ReturnType<typeof parse>> = {};

function GuideDialog({ close }: { close: () => void }) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language?.startsWith("tr") ? "tr" : "en";
  const guide = useMemo(() => (cache[lang] ??= parse(lang === "tr" ? tr : en)), [lang]);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(guide.sections[0]?.id);
  const content = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);

  useEffect(() => search.current?.focus(), []);

  const q = query.trim().toLocaleLowerCase();
  const visible = q ? guide.sections.filter((s) => q.split(/\s+/).every((w) => s.haystack.includes(w))) : guide.sections;

  const go = (id: string) => {
    setActive(id);
    content.current?.querySelector(`#guide-${id}`)?.scrollIntoView({ block: "start" });
  };

  // Highlight the section being read in the contents list.
  const onScroll = () => {
    const el = content.current;
    if (!el) return;
    const top = el.getBoundingClientRect().top + 24;
    let current = visible[0]?.id;
    for (const s of el.querySelectorAll<HTMLElement>("section")) {
      if (s.getBoundingClientRect().top <= top) current = s.id.replace("guide-", "");
    }
    if (current) setActive(current);
  };

  return (
    <Dialog title={guide.title} onClose={close} wide footer={<button className="primary" onClick={close}>{t("ok")}</button>}>
      <div className="guide">
        <nav className="guide-toc">
          <input ref={search} placeholder={t("guide.search")} value={query} onChange={(e) => setQuery(e.target.value)} />
          {visible.map((s) => (
            <button key={s.id} className={`link ${s.id === active ? "active" : ""}`} onClick={() => go(s.id)}>
              {s.title}
            </button>
          ))}
          {visible.length === 0 && <p className="hint">{t("noMatches")}</p>}
        </nav>
        <div className="guide-content" ref={content} onScroll={onScroll}>
          {visible.map((s) => (
            <SectionView key={s.id} s={s} />
          ))}
        </div>
      </div>
    </Dialog>
  );
}

let open = false;
export function showGuide() {
  if (open) return;
  open = true;
  return showDialog((close) => (
    <GuideDialog
      close={() => {
        open = false;
        close();
      }}
    />
  ));
}
