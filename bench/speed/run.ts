// npm run bench の入口（設計書 14 章「速さ」、2 章「速さの基準」）。
// 機種と日付を出してから、Playwright で bench/speed/convert.bench.ts を流す。
// 使い方：npm run bench -- [--runs <回数>] [手元の PDF のパス ...]
// 手元の PDF（コミットしない第三者の論文など）は、fixtures/pdf/ の PDF に加えて測る。npm run build は npm run bench が先に流す。

import { execFileSync, spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { arch, cpus, platform, release, totalmem } from 'node:os';
import { join } from 'node:path';
import { ENV_PDFS, ENV_RUNS, TARGET_MS, parseArgs, type BenchOptions } from './options.ts';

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
  console.error('使い方：npm run bench -- [--runs <回数>] [手元の PDF のパス ...]');
  process.exit(2);
}

const cpu = cpus();
const model = macModel();
console.log('pdf2html bench');
console.log(`日付：${localIsoNow()}`);
console.log(
  `機種：${model === null ? '' : `${model}、`}${cpu[0]?.model ?? '不明な CPU'}（${String(cpu.length)} コア）、` +
    `メモリー ${String(Math.round(totalmem() / 1024 ** 3))} GB、${platform()} ${release()} ${arch()}`,
);
console.log(`Node：${process.version}`);
console.log(
  `測り方：各 PDF を ${String(options.runs)} 回開き、取得を終えてから本文と数式を表示し終えるまで（pdf2html:after-fetch）の中央値を ${String(TARGET_MS)} ms と比べる`,
);
if (options.pdfs.length > 0) console.log(`手元の PDF：${options.pdfs.map((p) => p.label).join('、')}`);
console.log('');

const cli = createRequire(import.meta.url).resolve('@playwright/test/cli');
const result = spawnSync(process.execPath, [cli, 'test', '-c', join('bench', 'speed', 'playwright.config.ts')], {
  cwd: repoRoot,
  stdio: 'inherit',
  env: { ...process.env, [ENV_RUNS]: String(options.runs), [ENV_PDFS]: JSON.stringify(options.pdfs) },
});
process.exit(result.status ?? 1);
