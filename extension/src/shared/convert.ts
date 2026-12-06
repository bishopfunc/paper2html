// コアの convert が返す値と投げる値の型（設計書 5 章「変換の出力」、13 章）。
// 形は crates/pdf2html-wasm/src/lib.rs が作るオブジェクトに合わせる。

/** 1/64 pt の矩形を持つ値。 */
interface WithRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** 数式ごとの出力。 */
export interface MathOutput extends WithRect {
  index: number;
  /** TeX。組み立てに失敗したら null（画像にする）。 */
  tex: string | null;
  display: boolean;
  page: number;
  /** 範囲の幅（本文のフォントサイズを 1000 とした整数）。 */
  width: number;
  /** 範囲の高さ（同上）。 */
  height: number;
  /** 範囲の下端からベースラインまでの高さ（同上）。 */
  depth: number;
}

/** 図と、画像にする表ごとの出力。 */
export interface FigureOutput extends WithRect {
  index: number;
  kind: 'figure' | 'table';
  page: number;
  pixelWidth: number | null;
  pixelHeight: number | null;
  /** キャプションの生の文字列（textContent や alt のプロパティで入れる）。 */
  alt: string;
}

/** 目次の項目。 */
export interface TocOutput {
  /** `sec-` で始まる ID。 */
  id: string;
  level: number;
  number: string;
  text: string;
}

/** 本文、キャプション、HTML の表のフォントサイズ（1/64 pt）。キャプションか HTML の表がなければ null（設計書 5 章「変換の出力」）。 */
export interface FontSizesOutput {
  body: number;
  caption: number | null;
  table: number | null;
}

/** 変換の統計。 */
export interface ConvertStats {
  glyphs: number;
  excluded: number;
  paragraphs: number;
  headings: number;
  displayMath: number;
  inlineMath: number;
  figures: number;
  tables: number;
  references: number;
  mathFailed: number;
}

/** 著者の欄の行の部分。text は生の文字列（textContent で入れる）。mark は右肩の記号か（設計書 5 章「変換の出力」の authorRows）。 */
export interface AuthorPartOutput {
  text: string;
  mark: boolean;
}

/** 著者の欄のセルの 1 行。 */
export interface AuthorLineOutput {
  bold: boolean;
  italic: boolean;
  mono: boolean;
  parts: AuthorPartOutput[];
}

/** 著者の欄のセル（1 人の著者の名前、所属、メールのまとまり）。行は上から順。 */
export interface AuthorCellOutput {
  lines: AuthorLineOutput[];
}

/** 著者の欄の段（著者の並ぶ横の帯）。セルは左から順。 */
export interface AuthorRowOutput {
  cells: AuthorCellOutput[];
}

/** convert の戻り値。html のほかの文字列はエスケープしない生の文字列。 */
export interface ConvertOutput {
  html: string;
  title: string;
  /** 上部のバーに出す著者の文字列。 */
  authors: string;
  /** 題名の見出しに出す著者の欄の格子（段は上から順）。 */
  authorRows: AuthorRowOutput[];
  math: MathOutput[];
  figures: FigureOutput[];
  toc: TocOutput[];
  fontSizes: FontSizesOutput;
  stats: ConvertStats;
}

/** convert が投げる値。 */
export type ConvertFailure =
  | { kind: 'limit'; item: string; limit: number }
  | { kind: 'invalid-input'; item?: string }
  | { kind: 'no-text' };

/** 上限を超えた項目の名前（コアの LimitItem::name と、抽出 Worker の limitItem）から、画面に出す言い方へ。 */
export const LIMIT_LABELS: Readonly<Record<string, string>> = {
  pages: 'ページ数',
  glyphs: '文字の数',
  rules: '線の数',
  paths: '図形の数',
  'images-per-page': '1 ページの画像の数',
  images: '画像の数',
  fonts: 'フォントの数',
  'glyph-text': '1 文字の長さ',
  'font-name': 'フォント名の長さ',
  output: '変換した結果の大きさ',
  operators: '1 ページの描画の命令の数',
  'save-depth': '描画の状態の入れ子の深さ',
};

/** convert が投げた値を ConvertFailure にする。形が違えば null（WASM の実行の失敗として扱う）。 */
export function parseConvertFailure(e: unknown): ConvertFailure | null {
  if (typeof e !== 'object' || e === null) return null;
  const kind: unknown = Reflect.get(e, 'kind');
  if (kind === 'no-text') return { kind };
  if (kind === 'limit') {
    const item: unknown = Reflect.get(e, 'item');
    const limit: unknown = Reflect.get(e, 'limit');
    if (typeof item === 'string' && typeof limit === 'number') return { kind, item, limit };
    return null;
  }
  if (kind === 'invalid-input') {
    const item: unknown = Reflect.get(e, 'item');
    return typeof item === 'string' ? { kind, item } : { kind };
  }
  return null;
}
