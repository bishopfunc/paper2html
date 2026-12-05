// 見た目のベンチマーク（bench/quality/）の benchmarks/*.json と、ケースごとの出力の JSON の型と検査（ADR-0016、RUBRIC.md）。
// run.ts、capture.spec.ts、judge.ts、report.ts が共有する。benchmarks/*.json は外から来る値として parseBenchmark で確かめてから使う。

import { join } from 'node:path';

/** ケースの採点の仕方（RUBRIC.md「ケースの分け方」）。 */
export const MODES = ['text', 'math', 'table', 'raster'] as const;
export type Mode = (typeof MODES)[number];

/** ケースの分類（RUBRIC.md「ケースの分け方」）。 */
export const CATEGORIES = ['text', 'math', 'table', 'figure'] as const;
export type Category = (typeof CATEGORIES)[number];

/** PDF の pt の矩形 [x0, y0, x1, y1]（左上原点、PyMuPDF と同じ）。 */
export type Rect = [number, number, number, number];

/** 表示の中でケースに当たる要素の探し方。 */
export interface RenderTarget {
  /** CSS セレクター。当たった要素のうち、hasText で絞った最初の要素を使う。 */
  selector: string;
  /** 要素の文字に含まれる文字列（Playwright の locator の hasText）。 */
  hasText?: string;
  /** 図の部分（キャプションを除く）の、要素の中の CSS セレクター。 */
  visualSelector?: string;
}

export interface Case {
  id: string;
  category: Category;
  /** 日本語の短い説明。 */
  subcategory: string;
  mode: Mode;
  /** 1 から数えるページの番号。 */
  page: number;
  clip: Rect;
  visualClip?: Rect;
  /**
   * 次のページへ続く段落の、続きの部分。PDF の切り抜きは、clip の下に続きを積んで 1 枚にする（mode が text のときだけ）。
   * 表示は 1 つの段落なので、片方のページだけを切ると、表示にだけ文字が多いように見えてしまうため。
   */
  continuation?: { page: number; clip: Rect };
  render: RenderTarget;
}

export interface Benchmark {
  name: string;
  title: string;
  source: { url: string; sha256: string; fileName: string };
  viewport: { width: number; height: number };
  cases: Case[];
}

/** 語の矩形。座標は、その PNG の左上からの px。 */
export interface Word {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  text: string;
  /**
   * PDF の側だけ：行末のハイフンで分けた語の前半に付く。remove はハイフンを除いて次の語とつなぎ、keep は残してつなぐ
   * （同じ語が行の途中にハイフンつきで出るなら keep。score.py の dehyphenate）。
   */
  hyphen?: 'remove' | 'keep';
}

/** score.py prepare が書く cases/<id>/pdf.json。 */
export interface PdfInfo {
  text: string;
  words: Word[];
  /** 文字数で重みを付けた字の大きさ（pt）の中央値。 */
  fontSizePt: number | null;
  /** 切り抜きの中の「Figure N:」「Table N:」で始まる行の文字。 */
  captionText: string | null;
  /** キャプションの行にある語の、words の中の番号。表の行の数から除き、図のキャプションの語を選ぶのに使う。 */
  captionWordIndices: number[];
}

/** capture が書く cases/<id>/render.json。 */
export interface RenderInfo {
  id: string;
  found: boolean;
  /** 見つからない理由など。 */
  error?: string;
  /** 要素の innerText（KaTeX の MathML を除く見える文字）。 */
  text: string;
  /** 見える文字の語ごとの矩形（Range.getClientRects、.katex-mathml を除く）。 */
  words: Word[];
  /** 要素の中の文字のノードの computed font-size の中央値（文字数で重み）。 */
  fontSizePx: number | null;
  /** 要素の中の .katex-mathml の textContent を連結したもの（なければ ''）。 */
  mathText: string;
  /** div.equation の中の式の番号の見える文字（あれば）。 */
  equationNumber: string | null;
  /** figcaption の innerText（あれば）。 */
  captionText: string | null;
  /** 要素の中の <table> のセルの文字（あれば）。 */
  table: { rows: string[][] } | null;
  /** visualSelector の中、または要素の中に img.region-image があるか。 */
  isImage: boolean;
  width: number;
  height: number;
}

/** score が書く cases/<id>/metrics.json。 */
export interface Metrics {
  id: string;
  category: string;
  mode: string;
  found: boolean;
  /** RUBRIC.md の指標（0〜1）。 */
  metrics: Record<string, number>;
  /** 0〜100（小数第 1 位まで）。 */
  ruleScore: number;
  diffs: {
    side: 'pdf' | 'render';
    kind: 'missing' | 'changed' | 'pixel';
    box: [number, number, number, number];
    text?: string;
  }[];
  /** 日本語の短い注記。 */
  notes: string[];
}

/** judge が書く cases/<id>/vlm.json。 */
export interface Vlm {
  id: string;
  status: 'ok' | 'skipped' | 'error';
  error?: string;
  model?: string;
  /** 1〜5。 */
  scores?: { content: number; structure: number; typography: number; fidelity: number };
  /** 0〜100。 */
  vlmScore?: number;
  /** 日本語 1〜2 文。 */
  comment?: string;
  durationMs?: number;
}

/** run.ts が書く run.json の、段ごとの時間（ms）。走らなかった段は null。 */
export interface Timings {
  prepare: number | null;
  capture: number | null;
  score: number | null;
  judge: number | null;
  report: number | null;
  total: number | null;
}

/** run.ts が書く run.json。 */
export interface RunInfo {
  benchmark: string;
  title: string;
  /** 手元のタイムゾーンの ISO 8601。 */
  startedAt: string;
  gitSha: string | null;
  gitDirty: boolean | null;
  pdfSha256: string;
  /** VLM のモデル。--no-vlm のときは null。 */
  model: string | null;
  rubricVersion: number | null;
  timingsMs: Timings;
  node: string;
  chromium: string | null;
}

/** ケースの ID とベンチマークの名前の形。ディレクトリ名とファイル名に使うので、パスの区切りや `..` を入れさせない。 */
export const ID_PATTERN = /^[a-z0-9-]+$/;
const SHA256_PATTERN = /^[0-9a-f]{64}$/;
/** ファイル名の形。パスの区切りを含まず、先頭を . にしない。 */
const FILE_NAME_PATTERN = /^[A-Za-z0-9_-][A-Za-z0-9._-]*\.pdf$/;
/** ケースの数の上限。 */
const MAX_CASES = 500;
/** 文字列の長さの上限（セレクター、説明、URL など）。 */
const MAX_STRING = 2000;

function fail(path: string, message: string): never {
  throw new Error(`ベンチマークの ${path} が違います: ${message}`);
}

function record(value: unknown, path: string): Record<string, unknown> {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) fail(path, 'オブジェクトではない');
  return value as Record<string, unknown>;
}

function str(value: unknown, path: string, pattern?: RegExp): string {
  if (typeof value !== 'string' || value === '' || value.length > MAX_STRING) fail(path, '空でない文字列ではない');
  if (pattern !== undefined && !pattern.test(value)) fail(path, `形が ${String(pattern)} に合わない`);
  return value;
}

function optionalStr(value: unknown, path: string): string | undefined {
  return value === undefined ? undefined : str(value, path);
}

function num(value: unknown, path: string, min: number, max: number): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < min || value > max) {
    fail(path, `${String(min)}〜${String(max)} の有限の数ではない`);
  }
  return value;
}

function int(value: unknown, path: string, min: number, max: number): number {
  const n = num(value, path, min, max);
  if (!Number.isInteger(n)) fail(path, '整数ではない');
  return n;
}

function oneOf<T extends string>(value: unknown, options: readonly T[], path: string): T {
  if (typeof value !== 'string' || !(options as readonly string[]).includes(value)) {
    fail(path, `${options.join('、')} のどれでもない`);
  }
  return value as T;
}

/** PDF の pt の矩形。x0 < x1、y0 < y1 で、ページとして大きすぎない。 */
function rect(value: unknown, path: string): Rect {
  if (!Array.isArray(value) || value.length !== 4) fail(path, '4 つの数の配列ではない');
  const [x0, y0, x1, y1] = value.map((v: unknown, i) => num(v, `${path}[${String(i)}]`, 0, 20_000)) as Rect;
  if (!(x0 < x1 && y0 < y1)) fail(path, 'x0 < x1、y0 < y1 になっていない');
  return [x0, y0, x1, y1];
}

function parseCase(value: unknown, path: string): Case {
  const c = record(value, path);
  const r = record(c['render'], `${path}.render`);
  const render: RenderTarget = { selector: str(r['selector'], `${path}.render.selector`) };
  const hasText = optionalStr(r['hasText'], `${path}.render.hasText`);
  if (hasText !== undefined) render.hasText = hasText;
  const visualSelector = optionalStr(r['visualSelector'], `${path}.render.visualSelector`);
  if (visualSelector !== undefined) render.visualSelector = visualSelector;
  const parsed: Case = {
    id: str(c['id'], `${path}.id`, ID_PATTERN),
    category: oneOf(c['category'], CATEGORIES, `${path}.category`),
    subcategory: str(c['subcategory'], `${path}.subcategory`),
    mode: oneOf(c['mode'], MODES, `${path}.mode`),
    page: int(c['page'], `${path}.page`, 1, 100_000),
    clip: rect(c['clip'], `${path}.clip`),
    render,
  };
  if (c['visualClip'] !== undefined) parsed.visualClip = rect(c['visualClip'], `${path}.visualClip`);
  if (c['continuation'] !== undefined) {
    const k = record(c['continuation'], `${path}.continuation`);
    if (parsed.mode !== 'text') fail(`${path}.continuation`, 'mode が text のケースにしか書けない');
    parsed.continuation = {
      page: int(k['page'], `${path}.continuation.page`, 1, 100_000),
      clip: rect(k['clip'], `${path}.continuation.clip`),
    };
  }
  return parsed;
}

/** benchmarks/<名前>.json を JSON.parse した値を確かめ、型の付いた値にする。合わなければ日本語の文言で投げる。 */
export function parseBenchmark(json: unknown): Benchmark {
  const b = record(json, '(全体)');
  const source = record(b['source'], 'source');
  const url = str(source['url'], 'source.url');
  let parsedUrl: URL;
  try {
    parsedUrl = new URL(url);
  } catch {
    fail('source.url', 'URL ではない');
  }
  if (parsedUrl.protocol !== 'https:') fail('source.url', 'https の URL ではない');
  const viewport = record(b['viewport'], 'viewport');
  if (!Array.isArray(b['cases'])) fail('cases', '配列ではない');
  const rawCases: unknown[] = b['cases'];
  if (rawCases.length === 0 || rawCases.length > MAX_CASES) fail('cases', `1〜${String(MAX_CASES)} 件ではない`);
  const cases = rawCases.map((c, i) => parseCase(c, `cases[${String(i)}]`));
  const ids = new Set<string>();
  for (const c of cases) {
    if (ids.has(c.id)) fail('cases', `ID が重なっている: ${c.id}`);
    ids.add(c.id);
  }
  return {
    name: str(b['name'], 'name', ID_PATTERN),
    title: str(b['title'], 'title'),
    source: {
      url,
      sha256: str(source['sha256'], 'source.sha256', SHA256_PATTERN),
      fileName: str(source['fileName'], 'source.fileName', FILE_NAME_PATTERN),
    },
    viewport: {
      width: int(viewport['width'], 'viewport.width', 320, 7680),
      height: int(viewport['height'], 'viewport.height', 240, 4320),
    },
    cases,
  };
}

/** ケースの出力のディレクトリ（<out>/cases/<id>）。id は ID_PATTERN に合うものだけを受け付ける。 */
export function caseDir(out: string, id: string): string {
  if (!ID_PATTERN.test(id)) throw new Error(`ケースの ID の形が違います: ${id}`);
  return join(out, 'cases', id);
}
