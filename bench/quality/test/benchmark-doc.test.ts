// ベンチマークの文書のケースの表が benchmarks/<名前>.json のケースと食い違わないことと、ケースの検査（ADR-0016、BENCHMARK.md「ケース」）。
// ケースの正本は各ベンチマークの JSON なので、ケースを足すか消して文書を直し忘れたら、ここで落とす。

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { parseBenchmark, type Benchmark } from '../shared/case-types.ts';

const dir = import.meta.dirname;
const docsDir = join(dir, '..', '..', 'docs');
const benchmarksDir = join(dir, '..', 'benchmarks');

/** ベンチマークの名前と、そのケースの表を持つ文書のファイル名。attention は評価の方法とまとめて BENCHMARK.md に書く。 */
const DOCS: Readonly<Record<string, string>> = {
  attention: 'BENCHMARK.md',
  llama: 'BENCHMARK-llama.md',
  dpo: 'BENCHMARK-dpo.md',
  rememsplat: 'BENCHMARK-rememsplat.md',
  nemotron: 'BENCHMARK-nemotron.md',
};

/** 「## ケース」の最初の表（ID、ページ、mode、確かめること）の行を読む。 */
function caseTableRows(doc: string, file: string): { id: string; page: string; mode: string }[] {
  const start = doc.indexOf('| ID | ページ | mode | 確かめること |');
  if (start < 0) throw new Error(`${file} にケースの表がない`);
  const table = doc.slice(start).split('\n\n')[0] ?? '';
  return table
    .split('\n')
    .slice(2)
    .map((line) => {
      const m = /^\| `([a-z0-9-]+)` \| ([0-9〜]+) \| (\w+) \|/.exec(line);
      if (m === null) throw new Error(`${file} のケースの表の行の形が違う: ${line}`);
      return { id: m[1] ?? '', page: m[2] ?? '', mode: m[3] ?? '' };
    });
}

test('benchmarks/ のどのベンチマークにもケースの表の文書がある', () => {
  const names = readdirSync(benchmarksDir)
    .filter((f) => f.endsWith('.json'))
    .map((f) => f.slice(0, -'.json'.length))
    .sort();
  expect(names).toEqual(Object.keys(DOCS).sort());
});

describe.each(Object.entries(DOCS))('%s のケースの表（%s）', (name, file) => {
  const benchmark: Benchmark = parseBenchmark(JSON.parse(readFileSync(join(benchmarksDir, `${name}.json`), 'utf8')));
  const doc = readFileSync(join(docsDir, file), 'utf8');

  test('ベンチマークの name がファイル名と同じ', () => {
    expect(benchmark.name).toBe(name);
  });

  test('JSON のケースと同じ ID を同じ順に挙げる', () => {
    expect(caseTableRows(doc, file).map((r) => r.id)).toEqual(benchmark.cases.map((c) => c.id));
  });

  test('ページと mode が JSON と同じ', () => {
    const rows = caseTableRows(doc, file);
    benchmark.cases.forEach((c, i) => {
      // 同じページの次の段へ続くケースは、ページを 1 つだけ書く。
      const page =
        c.continuation === undefined || c.continuation.page === c.page
          ? String(c.page)
          : `${String(c.page)}〜${String(c.continuation.page)}`;
      expect(rows[i], c.id).toEqual({ id: c.id, page, mode: c.mode });
    });
  });

  test('カテゴリごとのケースの数を本文に書く', () => {
    const count = (category: string): number => benchmark.cases.filter((c) => c.category === category).length;
    const line = `カテゴリは文字（${String(count('text'))}）、数式（${String(count('math'))}）、表（${String(count('table'))}）、図（${String(count('figure'))}）の ${String(benchmark.cases.length)} ケース。`;
    expect(doc).toContain(line);
  });
});

describe('ケースの continuation（ページをまたぐ段落）', () => {
  const base = {
    name: 'x',
    title: 'x',
    source: { url: 'https://example.com/x.pdf', sha256: 'a'.repeat(64), fileName: 'x.pdf' },
    viewport: { width: 1280, height: 800 },
  };
  const textCase = { id: 'a', category: 'math', subcategory: 's', mode: 'text', page: 1, clip: [0, 0, 10, 10], render: { selector: 'p' } };

  test('ページと範囲を読む', () => {
    const b = parseBenchmark({ ...base, cases: [{ ...textCase, continuation: { page: 2, clip: [0, 0, 10, 5] } }] });
    expect(b.cases[0]?.continuation).toEqual({ page: 2, clip: [0, 0, 10, 5] });
  });

  test('mode が text でないケースには書けない', () => {
    expect(() =>
      parseBenchmark({ ...base, cases: [{ ...textCase, mode: 'math', continuation: { page: 2, clip: [0, 0, 10, 5] } }] }),
    ).toThrow(/continuation/);
  });

  test('範囲の形が違えば断る', () => {
    expect(() => parseBenchmark({ ...base, cases: [{ ...textCase, continuation: { page: 2, clip: [0, 0, 10] } }] })).toThrow(
      /continuation/,
    );
  });
});
