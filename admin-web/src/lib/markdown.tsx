// Egyszerű, biztonságos Markdown-megjelenítés a kiadási jegyzetekhez: címsorok, listák, bekezdések,
// kódblokk, és soron belül félkövér, dőlt, kód és hivatkozás. Nyers HTML-t nem illeszt be: minden
// szöveg React-szövegként kerül az oldalra, a hivatkozás csak http(s) lehet.

import type { ReactNode } from 'react';

const INLINE = /(\*\*[^*]+\*\*|__[^_]+__|`[^`]+`|\[[^\]]+\]\([^)\s]+\)|\*[^*\s][^*]*\*)/g;

/** Csak http(s) cím (a `javascript:` és társai nem). */
export function safeUrl(url: string): string | null {
  try {
    const u = new URL(url);
    return u.protocol === 'https:' || u.protocol === 'http:' ? u.href : null;
  } catch {
    return null;
  }
}

export function inline(text: string, key = ''): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  let i = 0;
  for (const m of text.matchAll(INLINE)) {
    const at = m.index ?? 0;
    if (at > last) out.push(text.slice(last, at));
    const tok = m[0];
    const k = `${key}${i++}`;
    if (tok.startsWith('**') || tok.startsWith('__')) out.push(<b key={k}>{inline(tok.slice(2, -2), `${k}-`)}</b>);
    else if (tok.startsWith('`')) out.push(<code key={k}>{tok.slice(1, -1)}</code>);
    else if (tok.startsWith('[')) {
      const close = tok.indexOf('](');
      const label = tok.slice(1, close);
      const href = safeUrl(tok.slice(close + 2, -1));
      out.push(
        href ? (
          <a key={k} href={href} target="_blank" rel="noopener noreferrer">
            {inline(label, `${k}-`)}
          </a>
        ) : (
          label
        ),
      );
    } else out.push(<i key={k}>{inline(tok.slice(1, -1), `${k}-`)}</i>);
    last = at + tok.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

export function Markdown({ text }: { text: string }) {
  const lines = text.replace(/\r\n?/g, '\n').split('\n');
  const blocks: ReactNode[] = [];
  let para: string[] = [];
  let list: { ordered: boolean; items: string[] } | null = null;
  const flush = () => {
    if (para.length) blocks.push(<p key={blocks.length}>{inline(para.join(' '), `${blocks.length}-`)}</p>);
    para = [];
    if (list) {
      const items = list.items.map((it, j) => <li key={j}>{inline(it, `${blocks.length}-${j}-`)}</li>);
      blocks.push(list.ordered ? <ol key={blocks.length}>{items}</ol> : <ul key={blocks.length}>{items}</ul>);
    }
    list = null;
  };
  for (let n = 0; n < lines.length; n++) {
    const line = lines[n] ?? '';
    if (line.trim().startsWith('```')) {
      flush();
      const code: string[] = [];
      for (n++; n < lines.length && !(lines[n] ?? '').trim().startsWith('```'); n++) code.push(lines[n] ?? '');
      blocks.push(
        <pre key={blocks.length}>
          <code>{code.join('\n')}</code>
        </pre>,
      );
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    const bullet = /^\s*[-*+]\s+(.*)$/.exec(line);
    const numbered = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    if (heading) {
      flush();
      const [, hashes = '', title = ''] = heading;
      const level = Math.min(hashes.length + 2, 6);
      const H = `h${level}` as 'h3' | 'h4' | 'h5' | 'h6';
      blocks.push(<H key={blocks.length}>{inline(title.replace(/\s+#+\s*$/, ''), `${blocks.length}-`)}</H>);
    } else if (bullet || numbered) {
      const ordered = !bullet;
      if (para.length || (list && list.ordered !== ordered)) flush();
      list ??= { ordered, items: [] };
      list.items.push((bullet ?? numbered)?.[1] ?? '');
    } else if (!line.trim()) {
      flush();
    } else if (list && /^\s{2,}\S/.test(line)) {
      // Egy listaelem folytatása.
      list.items[list.items.length - 1] = `${list.items[list.items.length - 1] ?? ''} ${line.trim()}`;
    } else {
      if (list) flush();
      para.push(line.trim());
    }
  }
  flush();
  return <div className="md">{blocks}</div>;
}
