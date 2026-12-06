// npm run bench の入口（設計書 14 章「速さ」、2 章「速さの基準」）。
// 機種と日付を出してから、Playwright で bench/speed/convert.bench.ts を流す。
// 使い方：npm run bench -- [--runs <回数>] [--papers] [--out <ディレクトリ>] [手元の PDF のパス ...]
// --papers を渡すと、fixtures/pdf/ の PDF ではなく、bench/speed/papers.json の論文（sha256 で固定）だけを測る。
// --out を渡すと、PDF ごとの結果をまとめた speed.json と speed.md をそこに書く（見た目のベンチマークの報告と PR のコメントに載せるため）。
// 手元の PDF（コミットしない第三者の論文など）は、fixtures/pdf/ の PDF に加えて測る。npm run build は npm run bench が先に流す。

import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { arch, cpus, platform, release, tmpdir, totalmem } from 'node:os';
import { join } from 'node:path';
import { checkPinnedPdf, ensurePinnedPdf } from '../shared/pinned-pdf.ts';
import {
  ENV_EXTENSION_DIR,
  ENV_ONLY_LOCAL,
  ENV_OUT,
  ENV_PDFS,
  ENV_RUNS,
  TARGET_MS,
  benchManifest,
  buildSpeedMarkdown,
  parseArgs,
  type BenchOptions,
  type LocalPdf,
  type SpeedMeta,
  type SpeedResult,
} from './options.ts';

const repoRoot = join(import.meta.dirname, '..', '..');

/** 今の時刻を、手元のタイムゾーンの ISO 8601（2026-12-04T16:10:00+09:00）で返す。 */
function localIsoNow(): string {
  const now = new Date();
  const offset = -now.getTimezoneOffset();
  const sign = offset >= 0 ? '+' : '-';
  const pad = (n: number): string => String(Math.trunc(Math.abs(n))).padStart(2, '0');
  const local = new Date(now.getTime() + offset * 60_000).toISOString().slice(0, 19);
  return `${local}${sign}${pad(offset / 60)}:${pad(offset % 60)}`;
}

/** macOS の機種の識別子（Mac16,1 など）。ほかの OS と、取れないときは null。 */
function macModel(): string | null {
  if (platform() !== 'darwin') return null;
  try {
    return execFileSync('/usr/sbin/sysctl', ['-n', 'hw.model'], { encoding: 'utf8' }).trim();
  } catch {
    return null;
  }
}

let options: BenchOptions;
try {
  options = parseArgs(process.argv.slice(2), process.env['INIT_CWD'] ?? process.cwd());
} catch (e) {
  console.error(`bench: ${e instanceof Error ? e.message : String(e)}`);
  console.error('使い方：npm run bench -- [--runs <回数>] [--papers] [--out <ディレクトリ>] [手元の PDF のパス ...]');
  process.exit(2);
}

/** bench/speed/papers.json の論文を用意し（取得できるものは取得し）、手元の PDF として渡す形にする。 */
async function paperPdfs(): Promise<LocalPdf[]> {
  const raw: unknown = JSON.parse(readFileSync(join(import.meta.dirname, 'papers.json'), 'utf8'));
  const list = (raw as { papers?: unknown }).papers;
  if (!Array.isArray(list) || list.length === 0 || list.length > 20) throw new Error('papers.json の papers の形が違います');
  const pdfs: LocalPdf[] = [];
  for (const [i, item] of (list as Record<string, unknown>[]).entries()) {
    const title = item['title'];
    if (typeof title !== 'string' || title === '' || title.length > 200) throw new Error(`papers.json の papers[${String(i)}].title の形が違います`);
    const link = item['link'];
    // link は文書と報告に出すだけだが、外から来る値なので https の URL に限る。
    if (typeof link !== 'string' || !link.startsWith('https://')) throw new Error(`papers.json の papers[${String(i)}].link は https の URL にしてください`);
    const pinned = checkPinnedPdf({ fileName: item['fileName'], sha256: item['sha256'], url: item['url'] }, `papers[${String(i)}]`);
    // 手元のキャッシュの PDF（sha256 を確かめたもの）も用意するのは、bench が配る PDF の大きさの検査と、URL に届かないときの確認のため。
    pdfs.push({ name: `local-${String(i + 1)}.pdf`, label: title, path: await ensurePinnedPdf(pinned), url: pinned.url });
  }
  return pdfs;
}

try {
  if (options.papers) options = { ...options, pdfs: await paperPdfs() };
} catch (e) {
  console.error(`bench: ${e instanceof Error ? e.message : String(e)}`);
  process.exit(1);
}

const cpu = cpus();
const model = macModel();
const date = localIsoNow();
const machine =
  `${model === null ? '' : `${model}、`}${cpu[0]?.model ?? '不明な CPU'}（${String(cpu.length)} コア）、` +
  `メモリー ${String(Math.round(totalmem() / 1024 ** 3))} GB、${platform()} ${release()} ${arch()}`;
console.log('pdf2html bench');
console.log(`日付：${date}`);
console.log(`機種：${machine}`);
console.log(`Node：${process.version}`);
console.log(
  `測り方：各 PDF を ${String(options.runs)} 回開き、viewer を開いて（論文ではアイコンを押して）から、本文と数式を表示し終え、図と画像にする表と数式をすべて描き終えるまで（pdf2html:complete）の中央値を ${String(TARGET_MS)} ms と比べる`,
);
if (options.pdfs.length > 0) console.log(`手元の PDF：${options.pdfs.map((p) => p.label).join('、')}`);
console.log('');

const resultsDir = options.out === null ? null : join(options.out, 'results');
if (resultsDir !== null) {
  // 前の実行の結果を、今回の結果と混ぜないよう消す。
  rmSync(resultsDir, { recursive: true, force: true });
  mkdirSync(resultsDir, { recursive: true });
}

/**
 * --papers のとき、dist/ の写しを作り、manifest に論文のオリジンのホストの権限を足す（ADR-0021）。
 * dist/ そのものは書き換えない（配る拡張の権限は activeTab と scripting のまま）。
 */
function benchExtensionDir(urls: readonly string[]): string {
  const dir = mkdtempSync(join(tmpdir(), 'pdf2html-bench-ext-'));
  cpSync(join(repoRoot, 'dist'), dir, { recursive: true });
  const manifestPath = join(dir, 'manifest.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8')) as Record<string, unknown>;
  writeFileSync(manifestPath, `${JSON.stringify(benchManifest(manifest, urls), null, 2)}\n`);
  return dir;
}
const paperUrls = options.pdfs.flatMap((p) => (p.url === undefined ? [] : [p.url]));
const extensionDir = options.papers && paperUrls.length > 0 ? benchExtensionDir(paperUrls) : null;

const cli = createRequire(import.meta.url).resolve('@playwright/test/cli');
const result = spawnSync(process.execPath, [cli, 'test', '-c', join('bench', 'speed', 'playwright.config.ts')], {
  cwd: repoRoot,
  stdio: 'inherit',
  env: {
    ...process.env,
    [ENV_RUNS]: String(options.runs),
    [ENV_PDFS]: JSON.stringify(options.pdfs),
    [ENV_OUT]: options.out ?? '',
    [ENV_ONLY_LOCAL]: options.papers ? '1' : '',
    [ENV_EXTENSION_DIR]: extensionDir ?? '',
  },
});

// 目標を超えた PDF があっても（終了コードが 0 でなくても）、書けた結果はまとめる。
if (options.out !== null && resultsDir !== null) {
  const results: SpeedResult[] = existsSync(resultsDir)
    ? readdirSync(resultsDir)
        .filter((f) => f.endsWith('.json'))
        .map((f) => JSON.parse(readFileSync(join(resultsDir, f), 'utf8')) as SpeedResult)
        .sort((a, b) => a.title.localeCompare(b.title))
    : [];
  const meta: SpeedMeta = { date, machine, node: process.version, runs: options.runs, kind: options.papers ? 'papers' : 'cases' };
  writeFileSync(join(options.out, 'speed.json'), `${JSON.stringify({ meta, results }, null, 2)}\n`);
  writeFileSync(join(options.out, 'speed.md'), buildSpeedMarkdown(meta, results));
  console.log(`speed.json と speed.md を書いた：${options.out}`);
}
if (extensionDir !== null) rmSync(extensionDir, { recursive: true, force: true });
process.exit(result.status ?? 1);
