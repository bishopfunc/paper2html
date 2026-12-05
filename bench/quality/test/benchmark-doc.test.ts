// BENCHMARK.md のケースの表が benchmarks/attention.json のケースと食い違わないことと、ケースの検査（ADR-0016、BENCHMARK.md「ケース」）。
// ケースの正本は attention.json なので、ケースを足すか消して文書を直し忘れたら、ここで落とす。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, test } from 'vitest';
import { parseBenchmark, type Benchmark } from '../shared/case-types.ts';

const dir = import.meta.dirname;
const benchmark: Benchmark = parseBenchmark(JSON.parse(readFileSync(join(dir, '..', 'benchmarks', 'attention.json'), 'utf8')));
const doc = readFileSync(join(dir, '..', '..', 'docs', 'BENCHMARK.md'), 'utf8');

/** 「## ケース」の最初の表（ID、ページ、mode、確かめること）の行を読む。 */
function caseTableRows(): { id: string; page: string; mode: string }[] {
  const start = doc.indexOf('| ID | ページ | mode | 確かめること |');
  if (start < 0) throw new Error('BENCHMARK.md にケースの表がない');
  const table = doc.slice(start).split('\n\n')[0] ?? '';
  return table
    .split('\n')
    .slice(2)
    .map((line) => {
      const m = /^\| `([a-z0-9-]+)` \| ([0-9〜]+) \| (\w+) \|/.exec(line);
      if (m === null) throw new Error(`ケースの表の行の形が違う: ${line}`);
      return { id: m[1] ?? '', page: m[2] ?? '', mode: m[3] ?? '' };
    });
}

describe('BENCHMARK.md のケースの表', () => {
  test('attention.json のケースと同じ ID を同じ順に挙げる', () => {
    expect(caseTableRows().map((r) => r.id)).toEqual(benchmark.cases.map((c) => c.id));
  });

  test('ページと mode が attention.json と同じ', () => {
    const rows = caseTableRows();
    benchmark.cases.forEach((c, i) => {
      const page = c.continuation === undefined ? String(c.page) : `${String(c.page)}〜${String(c.continuation.page)}`;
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
