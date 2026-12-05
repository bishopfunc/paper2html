// npm run bench:quality の入口（ADR-0016、RUBRIC.md）。PDF の取得と検査、出力先の作成、各段（prepare と capture を並列、score、judge、report）の起動と時間、run.json を受け持つ。
// 使い方：npm run bench:quality -- [--benchmark attention] [--no-vlm] [--judge agy|claude] [--model <名前>] [--concurrency <数>] [--cases id1,id2] [--out outputs] [--speed <speed.json> ...]

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { chromium } from '@playwright/test';
import { parseBenchmark, type Benchmark, type RunInfo, type Timings } from './shared/case-types.ts';
import {
  ENV_BENCHMARK,
  ENV_CASES,
  ENV_OUT,
  ENV_PDF,
  checkCases,
  parseArgs,
  printable,
  runDirName,
  type QualityOptions,
} from './shared/options.ts';
import { ensurePinnedPdf } from '../shared/pinned-pdf.ts';
import { which } from '../../scripts/tools.ts';

const repoRoot = join(import.meta.dirname, '..', '..');
const qualityDir = import.meta.dirname;
const USAGE =
  '使い方：npm run bench:quality -- [--benchmark attention] [--no-vlm] [--judge agy|claude] [--model <名前>] [--concurrency <数>] [--cases id1,id2] [--out outputs] [--speed <speed.json> ...]';

/** 今の時刻を、手元のタイムゾーンの ISO 8601（2026-12-04T16:10:00+09:00）で返す。 */
function localIso(date: Date): string {
  const offset = -date.getTimezoneOffset();
  const sign = offset >= 0 ? '+' : '-';
  const pad = (n: number): string => String(Math.trunc(Math.abs(n))).padStart(2, '0');
  const local = new Date(date.getTime() + offset * 60_000).toISOString().slice(0, 19);
  return `${local}${sign}${pad(offset / 60)}:${pad(offset % 60)}`;
}

/**
 * 論文の PDF をキャッシュ（~/.cache/paper2html/papers/）に用意し（なければ取得し）、sha256 を確かめてパスと sha256 を返す。
 * 取得と検査は、変換の速さのベンチマークと共通の bench/shared/pinned-pdf.ts が受け持つ。
 */
async function ensurePdf(benchmark: Benchmark): Promise<{ path: string; sha: string }> {
  const path = await ensurePinnedPdf(benchmark.source);
  return { path, sha: benchmark.source.sha256 };
}

/** コマンドを起こし、終わるまでの時間を測る。失敗（起こせない、0 以外で終わる）なら ok を false にする。 */
function runPhase(
  label: string,
  command: string,
  args: readonly string[],
  env: NodeJS.ProcessEnv = process.env,
): Promise<{ ok: boolean; ms: number }> {
  const start = performance.now();
  const elapsed = (): number => Math.round(performance.now() - start);
  return new Promise((resolve) => {
    const child = spawn(command, args, { cwd: repoRoot, stdio: 'inherit', env });
    child.on('error', (e) => {
      console.error(`${label}: 起こせません: ${e.message}`);
      resolve({ ok: false, ms: elapsed() });
    });
    child.on('close', (code, signal) => {
      const ok = code === 0;
      if (!ok) console.error(`${label}: 失敗しました（${signal === null ? `終了コード ${String(code)}` : signal}）`);
      resolve({ ok, ms: elapsed() });
    });
  });
}

// 外部のコマンドは PATH の絶対パスのディレクトリから探し、絶対パスで呼ぶ（docs/dev/security.md「プロセスとビルド」）。
// 作業フォルダや相対パスのディレクトリに置かれた同じ名前の実行ファイルを動かさないため。
const gitBin = which('git');

function git(args: readonly string[]): string | null {
  if (gitBin === null) return null;
  try {
    return execFileSync(gitBin, args, { cwd: repoRoot, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  } catch {
    return null;
  }
}

/** RUBRIC.md の「- 版：N」の N。読めなければ null。 */
function rubricVersion(): number | null {
  try {
    const m = /^- 版：(\d+)\s*$/m.exec(readFileSync(join(qualityDir, '..', 'docs', 'RUBRIC.md'), 'utf8'));
    return m?.[1] === undefined ? null : Number(m[1]);
  } catch {
    return null;
  }
}

/** Playwright の Chromium の版。取れなければ null。 */
function chromiumVersion(): string | null {
  try {
    return execFileSync(chromium.executablePath(), ['--version'], { encoding: 'utf8', timeout: 10_000 }).trim();
  } catch {
    return null;
  }
}

/** uv の絶対パスを返す。見つからないか動かなければ、入れ方を添えて失敗する。 */
function ensureUv(): string {
  const uvBin = which('uv');
  const r = uvBin === null ? null : spawnSync(uvBin, ['--version'], { stdio: 'ignore' });
  if (uvBin === null || r === null || r.error !== undefined || r.status !== 0) {
    throw new Error(
      'uv が見つかりません。score.py（PDF の切り抜きとルールの採点）は uv で動かします。' +
        'macOS なら brew install uv、ほかは https://docs.astral.sh/uv/getting-started/installation/ の手順で入れてから流し直してください。',
    );
  }
  return uvBin;
}

function writeJson(path: string, value: unknown): void {
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

function formatMs(ms: number | null): string {
  return ms === null ? '—' : `${(ms / 1000).toFixed(1)} 秒`;
}

async function main(options: QualityOptions): Promise<boolean> {
  const startedAt = new Date();
  const start = performance.now();
  if (!existsSync(options.benchmarkPath)) throw new Error(`ベンチマークがありません: ${options.benchmarkPath}`);
  const benchmark = parseBenchmark(JSON.parse(readFileSync(options.benchmarkPath, 'utf8')));
  checkCases(options.cases, benchmark);
  const uvBin = ensureUv();
  const pdf = await ensurePdf(benchmark);

  mkdirSync(options.out, { recursive: true });
  const out = join(options.out, runDirName(startedAt, benchmark.name));
  // 同じ秒に流した前の報告を上書きしないよう、recursive を付けずに作る（あれば失敗する）。
  mkdirSync(out);
  console.log(`出力先：${out}`);

  const status = git(['status', '--porcelain']);
  const timings: Timings = { prepare: null, capture: null, score: null, judge: null, report: null, total: null };
  const run: RunInfo = {
    benchmark: benchmark.name,
    title: benchmark.title,
    startedAt: localIso(startedAt),
    gitSha: git(['rev-parse', 'HEAD'])?.trim() ?? null,
    gitDirty: status === null ? null : status.trim() !== '',
    pdfSha256: pdf.sha,
    model: options.vlm ? `${options.judge}：${options.model}` : null,
    rubricVersion: rubricVersion(),
    timingsMs: timings,
    node: process.version,
    chromium: chromiumVersion(),
  };
  const runJson = join(out, 'run.json');
  const save = (): void => {
    timings.total = Math.round(performance.now() - start);
    writeJson(runJson, run);
  };
  const casesArgs = options.cases === null ? [] : ['--cases', options.cases.join(',')];
  const score = (sub: string, extra: readonly string[]): string[] => [
    'run',
    '--quiet',
    join('bench', 'quality', 'rule', 'score.py'),
    sub,
    '--benchmark',
    options.benchmarkPath,
    ...extra,
    '--out',
    out,
    ...casesArgs,
  ];
  const cli = createRequire(import.meta.url).resolve('@playwright/test/cli');

  // PDF の切り抜きと viewer の撮影は互いに依らないので、並列に流す。
  const [prepare, capture] = await Promise.all([
    runPhase('prepare', uvBin, score('prepare', ['--pdf', pdf.path])),
    runPhase('capture', process.execPath, [cli, 'test', '-c', join('bench', 'quality', 'capture', 'playwright.config.ts')], {
      ...process.env,
      [ENV_BENCHMARK]: options.benchmarkPath,
      [ENV_PDF]: pdf.path,
      [ENV_OUT]: out,
      [ENV_CASES]: options.cases?.join(',') ?? '',
    }),
  ]);
  timings.prepare = prepare.ms;
  timings.capture = capture.ms;
  let ok = prepare.ok && capture.ok;

  if (ok) {
    const r = await runPhase('score', uvBin, score('score', []));
    timings.score = r.ms;
    ok = r.ok;
  }
  // VLM の段が失敗しても、ルールの点の報告は書いてから失敗させる。報告がないと、何が起きたかを artifact で確かめられないため。
  let judgeOk = true;
  if (ok && options.vlm) {
    const r = await runPhase('judge', process.execPath, [
      join('bench', 'quality', 'vlm', 'judge.ts'),
      '--out',
      out,
      '--judge',
      options.judge,
      '--model',
      options.model,
      '--concurrency',
      String(options.concurrency),
      ...casesArgs,
    ]);
    timings.judge = r.ms;
    judgeOk = r.ok;
  }
  // report は run.json を読むので、先に書いておく。
  // このときの total は報告の段を含まず、report.html にはそう書く。報告の段の後でもう一度書き、run.json の total は報告を含む。
  save();
  if (ok) {
    const r = await runPhase('report', process.execPath, [
      join('bench', 'quality', 'report', 'report.ts'),
      '--out',
      out,
      '--benchmark',
      options.benchmarkPath,
      // 変換の速さの結果を、同じ report.html と summary.md に載せる。
      ...options.speed.flatMap((p) => ['--speed', p]),
    ]);
    timings.report = r.ms;
    ok = r.ok;
    save();
  }

  console.log('');
  console.log('段ごとの時間：');
  for (const key of ['prepare', 'capture', 'score', 'judge', 'report', 'total'] as const) {
    console.log(`  ${key.padEnd(8)} ${formatMs(timings[key])}`);
  }
  console.log('');
  console.log(`run.json：${runJson}`);
  if (ok) {
    console.log(`results.csv：${join(out, 'results.csv')}`);
    console.log(`report.html：${join(out, 'report.html')}`);
  }
  if (!judgeOk) console.error('bench:quality: VLM の段が失敗した（報告はルールの点だけで書いた）');
  return ok && judgeOk;
}

let options: QualityOptions;
try {
  options = parseArgs(process.argv.slice(2), process.env['INIT_CWD'] ?? process.cwd(), repoRoot);
} catch (e) {
  console.error(`bench:quality: ${e instanceof Error ? e.message : String(e)}`);
  console.error(USAGE);
  process.exit(2);
}

try {
  process.exitCode = (await main(options)) ? 0 : 1;
} catch (e) {
  console.error(`bench:quality: ${printable(e instanceof Error ? e.message : String(e))}`);
  process.exitCode = 1;
}
