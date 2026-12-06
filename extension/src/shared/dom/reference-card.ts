// 本文の引用のリンクと、参考文献の一覧の項目の番号のリンクから、参考文献の項目をカードで出す（設計書 9 章「表示の状態」の参考文献のカードと「reader」）。
// 本文の右肩の記号のリンクからは、同じカードで脚注を出す（設計書 9 章「表示の状態」の脚注のカード）。
// viewer と GitHub Pages の reader が同じ動きにするため、shared/dom に置く（ADR-0008）。
// カードと一覧の番号のリンクは html を許可リストで確かめた後に作る DOM なので、受け取る html には入れず、許可リストと reader の CSP を変えない。

import { COPIED_LABEL, COPY_FAILED_LABEL, COPY_FEEDBACK_MS } from './copy-tex.ts';

/** カードの右上に出すラベル（設計書 10 章「用語」）。 */
export const REFERENCE_CARD_LABEL = '参考文献';
/** 項目へ移るリンクの文言。前に置く「↳」は飾りなので読み上げない。 */
export const REFERENCE_CARD_JUMP = '項目へ移動';
/** 脚注のカードの右上に出すラベル（設計書 10 章「用語」）。 */
export const FOOTNOTE_CARD_LABEL = '脚注';
/** 脚注へ移るリンクの文言。 */
export const FOOTNOTE_CARD_JUMP = '脚注へ移動';
/** 一覧の項目の番号から開いたカードで、本文の引用の位置へ移るリンクの文言（設計書 10 章「用語」）。 */
export const CITATION_BACKLINK_LABEL = '本文の引用へ移動';
/** 本文の引用へ移ったときに、引用を強調する長さ（ミリ秒）。色を消す 200 ms を含む（CSS の citation-highlight と合わせる）。 */
export const CITATION_HIGHLIGHT_MS = 1500;
/** 項目を Google Scholar で検索するリンクの文言（設計書 10 章「用語」、ADR-0015）。 */
export const SCHOLAR_SEARCH_LABEL = 'Google Scholar で検索';
/** 項目の文をクリップボードに書くボタンの文言（設計書 10 章「用語」）。 */
export const COPY_CITATION_LABEL = '引用をコピー';
/** 検索の URL のオリジンとパス。コードに固定し、PDF から来た URL は使わない（ADR-0015）。 */
export const SCHOLAR_SEARCH_URL = 'https://scholar.google.com/scholar';
/** 検索語の長さの上限（文字）。 */
export const SCHOLAR_QUERY_MAX = 256;
/** マウスを載せてから開くまで（ミリ秒）。通りすがりにリンクをなぞっただけで開かないようにする。 */
export const OPEN_DELAY_MS = 200;
/** リンクとカードから離れてから閉じるまで（ミリ秒）。リンクからカードの「項目へ移動」までマウスを動かせるようにする。 */
export const CLOSE_DELAY_MS = 300;
/** カードとリンクの間と、カードと画面の端の間（CSS px）。位置の計算にだけ使う。 */
export const CARD_GAP_PX = 6;
export const CARD_MARGIN_PX = 8;

/** コアが作る参考文献の項目へのリンクの href（設計書 5 章「HTML のエスケープと許可するタグ」の bib- の ID）。 */
const BIB_HREF = /^#bib-[a-z0-9-]+$/;
const BIB_ID = /^bib-[a-z0-9-]+$/;
/** コアが作る脚注へのリンクの href（設計書 5 章の fn- の ID）。 */
const NOTE_HREF = /^#fn-[a-z0-9-]+$/;
const SVG_NS = 'http://www.w3.org/2000/svg';

export interface ReferenceCardOptions {
  /** カードの ID と data-testid の接頭辞。viewer と reader の自分の要素の接頭辞にそろえる（設計書 5 章）。 */
  prefix: 'viewer' | 'reader';
  /**
   * カードを開いたときに、写す項目を渡して呼ぶ。viewer は、項目の中のまだ描いていない画像にする数式を描き始める。
   * 描けた画像は、開いている間の項目の変化として写し直す。
   */
  onOpen?: (item: Element) => void;
  /** 「引用をコピー」でクリップボードに書く関数。省略すると navigator.clipboard.writeText を使う。 */
  writeText?: (text: string) => Promise<void>;
  setTimeout?: (fn: () => void, ms: number) => unknown;
  clearTimeout?: (handle: unknown) => void;
}

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * カードを置く位置（画面の座標）を決める。リンクの下に置き、下に収まらず上に収まるなら上に置く。
 * 左はリンクの左端にそろえ、画面の右端からはみ出すなら左へずらし、左端より左には出さない。
 */
export function placeCard(
  link: Rect,
  card: { width: number; height: number },
  viewport: { width: number; height: number },
): { left: number; top: number } {
  let top = link.bottom + CARD_GAP_PX;
  const above = link.top - CARD_GAP_PX - card.height;
  if (top + card.height > viewport.height - CARD_MARGIN_PX && above >= CARD_MARGIN_PX) top = above;
  const left = Math.max(CARD_MARGIN_PX, Math.min(link.left, viewport.width - card.width - CARD_MARGIN_PX));
  return { left, top };
}

/** イベントの対象が、本文の中の参考文献の項目か脚注へのリンク（の中）なら、そのリンクを返す。 */
export function citationLink(target: EventTarget | null, article: Element): HTMLAnchorElement | null {
  if (!(target instanceof Element)) return null;
  const link = target.closest('a');
  if (link === null || !article.contains(link)) return null;
  const href = link.getAttribute('href') ?? '';
  return BIB_HREF.test(href) || NOTE_HREF.test(href) ? link : null;
}

/**
 * 本文の引用（一覧の項目の中にない、#bib- を指すリンク）を、指す項目の href ごとに文書の並びの順で集める。
 * 一覧の項目の中のリンク（番号のリンクなど）は、本文の引用ではないので除く。
 */
export function collectCitations(article: Element): Map<string, HTMLAnchorElement[]> {
  const citations = new Map<string, HTMLAnchorElement[]>();
  for (const a of Array.from(article.querySelectorAll<HTMLAnchorElement>('a[href^="#bib-"]'))) {
    const href = a.getAttribute('href') ?? '';
    if (!BIB_HREF.test(href) || a.closest('li[id^="bib-"]') !== null) continue;
    const list = citations.get(href);
    if (list === undefined) citations.set(href, [a]);
    else list.push(a);
  }
  return citations;
}

/**
 * 本文の引用に、カードの「本文の引用へ移動」の移り先にする ID（接頭辞-cite-番号）を付ける。番号は文書の並びの順で 1 から。
 * もとから ID を持つ引用は、その ID を使う。返す undo は、付けた ID だけを外す。
 * reader は同じ html から同じ順で付けるので、viewer と reader で同じ引用が同じ番号になる。
 */
export function assignCitationIds(citations: Map<string, HTMLAnchorElement[]>, prefix: string): () => void {
  const all = Array.from(citations.values())
    .flat()
    .sort((a, b) => ((a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0 ? -1 : 1));
  const assigned: HTMLAnchorElement[] = [];
  all.forEach((a, i) => {
    if (a.id !== '') return;
    a.id = `${prefix}-cite-${String(i + 1)}`;
    assigned.push(a);
  });
  return () => {
    for (const a of assigned) a.removeAttribute('id');
  };
}

/** 引用を含む節の見出しの文字列（「3 Method」）。見出しのない位置（概要など）では空。 */
export function citationSection(citation: Element): string {
  const heading = citation.closest('section')?.querySelector(':scope > h2, :scope > h3, :scope > h4');
  if (heading === null || heading === undefined) return '';
  // 見出しの番号と題の間は CSS の余白で空けているだけなので、文字列では空白を入れる。
  const copy = heading.cloneNode(true) as Element;
  for (const number of Array.from(copy.querySelectorAll('.heading-number'))) number.append(' ');
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim();
}

/** 引用が 2 つ以上の項目で、番号のリンクに付ける読み上げの名前。見える番号を名前に含める。 */
export function citationBacklinkName(position: number, section: string): string {
  return section === '' ? `引用 ${String(position)}` : `引用 ${String(position)}（${section}）`;
}

/** 一覧の番号のリンクの class。カードに写すときに文字へ戻すのに使う。 */
const LABEL_LINK_CLASS = 'reference-label-link';

/**
 * 番号のない項目の先頭に置く番号の文字列。本文の引用のリンクの文字列から丸括弧を除き、空白の続きを 1 つにして角括弧で囲む。
 * 引用の文字列が空になるか、本文に引用がなければ、一覧の中の順番（1 から）を囲む。
 */
export function referenceLabelText(citation: string | null, position: number): string {
  const text = (citation ?? '').replace(/[()]/g, '').replace(/\s+/g, ' ').trim();
  return `[${text === '' ? String(position) : text}]`;
}

/**
 * 本文の中の参考文献の一覧の項目の番号を、その項目へのリンクにする。番号のない項目には、本文の引用と同じ文字列の番号を置く。
 * 返す関数は、リンクを外して番号の文字に戻し、置いた番号を除く。
 */
export function linkReferenceLabels(
  article: Element,
  prefix: string,
  citations: Map<string, HTMLAnchorElement[]> = collectCitations(article),
): () => void {
  const doc = article.ownerDocument;
  const items = Array.from(article.querySelectorAll<HTMLLIElement>('li[id^="bib-"]')).filter((li) => BIB_ID.test(li.id));
  const undo: (() => void)[] = [];
  for (const li of items) {
    const href = `#${li.id}`;
    const link = doc.createElement('a');
    link.href = href;
    link.className = LABEL_LINK_CLASS;
    link.setAttribute('data-testid', `${prefix}-reference-label-link`);
    const label = Array.from(li.children).find((el) => el.classList.contains('reference-label'));
    if (label !== undefined) {
      link.append(...Array.from(label.childNodes));
      label.append(link);
      undo.push(() => {
        link.replaceWith(...Array.from(link.childNodes));
      });
      continue;
    }
    const siblings = li.parentElement === null ? [li] : Array.from(li.parentElement.children);
    link.textContent = referenceLabelText(citations.get(href)?.[0]?.textContent ?? null, siblings.indexOf(li) + 1);
    const span = doc.createElement('span');
    span.className = 'reference-label';
    span.append(link);
    const space = doc.createTextNode(' ');
    li.prepend(span, space);
    undo.push(() => {
      span.remove();
      space.remove();
    });
  }
  return () => {
    for (const fn of undo) fn();
  };
}

/** 要素が脚注（コアが作る fn- の ID を持つ p.footnote）か。 */
function isFootnote(el: Element): boolean {
  return el.tagName === 'P' && el.classList.contains('footnote') && /^fn-[a-z0-9-]+$/.test(el.id);
}

/**
 * リンクの指す項目。参考文献へのリンクなら本文の中の li、脚注へのリンクなら本文の中の脚注。
 * どちらでもなければ null（空のカードを出さない）。
 */
export function referenceItem(link: HTMLAnchorElement, article: Element): Element | null {
  const href = link.getAttribute('href') ?? '';
  const item = link.ownerDocument.getElementById(href.slice(1));
  if (item === null || !article.contains(item)) return null;
  if (BIB_HREF.test(href)) return item.tagName === 'LI' ? item : null;
  return NOTE_HREF.test(href) && isFootnote(item) ? item : null;
}

/**
 * 項目の子を写す。ID が重ならないよう id と data-testid を外し、ボタン（「TeX をコピー」など）を除き、番号のリンクを文字に戻す。
 * ID が重なると、目次とカードのリンク、E2E が写しのほうを指しうるため。カードの中に、その項目自身へのリンクを置かないため。
 */
export function copyReferenceItem(item: Element, doc: Document): DocumentFragment {
  const fragment = doc.createDocumentFragment();
  for (const child of Array.from(item.childNodes)) fragment.append(child.cloneNode(true));
  for (const link of Array.from(fragment.querySelectorAll(`a.${LABEL_LINK_CLASS}`))) link.replaceWith(...Array.from(link.childNodes));
  for (const button of Array.from(fragment.querySelectorAll('button'))) button.remove();
  for (const el of Array.from(fragment.querySelectorAll('[id], [data-testid]'))) {
    el.removeAttribute('id');
    el.removeAttribute('data-testid');
  }
  return fragment;
}

/**
 * 項目の文から、Google Scholar の検索語を作る。番号と数式を除き、空白の続きを 1 つにして、256 文字までに切り詰める。
 * 数式は描いた KaTeX の文字（MathML の注釈を含む）か画像なので、検索語に入れても題名に合わない。
 */
export function scholarQuery(item: Element): string {
  const copy = item.cloneNode(true) as Element;
  for (const el of Array.from(copy.querySelectorAll('.reference-label, [data-math], button'))) el.remove();
  const text = (copy.textContent ?? '').replace(/\s+/g, ' ').trim();
  return Array.from(text).slice(0, SCHOLAR_QUERY_MAX).join('').trim();
}

/**
 * 「引用をコピー」で書く文。番号とボタンを除き、KaTeX で描いた数式は TeX を $ で囲んで入れ、画像にした数式は除き、空白の続きを 1 つにする。
 * TeX は KaTeX が MathML の annotation に残したものを使う（「TeX をコピー」の E2E と同じ。設計書 14 章「E2E」）。
 */
export function citationText(item: Element): string {
  const copy = item.cloneNode(true) as Element;
  for (const el of Array.from(copy.querySelectorAll('.reference-label, button'))) el.remove();
  for (const el of Array.from(copy.querySelectorAll('[data-math]'))) {
    const tex = el.querySelector('annotation[encoding="application/x-tex"]')?.textContent?.trim() ?? '';
    el.replaceWith(tex === '' ? '' : `$${tex}$`);
  }
  return (copy.textContent ?? '').replace(/\s+/g, ' ').trim();
}

/** 検索語を付けた Google Scholar の URL。検索語は searchParams で付け、PDF から来た文字列で URL の形が変わらないようにする。 */
export function scholarSearchUrl(query: string): string {
  const url = new URL(SCHOLAR_SEARCH_URL);
  url.searchParams.set('q', query);
  return url.href;
}

/** Tab で移れる要素。カードから出るときに、引用の次の移り先を探すのに使う。 */
const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

/** 文書の並びで from の後ろにある、Tab で移れる最初の要素。except の中と、hidden の中のものは除く。 */
function nextFocusable(from: Element, except: Element): HTMLElement | null {
  for (const el of Array.from(from.ownerDocument.querySelectorAll<HTMLElement>(FOCUSABLE))) {
    if (except.contains(el) || el.closest('[hidden]') !== null) continue;
    const following = (from.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0;
    if (following && !from.contains(el)) return el;
  }
  return null;
}

/** 文書のアイコン。画像の URL を使わず SVG の要素で作る（reader の CSP の img-src は blob: だけのため）。 */
function createIcon(doc: Document, prefix: string): Element {
  const box = doc.createElement('div');
  box.className = 'reference-card-icon';
  box.setAttribute('data-testid', `${prefix}-reference-card-icon`);
  box.setAttribute('aria-hidden', 'true');
  const svg = doc.createElementNS(SVG_NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('focusable', 'false');
  for (const d of ['M6 2.75h8l4 4V21.25H6z', 'M14 2.75v4h4', 'M9 11.5h6', 'M9 15h6', 'M9 18.5h4']) {
    const path = doc.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', d);
    svg.append(path);
  }
  box.append(svg);
  return box;
}

interface CardParts {
  card: HTMLDivElement;
  label: HTMLParagraphElement;
  text: HTMLDivElement;
  jump: HTMLAnchorElement;
  jumpText: Text;
  backlinks: HTMLSpanElement;
  search: HTMLAnchorElement;
  copy: HTMLButtonElement;
}

/**
 * カードを top layer に出し入れする。翻訳の拡張などが本文に差し込む z-index の大きな要素に、カードが覆われないようにするため。
 * popover を持たない環境（jsdom）では、hidden だけで出し入れする。
 */
function setTopLayer(el: HTMLElement, open: boolean): void {
  if (typeof el.showPopover !== 'function') return;
  const isOpen = el.matches(':popover-open');
  if (open && !isOpen) el.showPopover();
  else if (!open && isOpen) el.hidePopover();
}

function createCard(doc: Document, prefix: string): CardParts {
  const card = doc.createElement('div');
  card.id = `${prefix}-reference-card`;
  card.className = 'reference-card';
  card.setAttribute('data-testid', `${prefix}-reference-card`);
  // popover を持たない環境（jsdom）では属性を付けない。付けると、開いても中のリンクにフォーカスできなくなる。
  if (typeof card.showPopover === 'function') card.setAttribute('popover', 'manual');
  card.hidden = true;

  const body = doc.createElement('div');
  body.className = 'reference-card-body';
  const label = doc.createElement('p');
  label.className = 'reference-card-label';
  label.setAttribute('data-testid', `${prefix}-reference-card-label`);
  label.lang = 'ja';
  label.textContent = REFERENCE_CARD_LABEL;
  const text = doc.createElement('div');
  text.className = 'reference-card-text';
  text.setAttribute('data-testid', `${prefix}-reference-card-text`);
  const jump = doc.createElement('a');
  jump.className = 'reference-card-jump';
  jump.lang = 'ja';
  const jumpText = doc.createTextNode(REFERENCE_CARD_JUMP);
  jump.append(arrowSpan(doc), jumpText);
  // 本文の引用へ移るリンクの入れ物。開くたびに中身を作り直す（setBacklinks）。
  const backlinks = doc.createElement('span');
  backlinks.className = 'reference-card-backlinks';
  backlinks.setAttribute('data-testid', `${prefix}-reference-card-backlinks`);
  backlinks.hidden = true;
  // 参照元を付けない。viewer の URL には元の PDF の URL が入るため（ADR-0015）。
  const search = doc.createElement('a');
  search.className = 'reference-card-search';
  search.setAttribute('data-testid', `${prefix}-reference-card-search`);
  search.target = '_blank';
  search.rel = 'noopener noreferrer';
  search.textContent = SCHOLAR_SEARCH_LABEL;
  const copy = doc.createElement('button');
  copy.type = 'button';
  copy.className = 'reference-card-copy';
  copy.setAttribute('data-testid', `${prefix}-reference-card-copy`);
  copy.textContent = COPY_CITATION_LABEL;
  const actions = doc.createElement('div');
  actions.className = 'reference-card-actions';
  actions.lang = 'ja';
  actions.append(jump, backlinks, search, copy);
  body.append(label, text, actions);

  card.append(createIcon(doc, prefix), body);
  return { card, label, text, jump, jumpText, backlinks, search, copy };
}

/** 飾りの「↳ 」。読み上げない。 */
function arrowSpan(doc: Document): HTMLSpanElement {
  const arrow = doc.createElement('span');
  arrow.setAttribute('aria-hidden', 'true');
  arrow.textContent = '↳ ';
  return arrow;
}

/**
 * 「本文の引用へ移動」の中身を、本文の引用の並びから作り直す。引用がなければ空にして隠す。
 * 引用が 1 つなら 1 つのリンクに、2 つ以上なら文言の後ろに引用ごとの番号のリンクを並べる。
 */
export function setBacklinks(box: HTMLElement, citations: readonly HTMLAnchorElement[], prefix: string): void {
  const doc = box.ownerDocument;
  box.replaceChildren();
  box.removeAttribute('role');
  box.removeAttribute('aria-labelledby');
  box.hidden = citations.length === 0;
  const link = (citation: HTMLAnchorElement): HTMLAnchorElement => {
    const a = doc.createElement('a');
    a.className = 'reference-card-backlink';
    a.href = `#${citation.id}`;
    a.setAttribute('data-testid', `${prefix}-reference-card-backlink`);
    return a;
  };
  const [only] = citations;
  if (only !== undefined && citations.length === 1) {
    const a = link(only);
    a.append(arrowSpan(doc), CITATION_BACKLINK_LABEL);
    box.append(a);
    return;
  }
  if (citations.length === 0) return;
  const title = doc.createElement('span');
  title.id = `${prefix}-reference-card-backlinks-label`;
  title.className = 'reference-card-backlinks-label';
  title.append(arrowSpan(doc), CITATION_BACKLINK_LABEL);
  box.setAttribute('role', 'group');
  box.setAttribute('aria-labelledby', title.id);
  box.append(title);
  citations.forEach((citation, i) => {
    const a = link(citation);
    a.textContent = String(i + 1);
    a.setAttribute('aria-label', citationBacklinkName(i + 1, citationSection(citation)));
    box.append(a);
  });
}

/**
 * 本文の中の引用のリンクと参考文献の一覧の項目の番号のリンクに、参考文献のカードをつなぐ。返す関数はカードを消し、つないだリスナーと番号のリンクを外す。
 * @param article 本文の要素（許可リストの検査を通した html を差し込んだもの）。
 */
export function setupReferenceCards(article: HTMLElement, options: ReferenceCardOptions): () => void {
  const doc = article.ownerDocument;
  const setTimer = options.setTimeout ?? ((fn: () => void, ms: number) => globalThis.setTimeout(fn, ms));
  const clearTimer =
    options.clearTimeout ??
    ((h: unknown) => {
      globalThis.clearTimeout(h as ReturnType<typeof globalThis.setTimeout>);
    });
  const writeText =
    options.writeText ?? ((value: string) => (doc.defaultView ?? globalThis).navigator.clipboard.writeText(value));
  const { card, label, text, jump, jumpText, backlinks, search, copy } = createCard(doc, options.prefix);
  doc.body.append(card);
  // 本文の引用を集め、「本文の引用へ移動」の移り先の ID を付ける（許可リストで確かめた後の DOM に付ける）。
  const citations = collectCitations(article);
  const unassignCitationIds = assignCitationIds(citations, options.prefix);
  // 一覧の項目の番号を、本文の引用と同じ操作でカードを開くリンクにする（許可リストで確かめた後の DOM に付ける）。
  const unlinkLabels = linkReferenceLabels(article, options.prefix, citations);

  const abort = new AbortController();
  const { signal } = abort;
  // カードを開いた起点。本文の引用のリンクか、参考文献の一覧の項目の番号のリンク。
  let current: HTMLAnchorElement | null = null;
  let openTimer: { handle: unknown; link: HTMLAnchorElement } | null = null;
  let closeTimer: unknown = null;
  // 押している間のフォーカスでは開かない（マウスで押すと、移る直前に開いて閉じるだけになるため）。
  let pressing = false;
  // 押した操作の種類と、押したときにそのリンクのカードが開いていたか。キーボードの Enter の click では空にする。
  let pressType = '';
  let wasOpenAtPress = false;
  // Esc で閉じてリンクにフォーカスを戻すときは、そのフォーカスで開き直さない。
  let refocusing = false;
  // キーボードのフォーカスでリンクを指している間は、マウスが離れても閉じない（閉じるのはフォーカスが出たとき）。
  // マウスで押したリンクにもフォーカスは残るので、押したときのフォーカスでは立てない。
  let heldByFocus = false;
  // 開いている間の項目の変化（画像にする数式が描き上がるなど）を、カードの写しに映す。
  let watcher: MutationObserver | null = null;
  let copyTimer: unknown = null;
  // 本文の引用へ移ったときに強調している引用と、強調を外す時間。
  let highlighted: { el: HTMLElement; handle: unknown } | null = null;

  const cancelOpen = (): void => {
    if (openTimer !== null) clearTimer(openTimer.handle);
    openTimer = null;
  };
  const cancelClose = (): void => {
    if (closeTimer !== null) clearTimer(closeTimer);
    closeTimer = null;
  };

  const resetCopy = (): void => {
    if (copyTimer !== null) clearTimer(copyTimer);
    copyTimer = null;
    copy.textContent = COPY_CITATION_LABEL;
  };
  const showCopyResult = (label: string): void => {
    if (copyTimer !== null) clearTimer(copyTimer);
    copy.textContent = label;
    copyTimer = setTimer(() => {
      copyTimer = null;
      copy.textContent = COPY_CITATION_LABEL;
    }, COPY_FEEDBACK_MS);
  };
  const position = (link: HTMLElement): void => {
    const view = doc.defaultView;
    if (view === null) return;
    const placed = placeCard(
      link.getBoundingClientRect(),
      { width: card.offsetWidth, height: card.offsetHeight },
      { width: doc.documentElement.clientWidth, height: view.innerHeight },
    );
    // スクロールしても本文と一緒に動くよう、文書の座標で置く（カードは body の直下で position: absolute）。
    card.style.left = `${String(placed.left + view.scrollX)}px`;
    card.style.top = `${String(placed.top + view.scrollY)}px`;
  };

  const close = (): void => {
    cancelOpen();
    cancelClose();
    if (current !== null) current.removeAttribute('aria-describedby');
    current = null;
    heldByFocus = false;
    watcher?.disconnect();
    watcher = null;
    resetCopy();
    setTopLayer(card, false);
    card.hidden = true;
    text.replaceChildren();
  };

  const open = (link: HTMLAnchorElement): void => {
    cancelOpen();
    cancelClose();
    if (current === link) return;
    // 別のリンクのカードに替えたら、前のリンクのフォーカスでは保たない（フォーカスで開くときは、呼んだ側が立て直す）。
    heldByFocus = false;
    const item = referenceItem(link, article);
    if (item === null) {
      close();
      return;
    }
    if (current !== null) current.removeAttribute('aria-describedby');
    text.replaceChildren(copyReferenceItem(item, doc));
    // 一覧の項目の番号から開いたときは、その項目にいるので「項目へ移動」を出さない。
    const fromList = item.contains(link);
    jump.hidden = fromList;
    if (fromList) jump.removeAttribute('href');
    else jump.href = `#${item.id}`;
    // 一覧の項目の番号から開いたときだけ、本文の引用へ移るリンクを出す（本文の引用から開いたときは、その引用にいるため）。
    setBacklinks(backlinks, fromList ? (citations.get(`#${item.id}`) ?? []) : [], options.prefix);
    // 脚注は書誌ではないので、Google Scholar で検索と引用をコピーを出さない（設計書 9 章「表示の状態」の脚注のカード）。
    const note = isFootnote(item);
    label.textContent = note ? FOOTNOTE_CARD_LABEL : REFERENCE_CARD_LABEL;
    jumpText.data = note ? FOOTNOTE_CARD_JUMP : REFERENCE_CARD_JUMP;
    const query = note ? '' : scholarQuery(item);
    search.hidden = query === '';
    if (query === '') search.removeAttribute('href');
    else search.href = scholarSearchUrl(query);
    resetCopy();
    copy.hidden = note || citationText(item) === '';
    card.hidden = false;
    setTopLayer(card, true);
    position(link);
    link.setAttribute('aria-describedby', card.id);
    current = link;
    watcher?.disconnect();
    watcher = null;
    watcher = new MutationObserver(() => {
      if (current !== link) return;
      text.replaceChildren(copyReferenceItem(item, doc));
      position(link);
    });
    watcher.observe(item, { subtree: true, childList: true, attributes: true, characterData: true });
    options.onOpen?.(item);
  };

  const scheduleClose = (): void => {
    cancelOpen();
    if (current === null || closeTimer !== null || heldByFocus) return;
    closeTimer = setTimer(() => {
      closeTimer = null;
      close();
    }, CLOSE_DELAY_MS);
  };

  article.addEventListener(
    'pointerover',
    (event) => {
      if (event.pointerType === 'touch') return;
      const link = citationLink(event.target, article);
      if (link === null) return;
      if (link === current) {
        cancelClose();
        return;
      }
      if (openTimer?.link === link) return;
      cancelOpen();
      // 前の引用のカードを閉じる時間が先に来ると、close() がこの開く予約まで消すので、閉じる時間を止める。
      // 開く前にこの引用から離れたら、pointerout が前のカードの閉じる時間を入れ直す。
      cancelClose();
      openTimer = {
        link,
        handle: setTimer(() => {
          openTimer = null;
          open(link);
        }, OPEN_DELAY_MS),
      };
    },
    { signal },
  );
  article.addEventListener(
    'pointerout',
    (event) => {
      if (event.pointerType === 'touch') return;
      const link = citationLink(event.target, article);
      if (link === null) return;
      // リンクの中の子の要素の間を動いただけなら離れていない。
      if (event.relatedTarget instanceof Node && link.contains(event.relatedTarget)) return;
      if (openTimer?.link === link) cancelOpen();
      if (current !== null && !(event.relatedTarget instanceof Node && card.contains(event.relatedTarget))) {
        scheduleClose();
      }
    },
    { signal },
  );
  card.addEventListener(
    'pointerenter',
    (event) => {
      if (event.pointerType !== 'touch') cancelClose();
    },
    { signal },
  );
  card.addEventListener(
    'pointerleave',
    (event) => {
      if (event.pointerType === 'touch') return;
      if (event.relatedTarget instanceof Node && current?.contains(event.relatedTarget) === true) return;
      scheduleClose();
    },
    { signal },
  );

  article.addEventListener(
    'pointerdown',
    (event) => {
      const link = citationLink(event.target, article);
      pressType = link === null ? '' : event.pointerType;
      wasOpenAtPress = link !== null && link === current;
    },
    { signal },
  );
  doc.addEventListener(
    'pointerdown',
    (event) => {
      pressing = true;
      // カードとそのリンクの外を押したら閉じる（タッチで開いたカードを閉じる操作）。
      if (current === null || !(event.target instanceof Node)) return;
      if (card.contains(event.target) || current.contains(event.target)) return;
      close();
    },
    { signal, capture: true },
  );
  const release = (): void => {
    pressing = false;
  };
  doc.addEventListener('pointerup', release, { signal, capture: true });
  doc.addEventListener('pointercancel', release, { signal, capture: true });

  article.addEventListener(
    'click',
    (event) => {
      const link = citationLink(event.target, article);
      const type = pressType;
      const wasOpen = wasOpenAtPress;
      pressType = '';
      wasOpenAtPress = false;
      if (link === null) return;
      // タッチには載せる操作がないので、最初に押したときは移らずにカードを開く。
      if (type === 'touch' && !wasOpen && referenceItem(link, article) !== null) {
        event.preventDefault();
        open(link);
        return;
      }
      close();
    },
    { signal },
  );
  jump.addEventListener('click', close, { signal });
  const clearHighlight = (): void => {
    if (highlighted === null) return;
    clearTimer(highlighted.handle);
    highlighted.el.classList.remove('citation-highlight');
    highlighted = null;
  };
  // 本文の引用へ移る既定の動作（ハッシュでの移動）は止めない。カードは閉じても文書に残すので、押したリンクは文書の中にあり移れる。
  backlinks.addEventListener(
    'click',
    (event) => {
      const a = event.target instanceof Element ? event.target.closest('a.reference-card-backlink') : null;
      if (a === null) return;
      const target = doc.getElementById((a.getAttribute('href') ?? '').slice(1));
      close();
      if (!(target instanceof HTMLElement) || !article.contains(target)) return;
      clearHighlight();
      // 同じ引用に続けて移ったときも、アニメーションを最初からやり直すため、外してから付け直す前に描き直させる。
      void target.offsetWidth;
      target.classList.add('citation-highlight');
      highlighted = {
        el: target,
        handle: setTimer(() => {
          target.classList.remove('citation-highlight');
          highlighted = null;
        }, CITATION_HIGHLIGHT_MS),
      };
      // 続く Tab を引用の位置から進めるため、引用にフォーカスを移す。そのフォーカスではカードを開かない。
      // スクロールはハッシュでの移動に任せる（scroll-margin-top で上部のバーの下に置くため）。
      refocusing = true;
      target.focus({ preventScroll: true });
      refocusing = false;
    },
    { signal },
  );
  search.addEventListener('click', close, { signal });
  // 押してもカードは閉じず、結果をボタンの文言で短い間だけ知らせる（「TeX をコピー」と同じ）。
  copy.addEventListener(
    'click',
    () => {
      const item = current === null ? null : referenceItem(current, article);
      if (item === null) return;
      writeText(citationText(item)).then(
        () => {
          showCopyResult(COPIED_LABEL);
        },
        () => {
          // 失敗の理由はコンソールにだけ出す（項目の文は出さない。docs/dev/security.md「秘密情報」）。
          console.warn('pdf2html: 引用をクリップボードに書けなかった');
          showCopyResult(COPY_FAILED_LABEL);
        },
      );
    },
    { signal },
  );

  article.addEventListener(
    'focusin',
    (event) => {
      if (pressing || refocusing) return;
      const link = citationLink(event.target, article);
      if (link === null) return;
      open(link);
      if (link === current) heldByFocus = true;
    },
    { signal },
  );
  article.addEventListener(
    'focusout',
    (event) => {
      if (current === null || event.target !== current) return;
      if (event.relatedTarget instanceof Node && card.contains(event.relatedTarget)) return;
      close();
    },
    { signal },
  );
  // 開いたまま画面の幅が変わったら、画面の内に置き直す（CSS は幅だけを縮めるので、前の left のままでは外に出うる）。
  doc.defaultView?.addEventListener(
    'resize',
    () => {
      if (current !== null) position(current);
    },
    { signal },
  );
  // カードは body の末尾にあるので、Tab の既定の並びでは引用からカードに入れない。
  // 引用 → 「項目へ移動」か「本文の引用へ移動」 →「Google Scholar で検索」→「引用をコピー」→ 引用の次、の順に移し、キーボードだけで使えるようにする。
  const moveByTab = (event: KeyboardEvent, link: HTMLElement): void => {
    const active = doc.activeElement;
    const links = Array.from(card.querySelectorAll<HTMLElement>('a[href], button')).filter((a) => !a.hidden);
    const first = links[0];
    const last = links[links.length - 1];
    if (first === undefined || last === undefined) return;
    let target: HTMLElement | null = null;
    if (!event.shiftKey && active === link) target = first;
    else if (event.shiftKey && active === first) target = link;
    else if (!event.shiftKey && active === last) target = nextFocusable(link, card);
    if (target === null) return;
    event.preventDefault();
    target.focus();
  };
  // マウスで開いたカードの「項目へ移動」に、キーボードでフォーカスが来たときも、フォーカスが残る間は閉じない。
  card.addEventListener(
    'focusin',
    () => {
      if (pressing || current === null) return;
      cancelClose();
      heldByFocus = true;
    },
    { signal },
  );
  // カードは本文の外にあるので、カードからフォーカスが出たときは本文の focusout に届かない。カードの側で受ける。
  card.addEventListener(
    'focusout',
    (event) => {
      if (current === null) return;
      const next = event.relatedTarget;
      if (next instanceof Node && (card.contains(next) || current.contains(next))) return;
      close();
    },
    { signal },
  );
  doc.addEventListener(
    'keydown',
    (event) => {
      if (event.key === 'Tab' && current !== null) {
        moveByTab(event, current);
        return;
      }
      if (event.key !== 'Escape' || current === null) return;
      const link = current;
      const focusInCard = doc.activeElement !== null && card.contains(doc.activeElement);
      close();
      if (!focusInCard) return;
      refocusing = true;
      link.focus();
      refocusing = false;
    },
    { signal },
  );

  return () => {
    close();
    clearHighlight();
    abort.abort();
    card.remove();
    unlinkLabels();
    unassignCitationIds();
  };
}
