// 題名の見出しの著者の文字列の中の、著者名の右肩の記号を、題名の脚注へのリンクにする（設計書 7 章「右肩の記号とリンク」、9 章「表示の状態」の題名の見出し）。
// 著者は生の文字列で受け取るので（設計書 5 章「変換の出力」）、textContent で入れた後に、文字列を分けて DOM でリンクを作る。
// viewer と GitHub Pages の reader が同じ動きにするため、shared/dom に置く（ADR-0008）。

/** リンクの class。 */
export const AUTHOR_NOTE_LINK_CLASS = 'author-note-link';
/** 記号の文字（数字のほか）。コアの脚注の記号（crates/pdf2html-core/src/paragraph.rs の FOOTNOTE_MARKS）と同じ。 */
const SYMBOLS = '*∗†‡§¶‖';
const NOTE_ID = /^fn-[a-z0-9-]+$/;

/** 題名の脚注の記号と ID の組。記号のない脚注は除く。 */
export function titleNoteMarks(article: Element): { label: string; id: string }[] {
  const out: { label: string; id: string }[] = [];
  for (const note of Array.from(article.querySelectorAll('.title-notes > p.footnote'))) {
    const label = note.querySelector(':scope > .footnote-mark')?.textContent ?? '';
    if (label === '' || !NOTE_ID.test(note.id)) continue;
    out.push({ label, id: note.id });
  }
  return out;
}

function isSymbol(c: string | undefined): boolean {
  return c !== undefined && SYMBOLS.includes(c);
}

/**
 * 文字列 text の中で、記号 label をリンクにする位置（始まりの位置の列）。
 * 記号の文字だけの label はどこに現れても、数字だけの label は直前が英字か記号か `,` で、直後が終わりか空白か `,` か記号のときだけ。
 * 電子メールのアドレスの数字（`user1@example.com`）をリンクにしないため。
 */
export function markPositions(text: string, label: string): number[] {
  const out: number[] = [];
  const digits = /^[0-9]+$/.test(label);
  if (!digits && !Array.from(label).every((c) => isSymbol(c))) return out;
  let at = text.indexOf(label);
  while (at >= 0) {
    const before = text[at - 1];
    const after = text[at + label.length];
    const ok =
      !digits ||
      (before !== undefined &&
        (/\p{L}/u.test(before) || isSymbol(before) || before === ',') &&
        (after === undefined || /\s/.test(after) || after === ',' || isSymbol(after)));
    if (ok) {
      out.push(at);
      at = text.indexOf(label, at + label.length);
    } else {
      at = text.indexOf(label, at + 1);
    }
  }
  return out;
}

/**
 * authors の文字列（textContent で入れたもの）の中の題名の脚注の記号を、その脚注へのリンクにする。
 * 長い記号から先に当て、すでにリンクにした範囲には重ねない。返す関数は、リンクを外して元の文字列に戻す。
 */
export function linkAuthorMarks(authors: HTMLElement, article: Element): () => void {
  const original = authors.textContent ?? '';
  const marks = titleNoteMarks(article).sort((a, b) => b.label.length - a.label.length);
  // 位置ごとのリンク先（記号の長さと ID）。
  const spans: { start: number; end: number; id: string }[] = [];
  for (const { label, id } of marks) {
    for (const start of markPositions(original, label)) {
      const end = start + label.length;
      if (spans.some((s) => start < s.end && s.start < end)) continue;
      spans.push({ start, end, id });
    }
  }
  if (spans.length === 0) return () => {};
  spans.sort((a, b) => a.start - b.start);
  const doc = authors.ownerDocument;
  const nodes: Node[] = [];
  let pos = 0;
  for (const s of spans) {
    if (s.start > pos) nodes.push(doc.createTextNode(original.slice(pos, s.start)));
    const a = doc.createElement('a');
    a.href = `#${s.id}`;
    a.className = AUTHOR_NOTE_LINK_CLASS;
    a.textContent = original.slice(s.start, s.end);
    nodes.push(a);
    pos = s.end;
  }
  if (pos < original.length) nodes.push(doc.createTextNode(original.slice(pos)));
  authors.replaceChildren(...nodes);
  return () => {
    authors.textContent = original;
  };
}
