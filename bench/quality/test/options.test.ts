// npm run bench:quality の引数と、入口から capture へ渡す環境変数と、ベンチマークの JSON の検査（ADR-0016、docs/dev/security.md）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { caseDir, parseBenchmark } from '../shared/case-types.ts';
import {
  ENV_BENCHMARK,
  ENV_CASES,
  ENV_OUT,
  ENV_PDF,
  benchmarksDir,
  JUDGE_DEFAULTS,
  checkCases,
  parseArgs,
  readCaptureEnv,
  runDirName,
} from '../shared/options.ts';

const cwd = '/work/here';
const root = '/repo';
const attention = parseBenchmark(JSON.parse(readFileSync(join(benchmarksDir, 'attention.json'), 'utf8')));

describe('parseArgs', () => {
  it('引数がなければ、attention を agy の既定のモデル、並列数で採点し、リポジトリの outputs に書く', () => {
    expect(parseArgs([], cwd, root)).toEqual({
      benchmark: 'attention',
      benchmarkPath: join(benchmarksDir, 'attention.json'),
      vlm: true,
      speed: null,
      judge: 'agy',
      model: JUDGE_DEFAULTS.agy.model,
      concurrency: JUDGE_DEFAULTS.agy.concurrency,
      cases: null,
      out: '/repo/outputs',
    });
  });

  it('各オプションを読み、相対パスの --out は cwd から解決する', () => {
    expect(
      parseArgs(
        ['--benchmark', 'my-paper', '--no-vlm', '--model', 'claude-opus-4.5', '--concurrency', '16', '--cases', 'a,b-1', '--out', 'res'],
        cwd,
        root,
      ),
    ).toEqual({
      benchmark: 'my-paper',
      benchmarkPath: join(benchmarksDir, 'my-paper.json'),
      vlm: false,
      speed: null,
      judge: 'agy',
      model: 'claude-opus-4.5',
      concurrency: 16,
      cases: ['a', 'b-1'],
      out: '/work/here/res',
    });
  });

  it('--judge claude なら claude の既定のモデルと並列数にし、明示した値はそのまま使う', () => {
    const c = parseArgs(['--judge', 'claude'], cwd, root);
    expect([c.judge, c.model, c.concurrency]).toEqual(['claude', JUDGE_DEFAULTS.claude.model, JUDGE_DEFAULTS.claude.concurrency]);
    const d = parseArgs(['--judge', 'claude', '--model', 'opus', '--concurrency', '4'], cwd, root);
    expect([d.model, d.concurrency]).toEqual(['opus', 4]);
  });

  it('--speed は cwd から解決し、値がなければ拒む', () => {
    expect(parseArgs(['--speed', 'outputs/speed/speed.json'], cwd, root).speed).toBe('/work/here/outputs/speed/speed.json');
    expect(() => parseArgs(['--speed'], cwd, root)).toThrow('--speed');
  });

  it('--judge は agy と claude だけを受け付ける', () => {
    for (const v of ['gemini', 'AGY', '', '../agy']) expect(() => parseArgs(['--judge', v], cwd, root), v).toThrow('--judge');
  });

  it('--benchmark の名前は英小文字、数字、- だけを受け付け、パスにならない', () => {
    for (const name of ['../x', 'a/b', 'Attention', 'a.json', '']) {
      expect(() => parseArgs(['--benchmark', name], cwd, root), name).toThrow();
    }
  });

  it('--concurrency は 1〜64 の整数だけを受け付ける', () => {
    expect(parseArgs(['--concurrency', '1'], cwd, root).concurrency).toBe(1);
    expect(parseArgs(['--concurrency', '64'], cwd, root).concurrency).toBe(64);
    for (const v of ['0', '65', '2.5', '-1', 'x']) {
      expect(() => parseArgs(['--concurrency', v], cwd, root), v).toThrow(/1〜64 の整数/);
    }
  });

  it('--model の形が違えば拒む', () => {
    for (const v of ['Sonnet', 'a b', 'x;rm', '']) {
      expect(() => parseArgs(['--model', v], cwd, root), v).toThrow();
    }
  });

  it('--cases の空の要素、形の違う ID、重なりを拒む', () => {
    for (const v of ['a,,b', 'a,A', 'a,a', '../x']) {
      expect(() => parseArgs(['--cases', v], cwd, root), v).toThrow(/--cases/);
    }
  });

  it('値のないオプションと、知らない引数を拒む', () => {
    expect(() => parseArgs(['--model'], cwd, root)).toThrow('--model の後ろに値を渡してください');
    expect(() => parseArgs(['--out', '--no-vlm'], cwd, root)).toThrow('--out の後ろに値を渡してください');
    expect(() => parseArgs(['--fast'], cwd, root)).toThrow('知らない引数です');
  });
});

describe('checkCases', () => {
  it('ベンチマークにあるケースだけを受け付ける', () => {
    expect(() => {
      checkCases(['text-title', 'figure-3'], attention);
    }).not.toThrow();
    expect(() => {
      checkCases(null, attention);
    }).not.toThrow();
    expect(() => {
      checkCases(['text-title', 'nope'], attention);
    }).toThrow('nope');
  });
});

describe('runDirName', () => {
  it('手元の時刻の YYYYMMDD_HHMMSS_<名前> にする', () => {
    expect(runDirName(new Date(2026, 0, 2, 3, 4, 5), 'attention')).toBe('20260102_030405_attention');
  });
});

describe('readCaptureEnv', () => {
  const env = { [ENV_BENCHMARK]: '/b.json', [ENV_PDF]: '/p.pdf', [ENV_OUT]: '/o' };

  it('絶対パスとケースの一覧を読み、空のケースは全部にする', () => {
    expect(readCaptureEnv({ ...env, [ENV_CASES]: '' })).toEqual({ benchmarkPath: '/b.json', pdf: '/p.pdf', out: '/o', cases: null });
    expect(readCaptureEnv({ ...env, [ENV_CASES]: 'a,b' }).cases).toEqual(['a', 'b']);
  });

  it('ないか相対のパスを拒む', () => {
    expect(() => readCaptureEnv({ ...env, [ENV_OUT]: 'rel' })).toThrow(ENV_OUT);
    expect(() => readCaptureEnv({ [ENV_PDF]: '/p.pdf', [ENV_OUT]: '/o' })).toThrow(ENV_BENCHMARK);
  });
});

describe('parseBenchmark', () => {
  const valid = (): Record<string, unknown> => JSON.parse(readFileSync(join(benchmarksDir, 'attention.json'), 'utf8')) as Record<string, unknown>;
  const withCase = (patch: Record<string, unknown>): Record<string, unknown> => {
    const b = valid();
    const cases = b['cases'] as Record<string, unknown>[];
    b['cases'] = [{ ...cases[0], ...patch }, ...cases.slice(1)];
    return b;
  };

  it('attention.json を受け付ける', () => {
    expect(attention.name).toBe('attention');
    expect(attention.cases.length).toBeGreaterThan(0);
    expect(attention.cases.find((c) => c.id === 'figure-1')?.visualClip).toEqual([195, 70, 417, 396]);
  });

  it('ID の形が違うか重なるケースを拒む', () => {
    expect(() => parseBenchmark(withCase({ id: '../x' }))).toThrow('cases[0].id');
    expect(() => parseBenchmark(withCase({ id: 'text-authors' }))).toThrow('ID が重なっている');
  });

  it('有限でない数、逆向きの矩形、知らない mode を拒む', () => {
    expect(() => parseBenchmark(withCase({ clip: [0, 0, Number.NaN, 1] }))).toThrow('cases[0].clip');
    expect(() => parseBenchmark(withCase({ clip: [10, 0, 5, 1] }))).toThrow('x0 < x1');
    expect(() => parseBenchmark(withCase({ page: 1.5 }))).toThrow('cases[0].page');
    expect(() => parseBenchmark(withCase({ mode: 'pixel' }))).toThrow('cases[0].mode');
  });

  it('https でない URL、形の違う sha256、パスを含むファイル名を拒む', () => {
    const b = valid();
    const source = b['source'] as Record<string, unknown>;
    expect(() => parseBenchmark({ ...b, source: { ...source, url: 'http://example.com/a.pdf' } })).toThrow('source.url');
    expect(() => parseBenchmark({ ...b, source: { ...source, sha256: 'abc' } })).toThrow('source.sha256');
    expect(() => parseBenchmark({ ...b, source: { ...source, fileName: '../a.pdf' } })).toThrow('source.fileName');
  });
});

describe('caseDir', () => {
  it('<out>/cases/<id> を返し、形の違う ID を拒む', () => {
    expect(caseDir('/o', 'text-title')).toBe('/o/cases/text-title');
    expect(() => caseDir('/o', '../x')).toThrow();
  });
});
