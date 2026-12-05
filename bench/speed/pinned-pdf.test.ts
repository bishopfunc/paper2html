// sha256 で固定した論文の PDF の、設定の検査（bench/shared/pinned-pdf.ts、ADR-0018）。

import { describe, expect, it } from 'vitest';
import { DEFAULT_PAPERS_REPO, ENV_PAPERS_REPO, checkPinnedPdf, papersDir, papersRepo } from '../shared/pinned-pdf.ts';

const sha = 'a'.repeat(64);

describe('checkPinnedPdf', () => {
  it('ファイル名、sha256、https の URL か null を受け付ける', () => {
    expect(checkPinnedPdf({ fileName: 'x-1.pdf', sha256: sha, url: null }, 'p')).toEqual({ fileName: 'x-1.pdf', sha256: sha, url: null });
    expect(checkPinnedPdf({ fileName: 'x.pdf', sha256: sha, url: 'https://arxiv.org/pdf/1' }, 'p').url).toBe('https://arxiv.org/pdf/1');
  });

  it('パスの区切りを含むファイル名、形の違う sha256、https でない URL を断る', () => {
    expect(() => checkPinnedPdf({ fileName: '../x.pdf', sha256: sha, url: null }, 'p')).toThrow('fileName');
    expect(() => checkPinnedPdf({ fileName: 'x.pdf', sha256: 'abc', url: null }, 'p')).toThrow('sha256');
    expect(() => checkPinnedPdf({ fileName: 'x.pdf', sha256: sha, url: 'http://a/x.pdf' }, 'p')).toThrow('https');
  });
});

describe('papersRepo と papersDir', () => {
  it('既定は bishopfunc/paper2html-papers で、owner/name の形でない値を断る', () => {
    expect(papersRepo({})).toBe(DEFAULT_PAPERS_REPO);
    expect(papersRepo({ [ENV_PAPERS_REPO]: 'me/papers' })).toBe('me/papers');
    for (const v of ['me', 'me/papers/x', '../x', 'me/pa pers']) expect(() => papersRepo({ [ENV_PAPERS_REPO]: v }), v).toThrow();
  });

  it('キャッシュの場所は絶対パスに限る', () => {
    expect(papersDir({ PDF2HTML_PAPERS_DIR: '/c' })).toBe('/c');
    expect(() => papersDir({ PDF2HTML_PAPERS_DIR: 'rel' })).toThrow();
  });
});
