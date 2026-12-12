// cases/cases.json のうまくいかないケースを、見た目のベンチマーク（bench/quality/run.ts）で流す（cases/README.md、ADR-0016）。
// 使い方：
//   node scripts/cases.ts --list                       一覧を出す
//   node scripts/cases.ts [<ID> ...] [-- <run.ts の引数>]  ケースを流す（ID を省くと open のケースすべて）
// npm run cases は、拡張を作ってからこのスクリプトを起こす。

import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseKnownCases, type KnownCase } from '../bench/quality/shared/known-cases.ts';
import { repoRoot } from './tools.ts';

const casesPath = join(repoRoot, 'cases', 'cases.json');

function load(): KnownCase[] {
  return parseKnownCases(JSON.parse(readFileSync(casesPath, 'utf8')) as unknown);
}

/** 引数を、ケースの ID と、`--` の後ろの run.ts への引数に分ける。 */
export function splitArgs(args: readonly string[]): { list: boolean; ids: string[]; passthrough: string[] } {
  const sep = args.indexOf('--');
  const own = sep < 0 ? args : args.slice(0, sep);
  const passthrough = sep < 0 ? [] : args.slice(sep + 1);
  const list = own.includes('--list');
  const ids = own.filter((a) => a !== '--list');
  if (list && ids.length > 0) throw new Error('--list と ID は一緒に渡せません');
  for (const a of ids) {
    if (a.startsWith('-')) throw new Error(`知らない引数です: ${a}（run.ts の引数は -- の後ろに書いてください）`);
  }
  return { list, ids, passthrough };
}

/** 流すケース。ID を省けば open のケースすべて。一覧にない ID は例外にする。 */
export function selectCases(all: readonly KnownCase[], ids: readonly string[]): KnownCase[] {
  if (ids.length === 0) return all.filter((c) => c.status === 'open');
  return ids.map((id) => {
    const c = all.find((x) => x.id === id);
    if (c === undefined) throw new Error(`cases.json にないケースです: ${id}`);
    return c;
  });
}

function main(): number {
  const { list, ids, passthrough } = splitArgs(process.argv.slice(2));
  const all = load();
  if (list) {
    for (const c of all) console.log(`${c.status.padEnd(5)} ${c.id}  ${c.title}（${c.benchmark}: ${c.benchCases.join(', ')}）`);
    return 0;
  }
  const selected = selectCases(all, ids);
  if (selected.length === 0) {
    console.log('cases: open のケースはありません。直したケースを流すときは ID を渡してください。');
    return 0;
  }
  let rc = 0;
  for (const c of selected) {
    console.log(`\ncases: ${c.id}（${c.status}）を ${c.benchmark} のベンチマークで流す`);
    // run.ts は同じ Node で、引数の配列で起こす（シェルを通さない。docs/dev/security.md「プロセスとビルド」）。
    const r = spawnSync(
      process.execPath,
      [join(repoRoot, 'bench', 'quality', 'run.ts'), '--benchmark', c.benchmark, '--cases', c.benchCases.join(','), ...passthrough],
      { cwd: repoRoot, stdio: 'inherit' },
    );
    if (r.status !== 0) rc = 1;
  }
  return rc;
}

if (import.meta.main) process.exit(main());
