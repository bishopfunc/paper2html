// npm run bench の引数と、入口から bench へ渡す環境変数の検査（設計書 14 章「速さ」、docs/dev/security.md）。

import { chmodSync, mkdtempSync, mkdirSync, rmSync, truncateSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import {
  DEFAULT_RUNS,
  ENV_OUT,
  ENV_PDFS,
  ENV_RUNS,
  MAX_PDF_BYTES,
  benchTitle,
  benchManifest,
  buildSpeedMarkdown,
  resultFileName,
  median,
  parseArgs,
  printable,
  readEnv,
} from './options.ts';

let dir: string;

beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), 'pdf2html-bench-test-'));
  writeFileSync(join(dir, 'paper.pdf'), '%PDF-1.5\n');
  // 先頭の 1024 バイトの中なら、%PDF- の前に何かがあってもよい（設計書 14 章「安全性」）。
  writeFileSync(join(dir, 'late.pdf'), `${' '.repeat(1000)}%PDF-1.7\n`);
  writeFileSync(join(dir, 'too-late.pdf'), `${' '.repeat(1020)}%PDF-1.7\n`);
  writeFileSync(join(dir, 'notes.pdf'), 'not a pdf');
  mkdirSync(join(dir, 'folder.pdf'));
});

afterEach(() => {
  rmSync(dir, { recursive: true, force: true });
});

describe('parseArgs', () => {
  it('引数がなければ、手元の PDF なしで既定の回数にする', () => {
    expect(parseArgs([], dir)).toEqual({ runs: DEFAULT_RUNS, pdfs: [], out: null, papers: false });
  });

  it('相対パスは cwd から解決し、配るパスは渡した順の番号から作り、出力の名前はファイル名にする', () => {
    expect(parseArgs(['--runs', '3', 'paper.pdf', join(dir, 'late.pdf')], dir)).toEqual({
      runs: 3,
      pdfs: [
        { name: 'local-1.pdf', label: 'paper.pdf', path: join(dir, 'paper.pdf') },
        { name: 'local-2.pdf', label: 'late.pdf', path: join(dir, 'late.pdf') },
      ],
      out: null,
      papers: false,
    });
  });

  it('--papers は論文だけを測り、手元の PDF のパスとは一緒に渡せない', () => {
    expect(parseArgs(['--papers'], dir).papers).toBe(true);
    expect(() => parseArgs(['--papers', 'paper.pdf'], dir)).toThrow('--papers');
  });

  it('--out は cwd から解決し、値がなければ拒む', () => {
    expect(parseArgs(['--out', 'res'], dir).out).toBe(join(dir, 'res'));
    expect(() => parseArgs(['--out'], dir)).toThrow('--out');
    expect(() => parseArgs(['--out', '--runs'], dir)).toThrow('--out');
  });

  it('--runs に 1〜50 の整数でない値を渡すと、使い方の誤りとして拒む', () => {
    for (const value of ['0', '51', '-1', '2.5', 'abc', '']) {
      expect(() => parseArgs(['--runs', value], dir), value).toThrow(/--runs には 1〜50 の整数/);
    }
    expect(() => parseArgs(['--runs'], dir)).toThrow('--runs の後ろに回数を渡してください');
  });

  it('--runs は 1 と 50 を受け付ける', () => {
    expect(parseArgs(['--runs', '1'], dir).runs).toBe(1);
    expect(parseArgs(['--runs', '50'], dir).runs).toBe(50);
  });

  it('PDF は 20 個まで受け付け、21 個目からは拒む', () => {
    expect(parseArgs(Array<string>(20).fill('paper.pdf'), dir).pdfs).toHaveLength(20);
    expect(() => parseArgs(Array<string>(21).fill('paper.pdf'), dir)).toThrow('PDF は 20 個までにしてください');
  });

  it('100 MB ちょうどの PDF は受け付け、それを超える PDF は拒む', () => {
    // 中身は先頭だけ書き、残りは truncate で伸ばす（穴のあるファイルなので速く作れる）。
    writeFileSync(join(dir, 'limit.pdf'), '%PDF-1.5\n');
    truncateSync(join(dir, 'limit.pdf'), MAX_PDF_BYTES);
    writeFileSync(join(dir, 'big.pdf'), '%PDF-1.5\n');
    truncateSync(join(dir, 'big.pdf'), MAX_PDF_BYTES + 1);
    expect(parseArgs(['limit.pdf'], dir).pdfs).toHaveLength(1);
    expect(() => parseArgs(['big.pdf'], dir)).toThrow(/^PDF が上限の 100 MB を超えています/);
  });

  it('知らないオプションを拒む', () => {
    expect(() => parseArgs(['--grep', 'x'], dir)).toThrow('知らないオプションです: --grep');
  });

  it('ないファイル、ディレクトリ、先頭の 1024 バイトに %PDF- がないファイルを拒む', () => {
    expect(() => parseArgs(['missing.pdf'], dir)).toThrow(/^PDF が見つかりません/);
    expect(() => parseArgs(['folder.pdf'], dir)).toThrow(/^PDF のパスがファイルではありません/);
    expect(() => parseArgs(['notes.pdf'], dir)).toThrow(/^PDF ではありません/);
    expect(() => parseArgs(['too-late.pdf'], dir)).toThrow(/^PDF ではありません/);
  });

  it('読む権限のないファイルを、パスを printable にした文言で拒む', () => {
    const name = 'locked\u202E.pdf';
    writeFileSync(join(dir, name), '%PDF-1.5\n');
    chmodSync(join(dir, name), 0o000);
    expect(() => parseArgs([name], dir)).toThrow(`PDF を読めません: ${join(dir, 'locked?.pdf')}`);
  });
});

describe('readEnv', () => {
  it('環境変数がなければ、手元の PDF なしで既定の回数にする', () => {
    expect(readEnv({})).toEqual({ runs: DEFAULT_RUNS, pdfs: [], out: null, papers: false });
  });

  it('入口が入れた値を読み直す', () => {
    const pdfs = [{ name: 'local-1.pdf', label: 'paper.pdf', path: join(dir, 'paper.pdf') }];
    expect(readEnv({ [ENV_RUNS]: '2', [ENV_PDFS]: JSON.stringify(pdfs), [ENV_OUT]: '/o' })).toEqual({ runs: 2, pdfs, out: '/o', papers: false });
  });

  it('結果のディレクトリが絶対パスでなければ拒む', () => {
    expect(() => readEnv({ [ENV_OUT]: 'rel' })).toThrow(ENV_OUT);
  });

  it('配るパスが local-<番号>.pdf の形でない値を拒む', () => {
    for (const name of ['../package.json', 'basic.pdf', 'local-1.pdf/x', 'local-.pdf']) {
      const pdfs = [{ name, label: 'x', path: join(dir, 'paper.pdf') }];
      expect(() => readEnv({ [ENV_PDFS]: JSON.stringify(pdfs) }), name).toThrow(`${ENV_PDFS} の name が違います`);
    }
  });

  it('絶対パスでない path と、PDF でないファイルを拒む', () => {
    const relative = [{ name: 'local-1.pdf', label: 'x', path: 'paper.pdf' }];
    expect(() => readEnv({ [ENV_PDFS]: JSON.stringify(relative) })).toThrow(`${ENV_PDFS} の label か path が違います`);
    const notPdf = [{ name: 'local-1.pdf', label: 'x', path: join(dir, 'notes.pdf') }];
    expect(() => readEnv({ [ENV_PDFS]: JSON.stringify(notPdf) })).toThrow(/^PDF ではありません/);
  });

  it('配列でない値と、JSON として読めない値を拒む', () => {
    for (const text of ['{}', '[1]', '[', 'null']) {
      expect(() => readEnv({ [ENV_PDFS]: text }), text).toThrow(`${ENV_PDFS} の形が違います`);
    }
  });

  it('同じ name が 2 つある値を拒む', () => {
    const pdfs = [
      { name: 'local-1.pdf', label: 'a.pdf', path: join(dir, 'paper.pdf') },
      { name: 'local-1.pdf', label: 'b.pdf', path: join(dir, 'late.pdf') },
    ];
    expect(() => readEnv({ [ENV_PDFS]: JSON.stringify(pdfs) })).toThrow(
      `${ENV_PDFS} の name が重なっています: local-1.pdf`,
    );
  });

  it('回数が 1〜50 の整数でなければ拒む', () => {
    expect(() => readEnv({ [ENV_RUNS]: '0' })).toThrow(/--runs には 1〜50 の整数/);
  });
});

describe('printable（セキュリティ）', () => {
  it('制御文字と文字の向きを変える文字を ? に置き換え、ほかの文字は残す', () => {
    expect(printable('a\u202Efdp.exe\u0007\nb\u2066c 論文.pdf')).toBe('a?fdp.exe??b?c 論文.pdf');
  });

  it('引数で渡した PDF のファイル名に文字の向きを変える文字があれば、出力の名前では ? にする', () => {
    const name = 'x\u202Efdp.pdf';
    writeFileSync(join(dir, name), '%PDF-1.5\n');
    expect(parseArgs([name], dir).pdfs[0]?.label).toBe('x?fdp.pdf');
  });
});

describe('benchTitle', () => {
  it('fixtures/pdf/ の PDF はファイル名、手元の PDF はファイル名に配るパスを添えた名前にする', () => {
    expect(benchTitle({ name: 'paper.pdf', label: 'paper.pdf' })).toBe('paper.pdf');
    expect(benchTitle({ name: 'local-1.pdf', label: 'paper.pdf' })).toBe('paper.pdf（local-1.pdf）');
  });

  it('別のディレクトリにある同じファイル名の PDF を 2 つ渡しても、名前が重ならない', () => {
    mkdirSync(join(dir, 'a'));
    mkdirSync(join(dir, 'b'));
    writeFileSync(join(dir, 'a', 'paper.pdf'), '%PDF-1.5\n');
    writeFileSync(join(dir, 'b', 'paper.pdf'), '%PDF-1.5\n');
    const titles = parseArgs(['a/paper.pdf', 'b/paper.pdf'], dir).pdfs.map(benchTitle);
    expect(titles).toEqual(['paper.pdf（local-1.pdf）', 'paper.pdf（local-2.pdf）']);
  });
});

describe('median', () => {
  it('値の数が奇数なら中央の値、偶数なら中央の 2 つの平均を返す', () => {
    expect(median([30, 10, 20])).toBe(20);
    expect(median([40, 10, 30, 20])).toBe(25);
  });

  it('値がなければ投げる', () => {
    expect(() => median([])).toThrow('値がない');
  });
});

describe('結果のまとめ', () => {
  const meta = { date: '2026-12-06T07:00:00+09:00', machine: 'Mac16,12、Apple M5', node: 'v22.20.0', runs: 5, kind: 'cases' as const };
  const result = (title: string, median: number) => ({
    title,
    chromium: 'Chrome/159',
    runs: 5,
    total: { median, min: median - 10, max: median + 10, first: median + 50 },
    source: 'tab',
    afterFetch: { median: median - 60, min: median - 70, max: median - 50, first: median },
    readerDocument: null,
    stages: { 'pdf2html:download': 50, 'pdf2html:extract': 200 } as Record<string, number>,
    ok: median <= 1000,
  });

  it('PDF ごとの中央値と目標との比較を表にし、超えた件数を書く', () => {
    const md = buildSpeedMarkdown(meta, [result('basic.pdf', 120.04), result('long.pdf', 1200)]);
    expect(md).toContain('| basic.pdf | 120.0 | 110.0 | 130.0 | 170.0 | — | 以内 |');
    expect(md).toContain('| long.pdf | 1200.0 |');
    expect(md).toContain('**超過**');
    expect(md).toContain('2 件のうち 1 件が目標を超えた。');
  });

  it('結果がなければ、bench が途中で止まったと書く', () => {
    expect(buildSpeedMarkdown(meta, [])).toContain('結果がない');
  });

  it('表のセルの | は崩れないよう逃がす', () => {
    expect(buildSpeedMarkdown(meta, [result('a|b.pdf', 1)])).toContain('a\\|b.pdf');
  });

  it('論文ごとの表は、総合と段階ごとの中央値を並べ、配るパスの添え字を除く', () => {
    const md = buildSpeedMarkdown({ ...meta, kind: 'papers' }, [result('Attention Is All You Need（local-2.pdf）', 412.34)]);
    expect(md).toContain('### 変換の速さ（論文ごとの総合）');
    expect(md).toContain('| 論文 | 総合 (ms) | 取得元 | 押してから viewer まで | 起動 | 取得 | 抽出 | WASM の待ち | 変換 | 組み立て | 描画 | 本文の表示まで | 図の描画 | 目標 |');
    expect(md).toContain('| Attention Is All You Need | **412.3** | tab | — | — | 50.0 | 200.0 | — | — | — | — | — | — | 以内 |');
  });

  it('個別ケースの表は、fixtures の PDF ごとに見出しを分ける', () => {
    expect(buildSpeedMarkdown(meta, [result('basic.pdf', 1)])).toContain('### 変換の速さ（個別ケース：fixtures/pdf/）');
  });

  it('結果のファイルの名前に、パスの区切りや空白を入れない', () => {
    expect(resultFileName('../x y（local-1.pdf）')).toBe('.._x_y_local-1.pdf_.json');
  });
});

describe('benchManifest', () => {
  it('論文のオリジンだけのホストの権限を足し、ほかの項目は変えない', () => {
    const m = benchManifest({ name: 'x', permissions: ['activeTab', 'scripting'] }, [
      'https://arxiv.org/pdf/1706.03762v7',
      'https://research.gold.ac.uk/id/eprint/31944/1/strokestyles-opt.pdf',
      'https://arxiv.org/pdf/other',
    ]);
    expect(m).toEqual({
      name: 'x',
      permissions: ['activeTab', 'scripting'],
      host_permissions: ['https://arxiv.org/*', 'https://research.gold.ac.uk/*'],
    });
  });
});
