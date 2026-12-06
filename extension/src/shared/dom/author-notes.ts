// 題名の見出しの著者の欄の、著者名の右肩の記号を、題名の脚注へのリンクにする（設計書 7 章「右肩の記号とリンク」、9 章「表示の状態」の題名の見出し）。
// 著者は生の文字列で受け取るので（設計書 5 章「変換の出力」）、textContent で入れた後に、文字列を分けて DOM でリンクを作る。
// 格子（shared/dom/author-grid.ts）では記号の部分の要素ごとに、格子のない前の版の中身では著者の文字列全体に付ける。
// viewer と GitHub Pages の reader が同じ動きにするため、shared/dom に置く（ADR-0008）。

import { AUTHOR_MARK_CLASS, AUTHOR_ROW_CLASS } from './author-grid.ts';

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
 * 記号の文字だけの label はどこに現れても、数字だけの label は次のときだけリンクにする。
 * - inMark が偽（著者の文字列全体）：直前が英字か記号か `,` で、直後が終わりか空白か `,` か記号のとき。
 *   電子メールのアドレスの数字（`user1@example.com`）をリンクにしないため。
 * - inMark が真（コアが右肩の記号とした部分）：直前が始まりか記号か `,` で、直後が終わりか空白か `,` か記号のとき。
 *   部分の `1,2` は 1 と 2 を指すが、`12` の中の 1 は 1 を指さないため。
 */
export function markPositions(text: string, label: string, inMark = false): number[] {
  const out: number[] = [];
  const digits = /^[0-9]+$/.test(label);
  if (!digits && !Array.from(label).every((c) => isSymbol(c))) return out;
  let at = text.indexOf(label);
  while (at >= 0) {
    const before = text[at - 1];
    const after = text[at + label.length];
    const beforeOk = inMark
      ? before === undefined || isSymbol(before) || before === ','
      : before !== undefined && (/\p{L}/u.test(before) || isSymbol(before) || before === ',');
    const ok =
      !digits || (beforeOk && (after === undefined || /\s/.test(after) || after === ',' || isSymbol(after)));
    if (ok) {
      out.push(at);
      at = text.indexOf(label, at + label.length);
    } else {
      at = text.indexOf(label, at + 1);
    }
  }
  return out;
}

/** el の文字列の中の記号をリンクにする。返す関数は、リンクを外して元の文字列に戻す。 */
function linkWithin(el: HTMLElement, marks: { label: string; id: string }[], inMark: boolean): () => void {
  const original = el.textContent ?? '';
  // 位置ごとのリンク先（記号の長さと ID）。
  const spans: { start: number; end: number; id: string }[] = [];
  for (const { label, id } of marks) {
    for (const start of markPositions(original, label, inMark)) {
      const end = start + label.length;
      if (spans.some((s) => start < s.end && s.start < end)) continue;
      spans.push({ start, end, id });
    }
  }
  if (spans.length === 0) return () => {};
  spans.sort((a, b) => a.start - b.start);
  const doc = el.ownerDocument;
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
  el.replaceChildren(...nodes);
  return () => {
    el.textContent = original;
  };
}

/**
 * 著者の欄の中の題名の脚注の記号を、その脚注へのリンクにする。
 * 格子なら記号の部分（sup.author-mark）ごとに、格子でなければ（textContent で入れた著者の文字列）要素の文字列全体に当てる。
 * 長い記号から先に当て、すでにリンクにした範囲には重ねない。返す関数は、リンクを外して元の文字列に戻す。
 */
export function linkAuthorMarks(authors: HTMLElement, article: Element): () => void {
  const marks = titleNoteMarks(article).sort((a, b) => b.label.length - a.label.length);
  // 格子かどうかは段の有無で見分ける。記号の部分のない格子を文字列とみなすと、名前の数字（`Ann1`）に当てて
  // 要素の中身を置き換え、段、セル、行と書体を消すため。
  if (authors.querySelector(`.${AUTHOR_ROW_CLASS}`) === null) return linkWithin(authors, marks, false);
  const sups = Array.from(authors.querySelectorAll<HTMLElement>(`sup.${AUTHOR_MARK_CLASS}`));
  const undo = sups.map((sup) => linkWithin(sup, marks, true));
  return () => {
    for (const u of undo) u();
  };
}
