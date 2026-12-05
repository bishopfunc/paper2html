// npm run bench:quality の引数の検査と、入口（run.ts）から capture.spec.ts へ渡す環境変数の検査（ADR-0016、RUBRIC.md）。
// 入口は Playwright を別のプロセスで起こすので、値は環境変数で渡し、受け取る側でもう一度確かめる。

import { isAbsolute, join, resolve } from 'node:path';
import { ID_PATTERN, type Benchmark } from './case-types.ts';
import { printable } from '../../speed/options.ts';

export { printable };

export const DEFAULT_BENCHMARK = 'attention';
export const DEFAULT_MODEL = 'sonnet';
export const DEFAULT_CONCURRENCY = 16;
export const MAX_CONCURRENCY = 16;
export const DEFAULT_OUT = 'outputs';

/** モデルの別名の形（claude -p の --model に渡す）。 */
const MODEL_PATTERN = /^[a-z0-9.-]+$/;

export const ENV_BENCHMARK = 'BENCH_QUALITY_BENCHMARK';
export const ENV_PDF = 'BENCH_QUALITY_PDF';
export const ENV_OUT = 'BENCH_QUALITY_OUT';
export const ENV_CASES = 'BENCH_QUALITY_CASES';

export interface QualityOptions {
  /** ベンチマークの名前（benchmarks/<名前>.json）。 */
  benchmark: string;
  /** ベンチマークの JSON の絶対パス。 */
  benchmarkPath: string;
  /** VLM で採点するか（--no-vlm で false）。 */
  vlm: boolean;
  model: string;
  concurrency: number;
  /** 流すケースの ID。null なら全部。 */
  cases: string[] | null;
  /** 報告のディレクトリを作る親のディレクトリの絶対パス。 */
  out: string;
}

/** benchmarks/ のディレクトリ。 */
export const benchmarksDir = join(import.meta.dirname, '..', 'benchmarks');

function value(args: readonly string[], i: number, name: string): string {
  const v = args[i + 1];
  if (v === undefined || v.startsWith('--')) throw new Error(`${name} の後ろに値を渡してください`);
  return v;
}

/** カンマ区切りのケースの ID。空の要素と重なりを拒む。 */
export function parseCaseList(text: string): string[] {
  const ids = text.split(',').map((s) => s.trim());
  const seen = new Set<string>();
  for (const id of ids) {
    if (!ID_PATTERN.test(id)) throw new Error(`--cases のケースの ID の形が違います: ${printable(id)}`);
    if (seen.has(id)) throw new Error(`--cases のケースの ID が重なっています: ${id}`);
    seen.add(id);
  }
  return ids;
}

/**
 * npm run bench:quality の引数を読む。ケースの ID がベンチマークにあるかは checkCases で確かめる。
 * 相対パスの --out は cwd から、既定の outputs は repoRoot から解決する。
 */
export function parseArgs(args: readonly string[], cwd: string, repoRoot: string): QualityOptions {
  let benchmark = DEFAULT_BENCHMARK;
  let vlm = true;
  let model = DEFAULT_MODEL;
  let concurrency = DEFAULT_CONCURRENCY;
  let cases: string[] | null = null;
  let out = join(repoRoot, DEFAULT_OUT);
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i] ?? '';
    if (arg === '--benchmark') {
      benchmark = value(args, i, arg);
      if (!ID_PATTERN.test(benchmark)) throw new Error(`--benchmark の名前の形が違います: ${printable(benchmark)}`);
      i += 1;
    } else if (arg === '--no-vlm') {
      vlm = false;
    } else if (arg === '--model') {
      model = value(args, i, arg);
      if (!MODEL_PATTERN.test(model)) throw new Error(`--model の形が違います: ${printable(model)}`);
      i += 1;
    } else if (arg === '--concurrency') {
      const text = value(args, i, arg);
      const n = /^\d+$/.test(text) ? Number(text) : Number.NaN;
      if (!(n >= 1 && n <= MAX_CONCURRENCY)) {
        throw new Error(`--concurrency には 1〜${String(MAX_CONCURRENCY)} の整数を渡してください: ${printable(text)}`);
      }
      concurrency = n;
      i += 1;
    } else if (arg === '--cases') {
      cases = parseCaseList(value(args, i, arg));
      i += 1;
    } else if (arg === '--out') {
      out = resolve(cwd, value(args, i, arg));
      i += 1;
    } else {
      throw new Error(`知らない引数です: ${printable(arg)}`);
    }
  }
  return { benchmark, benchmarkPath: join(benchmarksDir, `${benchmark}.json`), vlm, model, concurrency, cases, out };
}

/** 指定したケースの ID がすべてベンチマークにあることを確かめる。 */
export function checkCases(cases: readonly string[] | null, benchmark: Benchmark): void {
  if (cases === null) return;
  const ids = new Set(benchmark.cases.map((c) => c.id));
  const unknown = cases.filter((id) => !ids.has(id));
  if (unknown.length > 0) throw new Error(`ベンチマーク ${benchmark.name} にないケースです: ${unknown.join(', ')}`);
}

/** 報告のディレクトリの名前 `YYYYMMDD_HHMMSS_<名前>`（手元の時刻）。 */
export function runDirName(date: Date, name: string): string {
  const p = (n: number): string => String(n).padStart(2, '0');
  return (
    `${String(date.getFullYear())}${p(date.getMonth() + 1)}${p(date.getDate())}_` +
    `${p(date.getHours())}${p(date.getMinutes())}${p(date.getSeconds())}_${name}`
  );
}

export interface CaptureEnv {
  benchmarkPath: string;
  pdf: string;
  out: string;
  /** 流すケースの ID。null なら全部。 */
  cases: string[] | null;
}

/** 入口が環境変数に入れた値を読み、もう一度確かめる。ケースの ID がベンチマークにあるかは checkCases で確かめる。 */
export function readCaptureEnv(env: NodeJS.ProcessEnv): CaptureEnv {
  const abs = (name: string): string => {
    const v = env[name];
    if (v === undefined || v === '' || !isAbsolute(v)) throw new Error(`${name} に絶対パスを入れてください`);
    return v;
  };
  const casesText = env[ENV_CASES] ?? '';
  return {
    benchmarkPath: abs(ENV_BENCHMARK),
    pdf: abs(ENV_PDF),
    out: abs(ENV_OUT),
    cases: casesText === '' ? null : parseCaseList(casesText),
  };
}
