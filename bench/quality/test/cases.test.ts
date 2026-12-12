// cases/ のうまくいかないケースの一覧が、記録とベンチマークのケースとそろっていることと、一覧の検査と npm run cases の引数（cases/README.md）。
// 一覧の正本は cases/cases.json なので、ケースを足して記録かベンチマークのケースを書き忘れたら、ここで落とす。

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { selectCases, splitArgs } from '../../../scripts/cases.ts';
import { parseBenchmark } from '../shared/case-types.ts';
import { parseKnownCases, type KnownCase } from '../shared/known-cases.ts';

const repoRoot = join(import.meta.dirname, '..', '..', '..');
const casesDir = join(repoRoot, 'cases');
const benchmarksDir = join(repoRoot, 'bench', 'quality', 'benchmarks');

const known = parseKnownCases(JSON.parse(readFileSync(join(casesDir, 'cases.json'), 'utf8')) as unknown);

const valid = {
  id: '20261212-foo-bar',
  title: '崩れ',
  status: 'open',
  reported: '2026-12-12',
  benchmark: 'foo',
  benchCases: ['math-a'],
};

describe('cases/ の一覧と記録', () => {
  test.each(known.map((c) => [c.id, c] as const))('%s は記録の README とベンチマークのケースを持つ', (_, c) => {
    expect(existsSync(join(casesDir, c.id, 'README.md'))).toBe(true);
    const benchmark = parseBenchmark(JSON.parse(readFileSync(join(benchmarksDir, `${c.benchmark}.json`), 'utf8')) as unknown);
    const ids = new Set(benchmark.cases.map((x) => x.id));
    expect(c.benchCases.filter((id) => !ids.has(id))).toEqual([]);
  });

  test('cases/ の下のディレクトリはすべて一覧にある', () => {
    const dirs = readdirSync(casesDir).filter((name) => statSync(join(casesDir, name)).isDirectory());
    expect(dirs.sort()).toEqual(known.map((c) => c.id).sort());
  });
});

describe('parseKnownCases', () => {
  test('正しい一覧を読む', () => {
    expect(parseKnownCases({ cases: [valid] })).toEqual([valid]);
  });

  test.each([
    ['ID の形が違う', { ...valid, id: 'foo' }],
    ['ID に大文字がある', { ...valid, id: '20261212-Foo' }],
    ['状態が open と fixed のどちらでもない', { ...valid, status: 'wip' }],
    ['報告した日が ID の日付と違う', { ...valid, reported: '2026-12-11' }],
    ['ベンチマークの名前にパスの区切りがある', { ...valid, benchmark: '../x' }],
    ['ベンチマークのケースが空', { ...valid, benchCases: [] }],
    ['一言の説明が空', { ...valid, title: '' }],
  ])('%s一覧は読まない', (_, c) => {
    expect(() => parseKnownCases({ cases: [c] })).toThrow();
  });

  test('ID が重なる一覧は読まない', () => {
    expect(() => parseKnownCases({ cases: [valid, valid] })).toThrow(/重なって/);
  });

  test('cases の配列のない値は読まない', () => {
    expect(() => parseKnownCases([])).toThrow();
  });
});

describe('npm run cases の引数', () => {
  test('-- の後ろは run.ts の引数にする', () => {
    expect(splitArgs(['a', '--', '--no-vlm'])).toEqual({ list: false, ids: ['a'], passthrough: ['--no-vlm'] });
  });

  test('--list は一覧を出す指定にする', () => {
    expect(splitArgs(['--list'])).toEqual({ list: true, ids: [], passthrough: [] });
  });

  test('--list と ID を一緒に渡すと例外にする', () => {
    expect(() => splitArgs(['--list', 'a'])).toThrow(/一緒に/);
  });

  test('-- の前の知らないオプションは例外にする', () => {
    expect(() => splitArgs(['--no-vlm'])).toThrow(/-- の後ろ/);
  });

  const all: KnownCase[] = [
    { ...valid, id: '20261212-a', status: 'open' },
    { ...valid, id: '20261212-b', status: 'fixed' },
  ];

  test('ID を省けば open のケースだけを流す', () => {
    expect(selectCases(all, []).map((c) => c.id)).toEqual(['20261212-a']);
  });

  test('ID を渡せば fixed のケースも流す', () => {
    expect(selectCases(all, ['20261212-b']).map((c) => c.id)).toEqual(['20261212-b']);
  });

  test('一覧にない ID は例外にする', () => {
    expect(() => selectCases(all, ['20261212-z'])).toThrow(/ない/);
  });
});
