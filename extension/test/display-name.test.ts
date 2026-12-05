// viewer のタブの URL の末尾に付ける名前（設計書 6 章「service worker から viewer へ」）。

import { describe, expect, it } from 'vitest';
import { displayNameFor, withDisplayName } from '../src/viewer/display-name.ts';

describe('displayNameFor', () => {
  it('src のパスの最後の部分から、末尾の .pdf を除いた名前を作る', () => {
    expect(displayNameFor(new URL('https://example.com/papers/Kim18a.pdf'))).toBe('Kim18a');
  });

  it('末尾の .PDF は大文字でも除く', () => {
    expect(displayNameFor(new URL('https://example.com/a/PAPER.PDF'))).toBe('PAPER');
  });

  it('クエリ文字列とフラグメントは名前に入れない', () => {
    expect(displayNameFor(new URL('https://example.com/doi/pdf/3505246?download=true#page=3'))).toBe('3505246');
  });

  it('百分率で符号化した文字を戻し、文字と数字と . _ - のほかは - に置き換えて、続いた - を 1 つにする', () => {
    expect(displayNameFor(new URL('file:///Users/me/%E8%AB%96%E6%96%87%20(final)%20v2.pdf'))).toBe('論文-final-v2');
  });

  it('パスが / で終わるときと、名前が空になるときは document にする', () => {
    expect(displayNameFor(new URL('https://example.com/'))).toBe('document');
    expect(displayNameFor(new URL('https://example.com/%20%20.pdf'))).toBe('document');
  });

  it('戻せない百分率の符号化は document にする', () => {
    expect(displayNameFor(new URL('https://example.com/%E0%A4%A.pdf'))).toBe('document');
  });

  it('120 文字を超える名前は 120 文字に切り詰める', () => {
    const name = displayNameFor(new URL(`https://example.com/${'a'.repeat(200)}.pdf`));
    expect(name).toBe('a'.repeat(120));
  });
});

describe('withDisplayName', () => {
  it('src を残したまま、末尾に name=<名前>.html を付ける', () => {
    const src = new URL('https://example.com/papers/Kim18a.pdf');
    const viewer = new URL(`chrome-extension://abc/viewer.html?src=${encodeURIComponent(src.href)}`);
    const out = withDisplayName(viewer, src);
    expect(out.href).toBe(
      'chrome-extension://abc/viewer.html?src=https%3A%2F%2Fexample.com%2Fpapers%2FKim18a.pdf&name=Kim18a.html',
    );
    expect(out.searchParams.get('src')).toBe(src.href);
  });

  it('URL にある name は読まずに捨て、src から作り直す', () => {
    const src = new URL('https://example.com/a.pdf');
    const viewer = new URL(
      `chrome-extension://abc/viewer.html?name=${encodeURIComponent('<script>.html')}&src=${encodeURIComponent(src.href)}`,
    );
    const out = withDisplayName(viewer, src);
    expect(out.searchParams.getAll('name')).toEqual(['a.html']);
    expect(out.href.endsWith('&name=a.html')).toBe(true);
  });
});
