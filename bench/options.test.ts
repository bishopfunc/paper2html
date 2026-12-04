// npm run bench の引数と、入口から bench へ渡す環境変数の検査（設計書 14 章「速さ」、docs/dev/security.md）。

import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { DEFAULT_RUNS, ENV_PDFS, ENV_RUNS, median, parseArgs, printable, readEnv } from './options.ts';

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
    expect(parseArgs([], dir)).toEqual({ runs: DEFAULT_RUNS, pdfs: [] });
  });

  it('相対パスは cwd から解決し、配るパスは渡した順の番号から作り、出力の名前はファイル名にする', () => {
    expect(parseArgs(['--runs', '3', 'paper.pdf', join(dir, 'late.pdf')], dir)).toEqual({
      runs: 3,
      pdfs: [
        { name: 'local-1.pdf', label: 'paper.pdf', path: join(dir, 'paper.pdf') },
        { name: 'local-2.pdf', label: 'late.pdf', path: join(dir, 'late.pdf') },
      ],
    });
  });

  it('--runs に 1〜50 の整数でない値を渡すと、使い方の誤りとして拒む', () => {
    for (const value of ['0', '51', '-1', '2.5', 'abc', '']) {
      expect(() => parseArgs(['--runs', value], dir), value).toThrow(/--runs には 1〜50 の整数/);
    }
    expect(() => parseArgs(['--runs'], dir)).toThrow('--runs の後ろに回数を渡してください');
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
});

describe('readEnv', () => {
  it('環境変数がなければ、手元の PDF なしで既定の回数にする', () => {
    expect(readEnv({})).toEqual({ runs: DEFAULT_RUNS, pdfs: [] });
  });

  it('入口が入れた値を読み直す', () => {
    const pdfs = [{ name: 'local-1.pdf', label: 'paper.pdf', path: join(dir, 'paper.pdf') }];
    expect(readEnv({ [ENV_RUNS]: '2', [ENV_PDFS]: JSON.stringify(pdfs) })).toEqual({ runs: 2, pdfs });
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

  it('配列でない値を拒む', () => {
    expect(() => readEnv({ [ENV_PDFS]: '{}' })).toThrow(`${ENV_PDFS} の形が違います`);
    expect(() => readEnv({ [ENV_PDFS]: '[1]' })).toThrow(`${ENV_PDFS} の形が違います`);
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

describe('median', () => {
  it('値の数が奇数なら中央の値、偶数なら中央の 2 つの平均を返す', () => {
    expect(median([30, 10, 20])).toBe(20);
    expect(median([40, 10, 30, 20])).toBe(25);
  });

  it('値がなければ投げる', () => {
    expect(() => median([])).toThrow('値がない');
  });
});
