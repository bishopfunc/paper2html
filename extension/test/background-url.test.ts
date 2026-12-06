// アイコンを押されたタブの URL から viewer の URL を決める（設計書 7 章「ワンクリック変換」の 2、3、ADR-0003）。

import { describe, expect, it } from 'vitest';
import { viewerUrlFor, withClickedAt } from '../src/background/url.ts';

const VIEWER = 'chrome-extension://abc/viewer.html';

describe('viewerUrlFor', () => {
  it('https のタブでは、タブの URL を encodeURIComponent して src に入れる', () => {
    expect(viewerUrlFor('https://example.com/a b.pdf#page=3', VIEWER, true)).toBe(
      'chrome-extension://abc/viewer.html?src=https%3A%2F%2Fexample.com%2Fa%20b.pdf%23page%3D3',
    );
  });

  it('http と file のタブでも viewer を開く', () => {
    expect(viewerUrlFor('http://example.com/a.pdf', VIEWER, true)).toBe(
      'chrome-extension://abc/viewer.html?src=http%3A%2F%2Fexample.com%2Fa.pdf',
    );
    expect(viewerUrlFor('file:///tmp/a.pdf', VIEWER, true)).toBe(
      'chrome-extension://abc/viewer.html?src=file%3A%2F%2F%2Ftmp%2Fa.pdf',
    );
  });

  it('chrome: と chrome-extension: と javascript: のタブでは何もしない', () => {
    expect(viewerUrlFor('chrome://extensions/', VIEWER, true)).toBeNull();
    expect(viewerUrlFor('chrome-extension://abc/viewer.html?src=x', VIEWER, true)).toBeNull();
    expect(viewerUrlFor('javascript:alert(1)', VIEWER, true)).toBeNull();
  });

  it('URL として解析できなければ何もしない', () => {
    expect(viewerUrlFor('not a url', VIEWER, true)).toBeNull();
  });

  it('タブの URL がなく、ファイルの URL へのアクセスが許可されていなければ、案内の viewer を開く', () => {
    expect(viewerUrlFor(undefined, VIEWER, false)).toBe(
      'chrome-extension://abc/viewer.html?reason=file-access',
    );
  });

  it('タブの URL がなく、ファイルの URL へのアクセスが許可されていれば、何もしない', () => {
    expect(viewerUrlFor(undefined, VIEWER, true)).toBeNull();
  });
});

describe('withClickedAt', () => {
  it('viewer の URL に、押した時刻を clicked として足し、ほかの値は変えない', () => {
    const url = viewerUrlFor('https://example.com/a.pdf', VIEWER, true);
    expect(url).not.toBeNull();
    const out = new URL(withClickedAt(url ?? '', 1_765_000_000_123.9));
    expect(out.searchParams.get('src')).toBe('https://example.com/a.pdf');
    expect(out.searchParams.get('clicked')).toBe('1765000000123');
  });
});
