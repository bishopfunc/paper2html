// npm run bench の引数の検査と、入口（bench/speed/run.ts）から bench（convert.bench.ts）へ渡す値の形（設計書 14 章「速さ」）。
// 入口は Playwright を別のプロセスで起こすので、値は環境変数で渡し、受け取る側でもう一度確かめる。

import { closeSync, openSync, readSync, statSync } from 'node:fs';
import { basename, isAbsolute, resolve } from 'node:path';

/** 1 秒の目標（設計書 2 章「速さの基準」、ADR-0020、ADR-0024）。 */
export const TARGET_MS = 1000;
/** 1 つの PDF を開く回数の既定値。 */
export const DEFAULT_RUNS = 5;
/** 開く回数の上限。大きすぎる値で bench が終わらなくなるのを防ぐ。 */
export const MAX_RUNS = 50;
/** 渡せる PDF の数の上限。 */
export const MAX_LOCAL_PDFS = 20;
/** 渡せる PDF のバイト数の上限（設計書 6 章「上限」の PDF のバイト数と同じ 100 MB）。 */
export const MAX_PDF_BYTES = 100 * 1024 * 1024;

export const ENV_RUNS = 'PDF2HTML_BENCH_RUNS';
export const ENV_PDFS = 'PDF2HTML_BENCH_PDFS';
/** 結果を書くディレクトリの絶対パス（--out）。なければ書かない。 */
export const ENV_OUT = 'PDF2HTML_BENCH_OUT';
/** 1 なら fixtures/pdf/ の PDF を測らず、渡した PDF（--papers の論文）だけを測る。 */
export const ENV_ONLY_LOCAL = 'PDF2HTML_BENCH_ONLY_LOCAL';
/** --papers で読み込む拡張の写しのディレクトリ（論文のオリジンのホストの権限を足したもの。ADR-0021）。 */
export const ENV_EXTENSION_DIR = 'PDF2HTML_BENCH_EXTENSION_DIR';

/**
 * --papers で読み込む拡張の写しの manifest。論文のオリジンだけのホストの権限を足す（ADR-0021）。
 * Playwright ではアイコンを押せず activeTab を与えられないので、同じくタブに関数を入れることを許すホストの権限で代える。
 */
export function benchManifest(manifest: Record<string, unknown>, urls: readonly string[]): Record<string, unknown> {
  const origins = [...new Set(urls.map((u) => `${new URL(u).origin}/*`))].sort();
  return { ...manifest, host_permissions: origins };
}

/** 引数で渡された手元の PDF。name はローカルの HTTP サーバーで配るパス、label は出力に出す名前。 */
export interface LocalPdf {
  name: string;
  label: string;
  path: string;
  /**
   * 本物の URL（--papers の論文だけ）。あれば viewer はこの URL から取得し、bench が本物の回線で取りに行く（ADR-0020）。
   * なければ、ローカルの HTTP サーバーから配る。
   */
  url?: string;
}

export interface BenchOptions {
  runs: number;
  pdfs: LocalPdf[];
  /** 結果（speed.md、speed.json）を書くディレクトリの絶対パス。null なら書かない。 */
  out: string | null;
  /** fixtures/pdf/ の PDF を測らず、bench/speed/papers.json の論文だけを測る（--papers）。 */
  papers: boolean;
}

/** 1 つの PDF の結果。convert.bench.ts が results/ に書き、run.ts が speed.json と speed.md にまとめる。 */
export interface SpeedResult {
  title: string;
  chromium: string;
  runs: number;
  /**
   * 1 秒の目標と比べる時間の ms（ADR-0020、ADR-0024）。押した時刻があれば押してから（pdf2html:complete-since-click）、
   * なければ viewer の読み込みの開始から（pdf2html:complete、取得を含む）、本文と数式を表示し終え、図と画像にする表と数式をすべて描き終えるまで。
   * Playwright ではアイコンを押せないので、押してから viewer の読み込みまでは含まない。
   */
  total: { median: number; min: number; max: number; first: number };
  /** PDF の取得元（tab：アイコンを押したタブの中、network：viewer から。回ごとに違えば「、」でつなぐ）。 */
  source: string;
  /** 取得を終えてから本文と数式を表示し終えるまで（pdf2html:after-fetch）の ms。 */
  afterFetch: { median: number; min: number; max: number; first: number };
  /** reader に渡す文書ができるまで（pdf2html:reader-document）の中央値の ms。記録がなければ null。 */
  readerDocument: number | null;
  /** viewer が記録した pdf2html: の measure ごとの中央値の ms（段階ごとの内訳）。 */
  stages: Record<string, number>;
  /** 目標（TARGET_MS）以内か。 */
  ok: boolean;
}

/** speed.md の頭に書く、測った環境。kind は papers（論文ごとの総合）か cases（fixtures の個別ケース）。 */
export interface SpeedMeta {
  date: string;
  machine: string;
  node: string;
  runs: number;
  kind: 'papers' | 'cases';
}

/** 配るパスの形。ファイル名から作らないので、ファイル名に何が入っていても URL のパスにならない。 */
const LOCAL_NAME = /^local-(\d+)\.pdf$/;

/** 制御文字と、文字の向きを変える文字。 */
const UNPRINTABLE = /[\p{Cc}\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu;

/**
 * 引数から来た文字列を端末に出す前に、制御文字と文字の向きを変える文字を `?` に置き換える（docs/dev/security.md）。
 * ファイル名に入れた U+202E などで、端末の表示の並びを偽られないため。
 */
export function printable(text: string): string {
  return text.replace(UNPRINTABLE, '?');
}

function parseRuns(text: string): number {
  const runs = /^\d+$/.test(text) ? Number(text) : Number.NaN;
  if (!(runs >= 1 && runs <= MAX_RUNS)) {
    throw new Error(`--runs には 1〜${String(MAX_RUNS)} の整数を渡してください: ${printable(text)}`);
  }
  return runs;
}

/** path が、上限以下の大きさの普通のファイルで、先頭の 1024 バイトに %PDF- を含むかを確かめる（設計書 6 章「上限」）。 */
function checkPdfFile(path: string): void {
  let stat;
  try {
    stat = statSync(path);
  } catch {
    throw new Error(`PDF が見つかりません: ${printable(path)}`);
  }
  if (!stat.isFile()) throw new Error(`PDF のパスがファイルではありません: ${printable(path)}`);
  if (stat.size > MAX_PDF_BYTES) throw new Error(`PDF が上限の 100 MB を超えています: ${printable(path)}`);
  const head = Buffer.alloc(1024);
  let read: number;
  try {
    const fd = openSync(path, 'r');
    try {
      read = readSync(fd, head, 0, head.length, 0);
    } finally {
      closeSync(fd);
    }
  } catch {
    // Node の例外の文言は生のパスを含むので、printable を通した文言で投げ直す。
    throw new Error(`PDF を読めません: ${printable(path)}`);
  }
  if (!head.subarray(0, read).toString('latin1').includes('%PDF-')) {
    throw new Error(`PDF ではありません（先頭の 1024 バイトに %PDF- がない）: ${printable(path)}`);
  }
}

/**
 * npm run bench の引数を読む。
 * 形：`[--runs <回数>] [PDF のパス ...]`。相対パスは cwd から解決する。
 */
export function parseArgs(args: readonly string[], cwd: string): BenchOptions {
  let runs = DEFAULT_RUNS;
  let out: string | null = null;
  let papers = false;
  const paths: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i] ?? '';
    if (arg === '--runs') {
      const value = args[i + 1];
      if (value === undefined) throw new Error('--runs の後ろに回数を渡してください');
      runs = parseRuns(value);
      i += 1;
    } else if (arg === '--papers') {
      papers = true;
    } else if (arg === '--out') {
      const value = args[i + 1];
      if (value === undefined || value.startsWith('-')) throw new Error('--out の後ろに結果を書くディレクトリを渡してください');
      out = resolve(cwd, value);
      i += 1;
    } else if (arg.startsWith('-')) {
      throw new Error(`知らないオプションです: ${printable(arg)}`);
    } else {
      paths.push(resolve(cwd, arg));
    }
  }
  if (paths.length > MAX_LOCAL_PDFS) throw new Error(`PDF は ${String(MAX_LOCAL_PDFS)} 個までにしてください`);
  const pdfs = paths.map((path, i) => {
    checkPdfFile(path);
    return { name: `local-${String(i + 1)}.pdf`, label: printable(basename(path)), path };
  });
  if (papers && paths.length > 0) throw new Error('--papers と手元の PDF のパスは一緒に渡せません');
  return { runs, pdfs, out, papers };
}

/** 入口が環境変数に入れた値を読み、もう一度確かめる。 */
export function readEnv(env: NodeJS.ProcessEnv): BenchOptions {
  const runsText = env[ENV_RUNS];
  const runs = runsText === undefined ? DEFAULT_RUNS : parseRuns(runsText);
  const outText = env[ENV_OUT];
  if (outText !== undefined && outText !== '' && !isAbsolute(outText)) throw new Error(`${ENV_OUT} は絶対パスにしてください`);
  const out = outText === undefined || outText === '' ? null : outText;
  const papers = env[ENV_ONLY_LOCAL] === '1';
  const pdfsText = env[ENV_PDFS];
  if (pdfsText === undefined || pdfsText === '') return { runs, pdfs: [], out, papers };
  let parsed: unknown;
  try {
    parsed = JSON.parse(pdfsText);
  } catch {
    throw new Error(`${ENV_PDFS} の形が違います`);
  }
  if (!Array.isArray(parsed) || parsed.length > MAX_LOCAL_PDFS) throw new Error(`${ENV_PDFS} の形が違います`);
  const names = new Set<string>();
  const pdfs = parsed.map((item: unknown): LocalPdf => {
    if (typeof item !== 'object' || item === null) throw new Error(`${ENV_PDFS} の形が違います`);
    const { name, label, path } = item as Record<string, unknown>;
    if (typeof name !== 'string' || !LOCAL_NAME.test(name)) throw new Error(`${ENV_PDFS} の name が違います`);
    // 同じ name が 2 つあると、ローカルの HTTP サーバーの表で後ろが前を上書きし、別の PDF を 2 回測ってしまう。
    if (names.has(name)) throw new Error(`${ENV_PDFS} の name が重なっています: ${name}`);
    names.add(name);
    if (typeof label !== 'string' || typeof path !== 'string' || !isAbsolute(path)) {
      throw new Error(`${ENV_PDFS} の label か path が違います`);
    }
    checkPdfFile(path);
    const url = (item as Record<string, unknown>)['url'];
    if (url === undefined) return { name, label: printable(label), path };
    if (typeof url !== 'string' || !url.startsWith('https://')) throw new Error(`${ENV_PDFS} の url が https の URL ではありません`);
    return { name, label: printable(label), path, url };
  });
  return { runs, pdfs, out, papers };
}

/**
 * bench のテストの名前に使う、PDF の名前。
 * 手元の PDF は、ファイル名が fixtures/pdf/ の PDF や別の手元の PDF と同じでも重ならないよう、配るパスを添える。
 * Playwright は同じ名前のテストがあると、流す前に失敗するため。
 */
export function benchTitle(pdf: { name: string; label: string }): string {
  return pdf.name === pdf.label ? pdf.name : `${pdf.label}（${pdf.name}）`;
}

/** 中央値。値の数が偶数なら、中央の 2 つの平均にする。 */
export function median(values: readonly number[]): number {
  if (values.length === 0) throw new Error('値がない');
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  const upper = sorted[mid] ?? Number.NaN;
  return sorted.length % 2 === 1 ? upper : ((sorted[mid - 1] ?? Number.NaN) + upper) / 2;
}

/** 結果のファイルの名前。テストの名前から作り、パスの区切りや制御文字を入れない。 */
export function resultFileName(title: string): string {
  return `${title.replace(/[^\p{L}\p{N}._-]+/gu, '_').slice(0, 120)}.json`;
}

/** Markdown の表のセルに入れる文字。| と改行で表が崩れないようにする。 */
function cell(text: string): string {
  return printable(text).replace(/\|/g, '\\|').replace(/\s+/g, ' ');
}

/**
 * 論文ごとの表に出す段階（viewer の measure）と見出し（設計書 7 章「ワンクリック変換」の 9）。
 * どれも前の段階の終わりから測るので、足すと本文と数式の表示まで（pdf2html:convert）になる。
 */
export const PAPER_STAGES: readonly (readonly [string, string])[] = [
  ['pdf2html:boot', '起動'],
  ['pdf2html:download', '取得'],
  ['pdf2html:extract', '抽出'],
  ['pdf2html:wasm-wait', 'WASM の待ち'],
  ['pdf2html:core', '変換'],
  ['pdf2html:build', '組み立て'],
  ['pdf2html:paint', '描画'],
];

/**
 * 表の段階の後ろに出す、本文と数式の表示までと、図と画像にする数式の描画（ADR-0024）。
 * 図は本文の最初の描画を待たずに描き始めるので、2 つを足すと総合より長くなりうる。
 */
export const FIGURE_STAGES: readonly (readonly [string, string])[] = [
  ['pdf2html:since-click', '本文の表示まで'],
  ['pdf2html:render-all', '図の描画'],
];

/** 論文の結果の名前から、配るパスの添え字（「（local-1.pdf）」）を除く。 */
export function paperTitle(title: string): string {
  return title.replace(/（local-\d+\.pdf）$/, '');
}

/**
 * speed.md の中身。PR のコメントと CI のジョブの要約にそのまま入れる。
 * 1 秒の目標と比べるのは総合（SpeedResult の total）の中央値だけで、ほかは参考に出す（ADR-0020、ADR-0024）。
 * kind が papers なら論文ごとの総合と段階ごとの内訳を、cases なら fixtures の PDF ごとの中央値、最小、最大、1 回目を表にする。
 */
export function buildSpeedMarkdown(meta: SpeedMeta, results: readonly SpeedResult[]): string {
  const f = (v: number | undefined | null): string => (v === undefined || v === null ? '—' : v.toFixed(1));
  const over = results.filter((r) => !r.ok).length;
  const chromium = [...new Set(results.map((r) => r.chromium))].join('、');
  const lines = [
    meta.kind === 'papers' ? '### 変換の速さ（論文ごとの総合）' : '### 変換の速さ（個別ケース：fixtures/pdf/）',
    '',
    `${cell(meta.date)}、${cell(meta.machine)}、Node ${cell(meta.node)}${chromium === '' ? '' : `、${cell(chromium)}`}`,
    meta.kind === 'papers'
      ? `各論文を ${String(meta.runs)} 回開いた中央値。論文をタブで開いた状態から、アイコンを押したときと同じく service worker が viewer を開き、総合は押してから本文と数式を表示し終え、図と画像にする表と数式をすべて描き終えるまで（pdf2html:complete-since-click、取得を含む）で、${String(TARGET_MS)} ms と比べる。`
      : `各 PDF を ${String(meta.runs)} 回開いた中央値。総合は、viewer の読み込みの開始から本文と数式を表示し終え、図と画像にする表と数式をすべて描き終えるまで（pdf2html:complete、取得を含む）で、${String(TARGET_MS)} ms と比べる。`,
    results.length === 0
      ? '結果がない（bench が途中で止まった）。'
      : over === 0
        ? `${String(results.length)} 件すべてが目標以内。`
        : `${String(results.length)} 件のうち ${String(over)} 件が目標を超えた。`,
    '',
  ];
  if (meta.kind === 'papers') {
    lines.push(
      '起動から描画までの段階は順に続き、押してから viewer の読み込みまで（pdf2html:click-to-viewer）を足すと本文の表示まで（pdf2html:since-click）になる（中央値どうしなので少しずれる）。図は本文の最初の描画を待たずに描き始めるので、総合は本文の表示までと図の描画の終わりの遅いほうになる。取得元の tab はアイコンを押したタブの中で、network は viewer から本物の URL で取得したこと（ADR-0021）。',
      '',
      `| 論文 | 総合 (ms) | 取得元 | 押してから viewer まで | ${PAPER_STAGES.map(([, label]) => label).join(' | ')} | ${FIGURE_STAGES.map(([, label]) => label).join(' | ')} | 目標 |`,
      `|---|---:|:---:|---:|${PAPER_STAGES.map(() => '---:').join('|')}|${FIGURE_STAGES.map(() => '---:').join('|')}|:---:|`,
      ...results.map(
        (r) =>
          `| ${cell(paperTitle(r.title))} | **${f(r.total.median)}** | ${cell(r.source === '' ? '—' : r.source)} | ${f(r.stages['pdf2html:click-to-viewer'])} | ${PAPER_STAGES.map(([key]) => f(r.stages[key])).join(' | ')} | ${FIGURE_STAGES.map(([key]) => f(r.stages[key])).join(' | ')} | ${r.ok ? '以内' : '**超過**'} |`,
      ),
    );
  } else {
    lines.push(
      '| PDF | 総合 (ms) | 最小 | 最大 | 1 回目 | reader に渡す文書まで (ms) | 目標 |',
      '|---|---:|---:|---:|---:|---:|:---:|',
      ...results.map(
        (r) =>
          `| ${cell(r.title)} | ${f(r.total.median)} | ${f(r.total.min)} | ${f(r.total.max)} | ${f(r.total.first)} | ${f(r.readerDocument)} | ${r.ok ? '以内' : '**超過**'} |`,
      ),
    );
  }
  return `${lines.join('\n')}\n`;
}

/** speed.json の中身。 */
export interface SpeedData {
  meta: SpeedMeta;
  results: SpeedResult[];
}

/** speed.json を JSON.parse した値を確かめる。見た目のベンチマークの報告が読むので、形と範囲を確かめてから使う。 */
export function parseSpeedData(value: unknown): SpeedData {
  const fail = (what: string): never => {
    throw new Error(`speed.json の ${what} の形が違います`);
  };
  const obj = (v: unknown, what: string): Record<string, unknown> =>
    typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : fail(what);
  const str = (v: unknown, what: string): string => (typeof v === 'string' && v.length <= 500 ? v : fail(what));
  const num = (v: unknown, what: string): number => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : fail(what));
  const root = obj(value, '全体');
  const m = obj(root['meta'], 'meta');
  const kind = m['kind'];
  if (kind !== 'papers' && kind !== 'cases') fail('meta.kind');
  const meta: SpeedMeta = {
    date: str(m['date'], 'meta.date'),
    machine: str(m['machine'], 'meta.machine'),
    node: str(m['node'], 'meta.node'),
    runs: num(m['runs'], 'meta.runs'),
    kind: kind as 'papers' | 'cases',
  };
  if (!Array.isArray(root['results']) || root['results'].length > 1000) fail('results');
  const results = (root['results'] as unknown[]).map((item, i): SpeedResult => {
    const r = obj(item, `results[${String(i)}]`);
    const a = obj(r['afterFetch'], `results[${String(i)}].afterFetch`);
    const t = obj(r['total'], `results[${String(i)}].total`);
    const rd = r['readerDocument'];
    if (typeof r['ok'] !== 'boolean') fail(`results[${String(i)}].ok`);
    return {
      title: str(r['title'], `results[${String(i)}].title`),
      chromium: str(r['chromium'], `results[${String(i)}].chromium`),
      runs: num(r['runs'], `results[${String(i)}].runs`),
      source: str(r['source'] ?? '', `results[${String(i)}].source`),
      total: {
        median: num(t['median'], 'total.median'),
        min: num(t['min'], 'total.min'),
        max: num(t['max'], 'total.max'),
        first: num(t['first'], 'total.first'),
      },
      afterFetch: {
        median: num(a['median'], 'afterFetch.median'),
        min: num(a['min'], 'afterFetch.min'),
        max: num(a['max'], 'afterFetch.max'),
        first: num(a['first'], 'afterFetch.first'),
      },
      readerDocument: rd === null ? null : num(rd, `results[${String(i)}].readerDocument`),
      stages: Object.fromEntries(
        Object.entries(obj(r['stages'], `results[${String(i)}].stages`)).map(([k, v]) => {
          if (!/^pdf2html:[a-z-]{1,40}$/.test(k)) fail(`results[${String(i)}].stages のキー`);
          return [k, num(v, `results[${String(i)}].stages.${k}`)];
        }),
      ),
      ok: r['ok'] as boolean,
    };
  });
  return { meta, results };
}
