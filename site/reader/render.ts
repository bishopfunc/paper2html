// reader が受け取った中身を確かめ、差し込む本文と目次を組み立てる（設計書 6 章「viewer と reader」の「reader での検査」、
// 9 章「reader」、ADR-0008）。DOM の Document を引数で受け取り、chrome の API には触らない（jsdom の単体テストで確かめるため）。

import katex from 'katex';
import { createCopyTexButton } from '../../extension/src/shared/dom/copy-tex.ts';
import { checkAllowedHtml, type AllowlistExtension } from '../../extension/src/shared/dom/html-check.ts';
import { SECTION_ID } from '../../extension/src/shared/html-allowlist.ts';
import {
  READER_IMAGE_ID,
  type ReaderDocument,
  type ReaderImage,
  type TocEntry,
} from '../../extension/src/shared/reader-messages.ts';

/** data-tex の値のバイト数の上限（UTF-8。設計書 6 章「reader での検査」）。 */
export const MAX_TEX_BYTES = 64 * 1024;

const encoder = new TextEncoder();

/** 画像の枠（数式か図の枠）か。 */
function isFrame(el: Element | null): boolean {
  return el !== null && (el.hasAttribute('data-math') || el.hasAttribute('data-figure'));
}

/**
 * reader がコアの許可リストに足す規則（reader-messages.ts の冒頭の決まり）。
 * - img は data-reader-image と alt の 2 つの属性だけを持ち、数式か図の枠の唯一の子であるものだけ。
 *   src を持たないので、検査の時点でどこにも要求を出さない。src は reader が作った blob: の URL だけを入れる。
 * - data-tex は data-math を持つ要素にだけ、UTF-8 で 64 KB 以下のものを許す。
 */
export const READER_ALLOWLIST: AllowlistExtension = {
  allowsElement(el) {
    if (el.localName !== 'img' || el.attributes.length !== 2) return false;
    const id = el.getAttribute('data-reader-image');
    if (id === null || !READER_IMAGE_ID.test(id) || !el.hasAttribute('alt')) return false;
    const parent = el.parentElement;
    return isFrame(parent) && parent?.childNodes.length === 1;
  },
  allowsAttribute(el, name, value) {
    if (name !== 'data-tex' || !el.hasAttribute('data-math')) return false;
    return value.length <= MAX_TEX_BYTES && encoder.encode(value).length <= MAX_TEX_BYTES;
  },
};

/**
 * 本文の html を確かめる。許可リストの外のものがあるか、data-reader-image と images の id が 1 対 1 に
 * 対応しない（画像のない参照、どこからも指されない画像）なら null。
 */
export function checkReaderHtml(
  html: string,
  images: readonly ReaderImage[],
  doc: Document,
): DocumentFragment | null {
  const fragment = checkAllowedHtml(html, doc, READER_ALLOWLIST);
  if (fragment === null) return null;
  const ids = new Set(images.map((image) => image.id));
  const referenced = new Set<string>();
  for (const img of fragment.querySelectorAll('img[data-reader-image]')) {
    const id = img.getAttribute('data-reader-image') ?? '';
    if (!ids.has(id)) return null;
    referenced.add(id);
  }
  return referenced.size === ids.size ? fragment : null;
}

/** base64 をバイト列に戻す。形は parseReaderDocumentResponse が確かめ終えている。 */
export function decodeBase64(data: string): Uint8Array<ArrayBuffer> {
  const binary = atob(data);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/**
 * 本文の img に、images から作った blob: の URL を入れる。作った URL の一覧を返す。
 * 画像の型は parseReaderDocumentResponse が image/webp か image/png に限っている。
 * 表示の幅は images の width（viewer で描いたときの表示の幅）にする。画像の画素数からは逆算しない。
 * 元の画素数で頭打ちにした図は、画素数が表示の幅 × devicePixelRatio より小さく、逆算すると viewer より小さくなるため。
 * <template> の中身は画像を読み込まない不活性な文書にあるので、本文を文書に差し込んだ後に呼ぶ。
 */
export function attachImages(
  root: ParentNode,
  images: readonly ReaderImage[],
  createObjectUrl: (blob: Blob) => string,
): string[] {
  const byId = new Map<string, { url: string; width: number }>();
  for (const image of images) {
    const url = createObjectUrl(new Blob([decodeBase64(image.data)], { type: image.type }));
    byId.set(image.id, { url, width: image.width });
  }
  for (const img of root.querySelectorAll<HTMLImageElement>('img[data-reader-image]')) {
    const entry = byId.get(img.dataset['readerImage'] ?? '');
    if (entry === undefined) continue;
    const frame = img.parentElement;
    const isMath = frame?.hasAttribute('data-math') === true;
    img.className = isMath ? 'reader-math-image' : 'region-image';
    img.decoding = 'async';
    const width = `${String(entry.width)}px`;
    if (isMath) {
      // 高さは CSS の height: auto で縦横の比から決め、列より広いときに max-width で縮んでも比を保つ。
      img.style.width = width;
    } else if (frame !== null) {
      // 図は列の幅に収め、viewer で表示した幅より広げない。
      frame.style.maxWidth = width;
    }
    img.src = entry.url;
  }
  return [...byId.values()].map((entry) => entry.url);
}

/**
 * KaTeX の設定。viewer の katexOptions（extension/src/viewer/render-math.ts）と同じにする。
 * viewer で throwOnError: true で描けた TeX だけが data-tex で届くので、同じ設定なら reader でも描ける。
 * 同じであることは extension/test/reader-site.test.ts が確かめる。
 */
export function readerKatexOptions(display: boolean): katex.KatexOptions {
  return {
    displayMode: display,
    output: 'htmlAndMathml',
    throwOnError: true,
    trust: false,
    strict: 'error',
    maxSize: 10,
    maxExpand: 1000,
    macros: {},
  };
}

/** 「TeX をコピー」が押されたときに呼ぶ関数（createCopyTex で作ったもの）。 */
export type OnCopyTex = (tex: string, button: HTMLButtonElement) => void;

/**
 * data-tex を持つ数式の要素に、KaTeX で数式を描く。描けなければ TeX をそのまま文字として出す。
 * 翻訳の拡張が数式を訳して壊さないよう、数式の要素には translate="no" と notranslate のクラスを付ける。
 * 描けた別行数式の後ろには、viewer と同じ「TeX をコピー」のボタンを置く（設計書 9 章「reader」、ADR-0010）。
 * ボタンは検査の後に reader が作る DOM で、受け取った html には入れない。
 */
export function renderReaderMath(fragment: DocumentFragment, onCopy: OnCopyTex): void {
  for (const el of fragment.querySelectorAll<HTMLElement>('[data-math]')) {
    el.translate = false;
    el.classList.add('notranslate');
    const tex = el.dataset['tex'];
    if (tex === undefined) continue;
    const display = el.classList.contains('math-display');
    try {
      katex.render(tex, el, readerKatexOptions(display));
    } catch {
      // KaTeX の版の違いなどで描けなければ、数式を落とさず TeX を文字で出す（設計書 6 章「reader での検査」）。
      el.textContent = tex;
      continue;
    }
    if (display) el.after(createCopyTexButton(el.ownerDocument, tex, onCopy));
  }
}

/** 目次の深さ（1〜3）。範囲の外は近いほうにそろえる（viewer の document-view.ts と同じ）。 */
function tocLevel(level: number): number {
  return Number.isInteger(level) ? Math.min(3, Math.max(1, level)) : 1;
}

/**
 * 目次の一覧を作る。リンク先の ID が本文にある項目だけを並べる（設計書 9 章「reader」）。項目がなければ null。
 * 見出しは textContent で入れる。
 */
export function buildReaderToc(
  toc: readonly TocEntry[],
  article: ParentNode,
  doc: Document,
): HTMLOListElement | null {
  const ids = new Set<string>();
  for (const el of article.querySelectorAll('[id]')) ids.add(el.id);
  const list = doc.createElement('ol');
  list.className = 'toc-list';
  for (const entry of toc) {
    if (!SECTION_ID.test(entry.id) || !ids.has(entry.id)) continue;
    const item = doc.createElement('li');
    item.className = `toc-item toc-level-${String(tocLevel(entry.level))}`;
    const link = doc.createElement('a');
    link.className = 'toc-link';
    link.href = `#${entry.id}`;
    if (entry.number !== '') {
      const number = doc.createElement('span');
      number.className = 'toc-number';
      number.textContent = entry.number;
      link.append(number, ' ');
    }
    link.append(entry.text);
    item.append(link);
    list.append(item);
  }
  return list.childElementCount === 0 ? null : list;
}

/** 組み立てた本文と目次。 */
export interface ReaderView {
  article: DocumentFragment;
  toc: HTMLOListElement | null;
}

/**
 * 中身から本文と目次を組み立てる。html が検査を通らなければ null（13 章「reader が中身を受け取れない」）。
 * 本文はまだ文書に入れていない DocumentFragment で返す。画像は差し込んだ後に attachImages で入れる。
 */
export function buildReaderView(readerDoc: ReaderDocument, doc: Document, onCopy: OnCopyTex): ReaderView | null {
  const article = checkReaderHtml(readerDoc.html, readerDoc.images, doc);
  if (article === null) return null;
  renderReaderMath(article, onCopy);
  const toc = buildReaderToc(readerDoc.toc, article, doc);
  return { article, toc };
}
