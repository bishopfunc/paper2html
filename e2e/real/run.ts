// npm run e2e:real の入口（docs/dev/e2e.md「実在の論文で表示の崩れを確かめる」、docs/dev/testing.md「実在の論文で確かめる」）。
// 引数で渡した手元の PDF（コミットしない第三者の論文）を、Playwright で e2e/real/layout.real.ts に流す。
// 使い方：npm run e2e:real -- <PDF のパス ...>。npm run build は npm run e2e:real が先に流す。
// 引数の検査と、Playwright へ渡す環境変数の形は bench と同じもの（bench/speed/options.ts）を使う。

import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { ENV_PDFS, parseArgs, type LocalPdf } from '../../bench/speed/options.ts';

const repoRoot = join(import.meta.dirname, '..', '..');
const USAGE = '使い方：npm run e2e:real -- <PDF のパス ...>（例：npm run e2e:real -- ~/Downloads/3505246.pdf）';

let pdfs: LocalPdf[];
try {
  const args = process.argv.slice(2);
  // bench の parseArgs は --runs を受け付けるが、ここでは 1 回ずつしか開かないので、黙って無視せずに断る。
  if (args.includes('--runs')) throw new Error('--runs は npm run bench のオプションです');
  if (args.includes('--out')) throw new Error('--out は npm run bench のオプションです');
  pdfs = parseArgs(args, process.env['INIT_CWD'] ?? process.cwd()).pdfs;
  if (pdfs.length === 0) throw new Error('確かめる PDF のパスを 1 つ以上渡してください');
} catch (e) {
  console.error(`e2e:real: ${e instanceof Error ? e.message : String(e)}`);
  console.error(USAGE);
  process.exit(2);
}

console.log(`確かめる PDF：${pdfs.map((p) => p.label).join('、')}`);
const cli = createRequire(import.meta.url).resolve('@playwright/test/cli');
const result = spawnSync(process.execPath, [cli, 'test', '-c', join('e2e', 'real', 'playwright.config.ts')], {
  cwd: repoRoot,
  stdio: 'inherit',
  env: { ...process.env, [ENV_PDFS]: JSON.stringify(pdfs) },
});
process.exit(result.status ?? 1);
