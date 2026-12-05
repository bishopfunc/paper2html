// sha256 で固定した論文の PDF の、設定の検査（bench/shared/pinned-pdf.ts、ADR-0019）。

import { describe, expect, it } from 'vitest';
import { checkPinnedPdf, papersDir } from '../shared/pinned-pdf.ts';

const sha = 'a'.repeat(64);

describe('checkPinnedPdf', () => {
  it('ファイル名、sha256、https の URL を受け付ける', () => {
    expect(checkPinnedPdf({ fileName: 'x-1.pdf', sha256: sha, url: 'https://arxiv.org/pdf/1' }, 'p')).toEqual({
      fileName: 'x-1.pdf',
      sha256: sha,
      url: 'https://arxiv.org/pdf/1',
    });
  });

  it('パスの区切りを含むファイル名、形の違う sha256、https でないか欠けた URL を断る', () => {
    const url = 'https://a/x.pdf';
    expect(() => checkPinnedPdf({ fileName: '../x.pdf', sha256: sha, url }, 'p')).toThrow('fileName');
    expect(() => checkPinnedPdf({ fileName: 'x.pdf', sha256: 'abc', url }, 'p')).toThrow('sha256');
    expect(() => checkPinnedPdf({ fileName: 'x.pdf', sha256: sha, url: 'http://a/x.pdf' }, 'p')).toThrow('https');
    expect(() => checkPinnedPdf({ fileName: 'x.pdf', sha256: sha, url: null }, 'p')).toThrow('url');
  });
});

describe('papersDir', () => {
  it('キャッシュの場所は絶対パスに限る', () => {
    expect(papersDir({ PDF2HTML_PAPERS_DIR: '/c' })).toBe('/c');
    expect(() => papersDir({ PDF2HTML_PAPERS_DIR: 'rel' })).toThrow();
  });
});
