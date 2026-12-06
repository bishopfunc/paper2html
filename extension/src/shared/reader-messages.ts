// viewer と GitHub Pages の reader の間のメッセージの型と、受け取る側の検査（ADR-0008）。
// viewer（拡張のページ）と reader（https://bishopfunc.github.io の静的なページ）の両方が import する。
// DOM と chrome の API に頼らない（抽出 Worker の型検査 tsconfig.worker.json でも読まれ、reader は拡張の外で動くため）。
//
// 渡し方（ADR-0008「渡し方」、ADR-0010）：
// 1. viewer は図と画像にする数式をすべて描き終えてから、鍵（128 ビットの乱数を小文字の 16 進 32 文字にしたもの）を作り、
//    buildReaderUrl(拡張の ID, 鍵) の URL を新しいタブで開く。
// 2. reader は parseReaderFragment(location.hash) で拡張の ID と鍵を取り出し、
//    chrome.runtime.sendMessage(ext, { type: 'getDocument', key }) を送る。
// 3. viewer は chrome.runtime.onMessageExternal で受け、送り手のオリジンが READER_ORIGIN で、
//    URL のパスが READER_BASE_PATH で始まり、鍵が合い、KEY_TTL_MS の内のときだけ、1 回だけ { type: 'document', doc } を返す。
//    使い終えたか期限の切れた鍵には { type: 'unavailable' } を返す。
//    知らない鍵には応答しない。viewer のタブが複数あると、どの viewer にも同じメッセージが届き、
//    鍵を持たない viewer が先に応答すると、鍵を持つ viewer の応答が捨てられるため。
//    そのため reader は、応答が undefined のとき、sendMessage が拒否されたとき（viewer が開いていない、
//    応答がないまま閉じた）、parseReaderDocumentResponse が null を返したときも、unavailable と同じに扱う。
// 4. reader は中身を検査して表示し終えたら、{ type: 'documentShown', key } を 1 回だけ送り、応答は待たない（ADR-0010）。
//    viewer は、送り手が reader で、document を返した鍵で、返してから DOCUMENT_SHOWN_TTL_MS の内の最初の 1 回だけ、
//    自分のタブを閉じる。応答は返さない。getDocument に応答した直後に閉じないのは、大きい応答が届き切る前に
//    送り手を閉じたときの動きを Chrome の文書が保証しておらず、reader の検査で落ちたときにも viewer が消えるため。
//
// 数式の渡し方（決定）：KaTeX で描いた HTML ではなく TeX を渡し、reader が同梱の KaTeX で描き直す。
// KaTeX の出力（span、svg、MathML と style 属性）を許可リストに入れると、検査する範囲が大きく広がるため。
// - KaTeX で描けた数式は、コアの数式の要素（class が math-inline か math-display で、data-math を持つ要素）に、
//   data-tex="<TeX>" を足して渡す。子は持たない。
//   reader は、class で別行かインラインかを決め、viewer と同じ KaTeX の設定（render-math.ts の katexOptions）で描く。
//   viewer の設定は throwOnError: true なので、viewer で描けた TeX は reader でも描ける。
//   reader は、版の違いなどで描けなかったときに、例外を捕まえて TeX をそのまま文字として出す。trust は有効にしない。
// - 画像にした数式と、図と画像にする表は、それぞれの枠（data-math か data-figure を持つ要素）の唯一の子として
//   <img data-reader-image="img-N" alt="…"> を入れて渡す。src は持たない。
//   reader は、images の同じ id の項目から blob の URL を作り、src に入れる。
//   表示の幅は images の width（viewer で描いたときの表示の幅）にする。画素数からは逆算しない。
//   元の画素数で頭打ちにした図は、画素数が表示の幅 × devicePixelRatio より小さく、逆算すると viewer より小さくなるため。
// - 描けなかった図と数式の枠には、子として失敗の文言（regionFailureMessage の文字列）を文字だけで入れる。
// - viewer だけのもの（「TeX をコピー」のボタン、図の枠の style）は渡さない。
// reader の許可リストは、コアの許可リスト（html-allowlist.ts）に、数式の要素の data-tex と、
// 上の img（属性は data-reader-image と alt だけ）を足したものにする。

import { SECTION_ID } from './html-allowlist.ts';
import type { AuthorCellOutput, AuthorLineOutput, AuthorPartOutput, AuthorRowOutput, TocOutput } from './convert.ts';
import { MAX_RENDER_PX } from './limits.ts';
import { DEFAULT_PAPER_SIZES, parsePaperSizes, type PaperSizes } from './paper-sizes.ts';

/** reader のオリジン。 */
export const READER_ORIGIN = 'https://bishopfunc.github.io';
/**
 * reader のパス。manifest の externally_connectable.matches はこのパスの下（/paper2html/reader/*）だけにする。
 * 同じリポジトリのほかのページから chrome.runtime を使えないようにし、拡張が入っていることも知られないようにするため。
 */
export const READER_BASE_PATH = '/paper2html/reader/';
export const READER_URL = READER_ORIGIN + READER_BASE_PATH;
/** 鍵の期限（ミリ秒。ADR-0008 の初期値）。 */
export const KEY_TTL_MS = 60_000;
/** document を返してから documentShown を受け付ける期限（ミリ秒。ADR-0010 の初期値）。 */
export const DOCUMENT_SHOWN_TTL_MS = 60_000;

// --- 上限（設計書 6 章「上限」。1 MB は 1024 × 1024 バイトとする。limits.ts と同じ） ---
// Chrome は拡張のメッセージを JSON にして渡し、1 通の上限は 64 MiB である（設計書 6 章「上限」の根拠の段落）。
// JSON にすると文字列の " と \ が 2 文字になるので、html と題名、著者、目次の 13 MB は最悪で 26 MB になり、
// 残りの画像（base64）の 27 MB と合わせても 53 MB で、64 MiB に収まる。

/** 本文の HTML のバイト数（UTF-8）。 */
export const MAX_READER_HTML_BYTES = 12 * 1024 * 1024;
/** 題名、著者、著者の欄の格子の部分、目次の文字列（id、number、text）の合計のバイト数（UTF-8）。 */
export const MAX_READER_META_BYTES = 1 * 1024 * 1024;
/** 画像の数。 */
export const MAX_READER_IMAGES = 1000;
/** 画像 1 枚のバイト数（base64 を戻したあと）。合計の上限を 1 枚で使い切らないように置く。 */
export const MAX_READER_IMAGE_BYTES = 8 * 1024 * 1024;
/** 合計のバイト数（題名、著者、目次の文字列と HTML の UTF-8 のバイト数と、画像の base64 の文字数の和）。 */
export const MAX_READER_TOTAL_BYTES = 40 * 1024 * 1024;
/**
 * 画像の表示の幅（CSS px）の上限。表示の幅は本文の列か数式の枠の幅で、ふつうはこれよりずっと小さい。
 * 描く画素数の上限と同じ値にし、viewer はこれを超える幅をこの値に縮めて渡す。
 */
export const MAX_READER_IMAGE_WIDTH = MAX_RENDER_PX;
/** 目次の項目の数。項目ごとの検査の回数を抑えるため（設計書の上限の表にはない、検査の手間の上限）。 */
export const MAX_READER_TOC_ENTRIES = 10_000;
/** 著者の欄の格子の段、セル、行、部分の数の合計。目次の項目の数と同じく、検査の回数を抑えるため。 */
export const MAX_READER_AUTHOR_NODES = 10_000;

/** reader が中身を求めるメッセージ。 */
export interface GetDocumentRequest {
  type: 'getDocument';
  key: string;
}

/** reader が表示し終えたことを viewer に知らせるメッセージ（ADR-0010）。viewer は応答しない。 */
export interface DocumentShownMessage {
  type: 'documentShown';
  key: string;
}

/** reader から viewer へのメッセージ。 */
export type ReaderToViewerMessage = GetDocumentRequest | DocumentShownMessage;

/** 目次の項目（コアの出力と同じ形）。 */
export type TocEntry = TocOutput;

/** 渡す画像の型。viewer と抽出 Worker の間で許す型と同じ（設計書 6 章「viewer と抽出 Worker」）。 */
export type ReaderImageType = 'image/webp' | 'image/png';

export interface ReaderImage {
  /** img-N（N は 0 から）。本文の data-reader-image の値。 */
  id: string;
  type: ReaderImageType;
  /** 画像のバイト列の base64（改行なし、= の詰め物あり）。 */
  data: string;
  /** viewer で描いたときの表示の幅（CSS px。0 より大きく MAX_READER_IMAGE_WIDTH 以下）。 */
  width: number;
}

/** reader に渡す中身。title、authors、authorRows の text、toc の text は PDF から来た生の文字列で、reader は textContent で入れる。 */
export interface ReaderDocument {
  title: string;
  /** 上部のバーに出す著者の文字列。 */
  authors: string;
  /** 題名の見出しに出す著者の欄の格子（コアの authorRows と同じ形）。 */
  authorRows: AuthorRowOutput[];
  /** 本文の言語（小文字の 2〜3 文字。<html lang> に入れる）。 */
  lang: string;
  toc: TocEntry[];
  /** 本文の HTML（上の決まりの形）。reader は許可リストで確かめてから差し込む。 */
  html: string;
  /** viewer が決めた字の大きさ（設計書 9 章「字と図の大きさ」）。 */
  sizes: PaperSizes;
  images: ReaderImage[];
}

export type GetDocumentResponse = { type: 'document'; doc: ReaderDocument } | { type: 'unavailable' };

const KEY = /^[0-9a-f]{32}$/;
const EXTENSION_ID = /^[a-p]{32}$/;
export const READER_IMAGE_ID = /^img-\d{1,4}$/;
const LANG = /^[a-z]{2,3}$/;
// 繰り返しの中にグループを置くと、長い値で V8 の正規表現がスタックを使い果たすので、文字の集合だけで書き、
// 長さが 4 の倍数であることは別に確かめる。
const BASE64 = /^[A-Za-z0-9+/]*={0,2}$/;

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

/** 自分のキーだけを読む（__proto__ などを値とみなさない）。 */
function own(o: Record<string, unknown>, key: string): unknown {
  return Object.hasOwn(o, key) ? o[key] : undefined;
}

/** オブジェクトのキーが、許したものだけか。 */
function hasOnlyKeys(o: Record<string, unknown>, keys: readonly string[]): boolean {
  return Object.keys(o).every((k) => keys.includes(k));
}

const encoder = new TextEncoder();

function utf8Bytes(s: string): number {
  return encoder.encode(s).length;
}

export function isReaderKey(s: unknown): s is string {
  return typeof s === 'string' && KEY.test(s);
}

/** 拡張の ID の形（a〜p の 32 文字）か。ストアの ID と手元で読み込んだ ID のどちらも通す（ADR-0008）。 */
export function isExtensionId(s: unknown): s is string {
  return typeof s === 'string' && EXTENSION_ID.test(s);
}

/** reader からの要求を確かめる。形が違えば null。 */
export function parseGetDocumentRequest(data: unknown): GetDocumentRequest | null {
  if (!isRecord(data) || !hasOnlyKeys(data, ['type', 'key'])) return null;
  if (own(data, 'type') !== 'getDocument') return null;
  const key = own(data, 'key');
  return isReaderKey(key) ? { type: 'getDocument', key } : null;
}

/** 表示し終えた知らせを確かめる。形が違えば null。 */
export function parseDocumentShownMessage(data: unknown): DocumentShownMessage | null {
  if (!isRecord(data) || !hasOnlyKeys(data, ['type', 'key'])) return null;
  if (own(data, 'type') !== 'documentShown') return null;
  const key = own(data, 'key');
  return isReaderKey(key) ? { type: 'documentShown', key } : null;
}

/** reader からのメッセージ（getDocument か documentShown）を確かめる。どちらの形でもなければ null。 */
export function parseReaderToViewerMessage(data: unknown): ReaderToViewerMessage | null {
  return parseGetDocumentRequest(data) ?? parseDocumentShownMessage(data);
}

/** base64 を戻したときのバイト数。 */
export function base64DecodedBytes(data: string): number {
  const padding = data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0;
  return (data.length / 4) * 3 - padding;
}

/** base64 の先頭を戻したバイト列が、宣言した型の画像の先頭の形に合うか。 */
function hasImageSignature(type: ReaderImageType, data: string): boolean {
  if (data.length < 16) return false;
  const head = atob(data.slice(0, 16));
  if (type === 'image/png') return head.startsWith('\x89PNG\r\n\x1a\n');
  return head.startsWith('RIFF') && head.slice(8, 12) === 'WEBP';
}

/**
 * 著者の欄の格子を確かめ、写しと部分の文字列の UTF-8 のバイト数を返す。
 * 形が違うか、段、セル、行、部分の数の合計が MAX_READER_AUTHOR_NODES を、文字列が MAX_READER_META_BYTES を超えれば null。
 */
function parseAuthorRows(v: unknown): { rows: AuthorRowOutput[]; bytes: number } | null {
  let nodes = 0;
  let bytes = 0;
  // 配列の長さを先に数え、上限を超える配列の中身を読まない。
  const take = (a: unknown): a is unknown[] => {
    if (!Array.isArray(a)) return false;
    nodes += a.length;
    return nodes <= MAX_READER_AUTHOR_NODES;
  };
  if (!take(v)) return null;
  const rows: AuthorRowOutput[] = [];
  for (const r of v) {
    if (!isRecord(r) || !hasOnlyKeys(r, ['cells'])) return null;
    const cellsRaw = own(r, 'cells');
    if (!take(cellsRaw)) return null;
    const cells: AuthorCellOutput[] = [];
    for (const c of cellsRaw) {
      if (!isRecord(c) || !hasOnlyKeys(c, ['lines'])) return null;
      const linesRaw = own(c, 'lines');
      if (!take(linesRaw)) return null;
      const lines: AuthorLineOutput[] = [];
      for (const l of linesRaw) {
        if (!isRecord(l) || !hasOnlyKeys(l, ['bold', 'italic', 'mono', 'parts'])) return null;
        const bold = own(l, 'bold');
        const italic = own(l, 'italic');
        const mono = own(l, 'mono');
        const partsRaw = own(l, 'parts');
        if (typeof bold !== 'boolean' || typeof italic !== 'boolean' || typeof mono !== 'boolean') return null;
        if (!take(partsRaw)) return null;
        const parts: AuthorPartOutput[] = [];
        for (const p of partsRaw) {
          if (!isRecord(p) || !hasOnlyKeys(p, ['text', 'mark'])) return null;
          const text = own(p, 'text');
          const mark = own(p, 'mark');
          if (typeof text !== 'string' || typeof mark !== 'boolean') return null;
          // 長さ（UTF-16 の単位）は UTF-8 のバイト数以下なので、エンコードする前に長さで落とす。
          if (text.length > MAX_READER_META_BYTES) return null;
          bytes += utf8Bytes(text);
          if (bytes > MAX_READER_META_BYTES) return null;
          parts.push({ text, mark });
        }
        lines.push({ bold, italic, mono, parts });
      }
      cells.push({ lines });
    }
    rows.push({ cells });
  }
  return { rows, bytes };
}

function parseTocEntry(v: unknown): TocEntry | null {
  if (!isRecord(v) || !hasOnlyKeys(v, ['id', 'level', 'number', 'text'])) return null;
  const id = own(v, 'id');
  const level = own(v, 'level');
  const number = own(v, 'number');
  const text = own(v, 'text');
  if (typeof id !== 'string' || !SECTION_ID.test(id)) return null;
  if (typeof level !== 'number' || !Number.isInteger(level) || level < 1 || level > 6) return null;
  if (typeof number !== 'string' || typeof text !== 'string') return null;
  return { id, level, number, text };
}

/** 画像の表示の幅として使える値（0 より大きく MAX_READER_IMAGE_WIDTH 以下の有限の数）か。 */
export function isImageWidth(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v) && v > 0 && v <= MAX_READER_IMAGE_WIDTH;
}

function parseImage(v: unknown, seen: Set<string>): ReaderImage | null {
  if (!isRecord(v) || !hasOnlyKeys(v, ['id', 'type', 'data', 'width'])) return null;
  const id = own(v, 'id');
  const type = own(v, 'type');
  const data = own(v, 'data');
  const width = own(v, 'width');
  if (typeof id !== 'string' || !READER_IMAGE_ID.test(id) || seen.has(id)) return null;
  if (type !== 'image/webp' && type !== 'image/png') return null;
  if (!isImageWidth(width)) return null;
  if (typeof data !== 'string' || data.length % 4 !== 0) return null;
  // 大きさを先に確かめ、上限を超える値を正規表現にかけない。
  if (base64DecodedBytes(data) > MAX_READER_IMAGE_BYTES || !BASE64.test(data)) return null;
  if (!hasImageSignature(type, data)) return null;
  seen.add(id);
  return { id, type, data, width };
}

/** 中身を確かめる。形か大きさが違えば null。 */
export function parseReaderDocument(v: unknown): ReaderDocument | null {
  if (!isRecord(v) || !hasOnlyKeys(v, ['title', 'authors', 'authorRows', 'lang', 'toc', 'html', 'sizes', 'images'])) {
    return null;
  }
  const title = own(v, 'title');
  const authors = own(v, 'authors');
  const lang = own(v, 'lang');
  const tocRaw = own(v, 'toc');
  const html = own(v, 'html');
  const imagesRaw = own(v, 'images');
  // sizes を送らない前の版の拡張からの中身は、これまでの字の大きさで受け取る（設計書 6 章「viewer と reader」の sizes）。
  // reader は main に入るとすぐ公開されるが、拡張は手元でビルドして入れ直すまで前の版のままのため。
  // 移行の処理：拡張を Chrome Web Store に出す前（設計書 16 章 Phase 5）に消し、sizes を必須にしてよい。
  // それまでの利用者は手元でビルドした拡張だけで、入れ直せば sizes を送るため。
  const sizesRaw = own(v, 'sizes');
  const sizes = sizesRaw === undefined ? DEFAULT_PAPER_SIZES : parsePaperSizes(sizesRaw);
  if (sizes === null) return null;
  // authorRows を送らない前の版の拡張からの中身は、空の格子として受け取り、reader は著者の文字列を 1 つの段落で出す
  // （設計書 6 章「viewer と reader」の authorRows）。sizes と同じ理由の移行の処理で、同じく Phase 5 の前に消してよい。
  const authorRowsRaw = own(v, 'authorRows');
  const authorRows = authorRowsRaw === undefined ? { rows: [], bytes: 0 } : parseAuthorRows(authorRowsRaw);
  if (authorRows === null) return null;
  if (typeof title !== 'string' || typeof authors !== 'string') return null;
  if (typeof lang !== 'string' || !LANG.test(lang)) return null;
  if (typeof html !== 'string' || !Array.isArray(tocRaw) || !Array.isArray(imagesRaw)) return null;
  if (tocRaw.length > MAX_READER_TOC_ENTRIES || imagesRaw.length > MAX_READER_IMAGES) return null;
  // 文字列の長さ（UTF-16 の単位）は UTF-8 のバイト数以下なので、エンコードする前に長さで大きすぎるものを落とす。
  if (html.length > MAX_READER_HTML_BYTES || title.length + authors.length > MAX_READER_META_BYTES) return null;
  const htmlBytes = utf8Bytes(html);
  if (htmlBytes > MAX_READER_HTML_BYTES) return null;
  let meta = utf8Bytes(title) + utf8Bytes(authors) + authorRows.bytes;
  if (meta > MAX_READER_META_BYTES) return null;
  let total = meta + lang.length + htmlBytes;
  const toc: TocEntry[] = [];
  for (const raw of tocRaw) {
    const entry = parseTocEntry(raw);
    if (entry === null) return null;
    const bytes = entry.id.length + utf8Bytes(entry.number) + utf8Bytes(entry.text);
    meta += bytes;
    total += bytes;
    if (meta > MAX_READER_META_BYTES || total > MAX_READER_TOTAL_BYTES) return null;
    toc.push(entry);
  }
  const images: ReaderImage[] = [];
  const seen = new Set<string>();
  for (const raw of imagesRaw) {
    const image = parseImage(raw, seen);
    if (image === null) return null;
    total += image.data.length;
    if (total > MAX_READER_TOTAL_BYTES) return null;
    images.push(image);
  }
  return { title, authors, authorRows: authorRows.rows, lang, toc, html, sizes, images };
}

/** viewer の応答を確かめる（reader が使う）。形か大きさが違えば null（unavailable と同じに扱う）。 */
export function parseReaderDocumentResponse(data: unknown): GetDocumentResponse | null {
  if (!isRecord(data)) return null;
  const type = own(data, 'type');
  if (type === 'unavailable') return hasOnlyKeys(data, ['type']) ? { type } : null;
  if (type !== 'document' || !hasOnlyKeys(data, ['type', 'doc'])) return null;
  const doc = parseReaderDocument(own(data, 'doc'));
  return doc === null ? null : { type, doc };
}

/**
 * reader の URL のフラグメント（#ext=<拡張の ID>&key=<鍵>）を読む。先頭の # はあってもなくてもよい。
 * ext と key のほかの項目や、同じ項目の重なりがあれば null。
 */
export function parseReaderFragment(hash: string): { ext: string; key: string } | null {
  if (hash.length > 256) return null;
  const params = new URLSearchParams(hash.startsWith('#') ? hash.slice(1) : hash);
  const keys = [...params.keys()];
  if (keys.length !== 2 || !keys.includes('ext') || !keys.includes('key')) return null;
  const ext = params.get('ext');
  const key = params.get('key');
  if (!isExtensionId(ext) || !isReaderKey(key)) return null;
  return { ext, key };
}

/** reader を開く URL を作る。拡張の ID か鍵の形が違えば例外を投げる（呼び出し側の誤り）。 */
export function buildReaderUrl(extId: string, key: string): string {
  if (!isExtensionId(extId) || !isReaderKey(key)) throw new Error('拡張の ID か鍵の形が違う');
  return `${READER_URL}#ext=${extId}&key=${key}`;
}
