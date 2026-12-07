// 題名の見出しの著者の欄に、コアが本文の先頭に置いた著者の格子を移し、著者名の右肩の記号を題名の脚注へのリンクにする
// （設計書 7 章「右肩の記号とリンク」、9 章「表示の状態」の題名の見出し）。
// 格子がなければ、生の文字列（設計書 5 章「変換の出力」）を textContent で入れたものの文字を分けて、DOM でリンクを作る。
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
 * superscript が true（著者の欄の格子の `sup` の中の文字）なら、数字の直前が文字列の始まりでもよい。
 * 格子では右肩の記号が `sup` の中だけの文字になり、直前の英字は別のノードにあるため。
 */
export function markPositions(text: string, label: string, superscript = false): number[] {
  const out: number[] = [];
  const digits = /^[0-9]+$/.test(label);
  if (!digits && !Array.from(label).every((c) => isSymbol(c))) return out;
  let at = text.indexOf(label);
  while (at >= 0) {
    const before = text[at - 1];
    const after = text[at + label.length];
    const ok =
      !digits ||
      ((before === undefined ? superscript : /\p{L}/u.test(before) || isSymbol(before) || before === ',') &&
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

/** 著者の欄の格子の class（コアの crates/pdf2html-core/src/html.rs の Class::Authors）。 */
const AUTHOR_GRID_CLASS = 'authors';

/**
 * 本文の先頭にコアが置いた著者の欄の格子（`div.authors`）を、題名の見出しの著者の欄 authors に移す（設計書 9 章「表示の状態」の題名の見出し）。
 * 格子があれば true を返す。なければ authors には触らず false を返す（textContent で入れた著者の文字列のまま）。
 * 格子の HTML は本文の HTML と同じ許可リストで確かめてから差し込んだものなので、ここでは要素を動かすだけにする。
 */
export function placeAuthorGrid(authors: HTMLElement, article: Element): boolean {
  const grid = article.firstElementChild;
  if (grid === null || grid.tagName !== 'DIV' || !grid.classList.contains(AUTHOR_GRID_CLASS)) return false;
  authors.replaceChildren(grid);
  return true;
}

/**
 * authors の中の文字の中の題名の脚注の記号を、その脚注へのリンクにする。
 * 文字のノードごとに、長い記号から先に当て、すでにリンクにした範囲には重ねない。
 * 著者の欄の格子（placeAuthorGrid）では記号が `sup` の中の文字のノードにあり、文字列だけの著者では 1 つの文字のノードにある。
 * 返す関数は、リンクを外して元の文字に戻す。
 */
export function linkAuthorMarks(authors: HTMLElement, article: Element): () => void {
  const marks = titleNoteMarks(article).sort((a, b) => b.label.length - a.label.length);
  if (marks.length === 0) return () => {};
  const doc = authors.ownerDocument;
  const walker = doc.createTreeWalker(authors, NodeFilter.SHOW_TEXT);
  const texts: Text[] = [];
  for (let n = walker.nextNode(); n !== null; n = walker.nextNode()) {
    if (n instanceof Text && n.parentElement?.closest('a') === null) texts.push(n);
  }
  const undo: (() => void)[] = [];
  for (const node of texts) {
    const original = node.data;
    const superscript = node.parentElement?.closest('sup') != null;
    // 位置ごとのリンク先（記号の長さと ID）。
    const spans: { start: number; end: number; id: string }[] = [];
    for (const { label, id } of marks) {
      for (const start of markPositions(original, label, superscript)) {
        const end = start + label.length;
        if (spans.some((s) => start < s.end && s.start < end)) continue;
        spans.push({ start, end, id });
      }
    }
    if (spans.length === 0) continue;
    spans.sort((a, b) => a.start - b.start);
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
    const first = nodes[0];
    node.replaceWith(...nodes);
    undo.push(() => {
      const restored = doc.createTextNode(original);
      if (first !== undefined) first.parentNode?.insertBefore(restored, first);
      for (const n of nodes) n.parentNode?.removeChild(n);
    });
  }
  return () => {
    for (const fn of undo) fn();
  };
}
