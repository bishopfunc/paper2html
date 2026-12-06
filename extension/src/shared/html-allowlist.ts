// コアの html に許すタグ、属性、値の形（設計書 5 章「HTML のエスケープと許可するタグ」）。
// コアの crates/pdf2html-core/src/html.rs の Tag、Class、TestId、Attr と同じ一覧にする。
// viewer はこの一覧で html を確かめてから差し込む（多層の防御）。

export const ALLOWED_TAGS: ReadonlySet<string> = new Set([
  'section',
  'h1',
  'h2',
  'h3',
  'h4',
  'p',
  'span',
  'div',
  'a',
  'b',
  'i',
  'sup',
  'sub',
  'figure',
  'figcaption',
  'table',
  'thead',
  'tbody',
  'tr',
  'th',
  'td',
  'ol',
  'li',
]);

export const ALLOWED_CLASSES: ReadonlySet<string> = new Set([
  'abstract',
  'heading-number',
  'math-inline',
  'math-display',
  'equation',
  'equation-number',
  'figure-frame',
  'references',
  'reference-label',
  'title-notes',
  'footnotes',
  'footnote',
  'footnote-mark',
  'footnote-ref',
  'authors',
  'author-row',
  'author',
  'author-line',
  'mono',
  'reference-hanging',
  'rule-above',
  'align-center',
  'align-right',
  'table-compact',
  'rule-left',
  'rule-right',
  'rule-below',
  'rule-below-joined',
  'frame-thin',
  'rule-above-heavy',
]);

export const ALLOWED_TEST_IDS: ReadonlySet<string> = new Set([
  'viewer-paragraph',
  'viewer-heading',
  'viewer-math',
  'viewer-figure',
  'viewer-table',
  'viewer-reference',
  'viewer-footnote',
]);

/** コアが作る ID の形。viewer 自身の要素の ID には、これらの接頭辞を使わない。 */
export const CORE_ID = /^(?:sec|fig|tab|eq|bib|fn)-[a-z0-9-]+$/;
/** 目次の ID の形。 */
export const SECTION_ID = /^sec-[a-z0-9-]+$/;
const DECIMAL = /^(?:0|[1-9][0-9]{0,9})$/;
const RATIO = /^[1-9][0-9]{0,9}\/[1-9][0-9]{0,9}$/;

/** 属性の名前と値が許可リストの中にあるか。colspan と rowspan の上限（列と行の数）は呼び出し側が確かめる。 */
export function isAllowedAttribute(name: string, value: string): boolean {
  switch (name) {
    case 'id':
      return CORE_ID.test(value);
    case 'class':
      // コアは 1 つの要素に、許可リストのクラス名を空白 1 つで区切って並べることがある（表のセル）。
      return value.split(' ').every((c) => ALLOWED_CLASSES.has(c));
    case 'colspan':
    case 'rowspan':
      return DECIMAL.test(value) && Number(value) >= 1;
    case 'data-math':
    case 'data-figure':
      return DECIMAL.test(value);
    case 'data-ratio':
      return RATIO.test(value);
    case 'data-testid':
      return ALLOWED_TEST_IDS.has(value);
    case 'href':
      return value.startsWith('#') && CORE_ID.test(value.slice(1));
    default:
      return false;
  }
}
