// npm run bench の引数の検査と、入口（bench/speed/run.ts）から bench（convert.bench.ts）へ渡す値の形（設計書 14 章「速さ」）。
// 入口は Playwright を別のプロセスで起こすので、値は環境変数で渡し、受け取る側でもう一度確かめる。

import { closeSync, openSync, readSync, statSync } from 'node:fs';
import { basename, isAbsolute, resolve } from 'node:path';

/** 1 秒の目標（設計書 2 章「速さの基準」、15 章 U16）。 */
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

/** 引数で渡された手元の PDF。name はローカルの HTTP サーバーで配るパス、label は出力に出す名前。 */
export interface LocalPdf {
  name: string;
  label: string;
  path: string;
}

export interface BenchOptions {
  runs: number;
  pdfs: LocalPdf[];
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
  const paths: string[] = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i] ?? '';
    if (arg === '--runs') {
      const value = args[i + 1];
      if (value === undefined) throw new Error('--runs の後ろに回数を渡してください');
      runs = parseRuns(value);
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
  return { runs, pdfs };
}

/** 入口が環境変数に入れた値を読み、もう一度確かめる。 */
export function readEnv(env: NodeJS.ProcessEnv): BenchOptions {
  const runsText = env[ENV_RUNS];
  const runs = runsText === undefined ? DEFAULT_RUNS : parseRuns(runsText);
  const pdfsText = env[ENV_PDFS];
  if (pdfsText === undefined || pdfsText === '') return { runs, pdfs: [] };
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
    return { name, label: printable(label), path };
  });
  return { runs, pdfs };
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
