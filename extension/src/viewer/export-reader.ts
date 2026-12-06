// 「Web ページとして開く」で GitHub Pages の reader に渡す中身（ReaderDocument）を、変換の出力と描いた画像から組み立てる（ADR-0008）。
// 本文は、画面の DOM（KaTeX の出力や「TeX をコピー」のボタンを含む）を写さず、コアの html を確かめ直したものから作る。
// 渡す形の決まりは extension/src/shared/reader-messages.ts の先頭にある。

import type { ConvertOutput } from '../shared/convert.ts';
import { paperSizes } from '../shared/paper-sizes.ts';
import {
  isImageWidth,
  MAX_READER_IMAGE_BYTES,
  MAX_READER_IMAGE_WIDTH,
  MAX_READER_IMAGES,
  MAX_READER_TOTAL_BYTES,
  parseReaderDocument,
  type ReaderDocument,
  type ReaderImage,
  type ReaderImageType,
} from '../shared/reader-messages.ts';
import { SECTION_ID } from '../shared/html-allowlist.ts';
import { checkHtml } from './check-html.ts';
import { tocLevel } from './document-view.ts';
import { regionFailureMessage } from './errors.ts';
import { MATH_IMAGE_ALT, type RenderedRegion } from './regions.ts';

export type ExportResult = { ok: true; doc: ReaderDocument } | { ok: false; reason: 'invalid-html' | 'too-large' };

/** 言語を推定するときに読む本文の文字数。長い論文の全文を数えないため。 */
const LANG_SAMPLE_CHARS = 100_000;
/** btoa に渡す 1 回ぶんのバイト数。String.fromCharCode の引数の数の上限を超えないため。 */
const BASE64_CHUNK = 0x8000;

/**
 * 本文の言語を推定する（<html lang> に入れ、翻訳の拡張が元の言語を知るため）。
 * コアは言語を出さないので、文字（ひらがな、カタカナ、漢字、ラテン文字）のうち、ひらがな、カタカナ、漢字が
 * 1 割以上なら ja、そうでなければ en とする（設計書 6 章「viewer と reader」の lang の初期値）。
 */
export function detectLang(text: string): string {
  const sample = text.slice(0, LANG_SAMPLE_CHARS);
  const japanese = sample.match(/[぀-ヿ一-鿿]/g)?.length ?? 0;
  const latin = sample.match(/[A-Za-z]/g)?.length ?? 0;
  return japanese > 0 && japanese * 10 >= japanese + latin ? 'ja' : 'en';
}

/** バイト列を base64 にする。 */
export function toBase64(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += BASE64_CHUNK) {
    binary += String.fromCharCode(...bytes.subarray(i, i + BASE64_CHUNK));
  }
  return btoa(binary);
}

function startsWith(bytes: Uint8Array, prefix: readonly number[], offset = 0): boolean {
  return prefix.every((b, i) => bytes[offset + i] === b);
}

/** 描いた Blob の型と先頭のバイト列が、渡せる画像（WebP か PNG）か。reader も同じ形を確かめる。 */
function imageType(blob: Blob, bytes: Uint8Array): ReaderImageType | null {
  if (blob.type === 'image/png' && startsWith(bytes, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) {
    return 'image/png';
  }
  if (blob.type === 'image/webp' && startsWith(bytes, [0x52, 0x49, 0x46, 0x46]) && startsWith(bytes, [0x57, 0x45, 0x42, 0x50], 8)) {
    return 'image/webp';
  }
  return null;
}

/** 上限（設計書 6 章「上限」）を超えたことを知らせる。buildReaderDocument が too-large にする。 */
class TooLargeError extends Error {}

/** base64 にしたときの文字数（= の詰め物を含む）。 */
function base64Length(bytes: number): number {
  return Math.ceil(bytes / 3) * 4;
}

/**
 * 渡す画像の id（img-N）を振り、base64 にしてためる。描けなかったか、型が渡せない画像なら null。
 * 1 枚の大きさ、枚数、base64 の文字数の合計が上限を超えたら、TooLargeError を投げて残りを base64 にしない。
 * viewer では描けた図を、reader で黙って「描けませんでした」にせず、13 章「reader に渡す中身が上限を超える」にするため。
 * 合計は 1 枚ずつ足して確かめ、すべてを base64 にしてから大きすぎると分かる（最悪で数 GB の文字列を作る）ことを避ける。
 */
class ImageCollector {
  readonly images: ReaderImage[] = [];
  private base64Total = 0;

  async add(region: RenderedRegion | undefined): Promise<string | null> {
    const blob = region?.blob ?? null;
    if (blob === null) return null;
    // 上限を超える幅は上限に縮める。0 以下や有限でない幅は、描く画素数を決められず描かれないので、ここには来ない。
    const width = Math.min(region?.displayWidth ?? Number.NaN, MAX_READER_IMAGE_WIDTH);
    if (!isImageWidth(width)) return null;
    if (blob.size > MAX_READER_IMAGE_BYTES || this.images.length >= MAX_READER_IMAGES) throw new TooLargeError();
    // base64 の文字数は Blob の大きさから決まるので、読む前に合計を確かめる。
    const length = base64Length(blob.size);
    if (this.base64Total + length > MAX_READER_TOTAL_BYTES) throw new TooLargeError();
    const bytes = new Uint8Array(await blob.arrayBuffer());
    const type = imageType(blob, bytes);
    if (type === null) return null;
    const id = `img-${String(this.images.length)}`;
    this.images.push({ id, type, data: toBase64(bytes), width });
    this.base64Total += length;
    return id;
  }
}

/** 枠の中身を、渡す画像の <img> か、描けなかったときの文言にする。 */
function fillFrame(frame: HTMLElement, id: string | null, alt: string, label: 'figure' | 'table' | 'math'): void {
  if (id === null) {
    // 文言は文字だけで入れる（reader の許可リストに要素を足さないため）。
    frame.replaceChildren(regionFailureMessage(label));
    return;
  }
  const img = frame.ownerDocument.createElement('img');
  img.setAttribute('data-reader-image', id);
  // alt は PDF から来た生の文字列なので、DOM のプロパティで入れる（設計書 5 章）。
  img.alt = alt;
  frame.replaceChildren(img);
}

/**
 * reader に渡す中身を組み立てる。
 * @param regions RegionRenderer.renderAll の結果。数式の結果があれば、その数式は画像にしたもの。
 */
export async function buildReaderDocument(
  output: ConvertOutput,
  regions: readonly RenderedRegion[],
  doc: Document,
): Promise<ExportResult> {
  const fragment = checkHtml(output.html, doc);
  if (fragment === null) return { ok: false, reason: 'invalid-html' };
  const figureRegions = new Map<number, RenderedRegion>();
  const mathRegions = new Map<number, RenderedRegion>();
  for (const r of regions) (r.kind === 'figure' ? figureRegions : mathRegions).set(r.index, r);
  const collector = new ImageCollector();
  // 言語は、描けなかった図の失敗の文言（日本語）を入れる前の本文で数える。英語の論文が ja にならないため。
  const lang = detectLang(`${output.title}\n${fragment.textContent}`);

  try {
    for (const el of fragment.querySelectorAll<HTMLElement>('[data-math]')) {
      const index = Number(el.dataset['math']);
      const item = output.math[index];
      if (item === undefined) continue;
      if (mathRegions.has(index)) {
        fillFrame(el, await collector.add(mathRegions.get(index)), MATH_IMAGE_ALT, 'math');
      } else if (item.tex !== null) {
        el.setAttribute('data-tex', item.tex);
      }
    }
    for (const el of fragment.querySelectorAll<HTMLElement>('[data-figure]')) {
      const index = Number(el.dataset['figure']);
      const figure = output.figures[index];
      const label = figure?.kind === 'table' ? 'table' : 'figure';
      const id = figure !== undefined && figure.index === index ? await collector.add(figureRegions.get(index)) : null;
      fillFrame(el, id, figure?.alt ?? '', label);
    }
  } catch (e) {
    if (e instanceof TooLargeError) return { ok: false, reason: 'too-large' };
    throw e;
  }

  const box = doc.createElement('div');
  box.append(fragment);
  const candidate: ReaderDocument = {
    title: output.title,
    authors: output.authors,
    authorRows: output.authorRows,
    lang,
    // 目次は viewer の目次（buildToc）と同じく、ID の形が合う項目だけを、深さを 1〜3 にそろえて渡す。
    toc: output.toc
      .filter((t) => SECTION_ID.test(t.id))
      .map((t) => ({ id: t.id, level: tocLevel(t.level), number: t.number, text: t.text })),
    html: box.innerHTML,
    sizes: paperSizes(output.fontSizes),
    images: collector.images,
  };
  // reader と同じ検査を先に通し、通らない中身（大きすぎる、目次の形が違う）は渡さない。
  const checked = parseReaderDocument(candidate);
  return checked === null ? { ok: false, reason: 'too-large' } : { ok: true, doc: checked };
}
