// アイコンを押したタブの中で PDF を取得する処理の検査（extension/src/viewer/fetch-in-tab.ts、ADR-0021）。

import { describe, expect, it } from 'vitest';
import { decodeBase64, fetchFromOpenerTab, type TabFetchDeps } from '../src/viewer/fetch-in-tab.ts';

const SRC = new URL('https://arxiv.org/pdf/1706.03762v7');
const pdf = new TextEncoder().encode('%PDF-1.5\nbody');
const b64 = btoa(String.fromCharCode(...pdf));

function deps(over: Partial<TabFetchDeps> = {}): TabFetchDeps {
  return {
    openerTabId: () => Promise.resolve(7),
    tabUrl: () => Promise.resolve('https://arxiv.org/pdf/1706.03762v7#page=2'),
    runInTab: () => Promise.resolve({ ok: true, b64 }),
    ...over,
  };
}

describe('fetchFromOpenerTab', () => {
  it('開いたタブの中で読んだ PDF を、検査してバイト列で返す（タブの URL のフラグメントは見ない）', async () => {
    const r = await fetchFromOpenerTab(SRC, deps());
    expect(r.bytes).toEqual(pdf);
  });

  it('http と https のほか（file: など）では、タブに入れずにこれまでの取得に戻る', async () => {
    let called = false;
    const r = await fetchFromOpenerTab(new URL('file:///tmp/a.pdf'), deps({ runInTab: () => ((called = true), Promise.resolve(null)) }));
    expect(r).toEqual({ bytes: null, reason: 'scheme' });
    expect(called).toBe(false);
  });

  it('開いたタブがないか、タブが別のページへ移っていれば使わない', async () => {
    expect(await fetchFromOpenerTab(SRC, deps({ openerTabId: () => Promise.resolve(undefined) }))).toEqual({ bytes: null, reason: 'no-opener' });
    expect(await fetchFromOpenerTab(SRC, deps({ tabUrl: () => Promise.resolve('https://arxiv.org/abs/1706.03762') }))).toEqual({
      bytes: null,
      reason: 'navigated',
    });
    expect(await fetchFromOpenerTab(SRC, deps({ tabUrl: () => Promise.resolve(undefined) }))).toEqual({ bytes: null, reason: 'navigated' });
  });

  it('タブに入れられない（activeTab の許可が切れたなど）ときは使わない', async () => {
    const r = await fetchFromOpenerTab(SRC, deps({ runInTab: () => Promise.reject(new Error('Cannot access contents of the page')) }));
    expect(r).toEqual({ bytes: null, reason: 'inject-failed' });
  });

  it('タブの中の失敗、PDF でない中身、上限を超える大きさ、壊れた base64 は使わない', async () => {
    expect((await fetchFromOpenerTab(SRC, deps({ runInTab: () => Promise.resolve({ ok: false, reason: 'http 404' }) }))).bytes).toBeNull();
    const html = btoa('<html>not a pdf</html>');
    expect(await fetchFromOpenerTab(SRC, deps({ runInTab: () => Promise.resolve({ ok: true, b64: html }) }))).toEqual({
      bytes: null,
      reason: 'not-pdf',
    });
    expect(await fetchFromOpenerTab(SRC, deps(), 4)).toEqual({ bytes: null, reason: 'too-large' });
    expect(await fetchFromOpenerTab(SRC, deps({ runInTab: () => Promise.resolve({ ok: true, b64: '%%%' }) }))).toEqual({
      bytes: null,
      reason: 'bad-base64',
    });
    expect(await fetchFromOpenerTab(SRC, deps({ runInTab: () => Promise.resolve('x') }))).toEqual({ bytes: null, reason: 'no-result' });
  });
});

describe('decodeBase64', () => {
  it('base64 をバイト列に戻す', () => {
    expect(decodeBase64(b64)).toEqual(pdf);
  });
});
